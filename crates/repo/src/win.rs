//! 中奖核验与台账（§9.3 / §10.2-G/H，R1/R7）：核销、弃奖、作废、检索、统计、台账导出。
//!
//! - 核销/弃奖只允许对“已完成（确认有效）”轮次的记录执行；
//! - 重复核销返回 E4009；不物理删除任何记录；审计不含手机号（本模块根本不读手机号）。

use crate::common::{audit_tx, begin, dberr, Actor, Page, PageReq, R};
use lottery_core::draw::ROUND_FINISHED;
use lottery_core::{CoreError, ErrorCode};
use rusqlite::{params, params_from_iter, Connection, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};
use serde_json::json;

pub const ST_PENDING: i64 = 0;
pub const ST_CLAIMED: i64 = 1;
pub const ST_FORFEITED: i64 = 2;
pub const ST_VOIDED: i64 = 3;

pub fn claim_label(s: i64) -> &'static str {
    match s {
        ST_PENDING => "待领取",
        ST_CLAIMED => "已领取",
        ST_FORFEITED => "已弃奖",
        ST_VOIDED => "已作废",
        _ => "未知",
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WinRecord {
    pub id: i64,
    pub round_id: i64,
    pub round_name: String,
    pub activity_id: i64,
    pub prize_name: String,
    pub staff_no: String,
    pub name: String,
    pub department: String,
    pub seq: i64,
    pub claim_code: String,
    pub claim_status: i64,
    pub claimed_at: Option<i64>,
    pub claim_operator: Option<String>,
    pub forfeit_reason: Option<String>,
    pub void_reason: Option<String>,
    pub is_fixed: bool,
    pub draw_time: i64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordFilter {
    pub activity_id: Option<i64>,
    pub prize_id: Option<i64>,
    pub claim_status: Option<i64>,
    pub keyword: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClaimFailure {
    pub id: i64,
    pub code: String,
    pub msg: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClaimReport {
    pub ok: Vec<i64>,
    pub failed: Vec<ClaimFailure>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub total: i64,
    pub claimed: i64,
    pub pending: i64,
    pub forfeited: i64,
    pub voided: i64,
    /// 已领取 / 有效记录（不含作废）。
    pub claim_rate: f64,
}

const SEL: &str = "SELECT w.id, w.round_id, r.name, w.activity_id, w.prize_name, w.staff_no, w.name, w.department,
    w.seq, w.claim_code, w.claim_status, w.claimed_at, w.claim_operator, w.forfeit_reason, w.void_reason,
    w.is_fixed, w.draw_time
  FROM win_record w JOIN draw_round r ON r.id=w.round_id";

fn map(r: &rusqlite::Row<'_>) -> rusqlite::Result<WinRecord> {
    Ok(WinRecord {
        id: r.get(0)?,
        round_id: r.get(1)?,
        round_name: r.get(2)?,
        activity_id: r.get(3)?,
        prize_name: r.get(4)?,
        staff_no: r.get(5)?,
        name: r.get(6)?,
        department: r.get(7)?,
        seq: r.get(8)?,
        claim_code: r.get(9)?,
        claim_status: r.get(10)?,
        claimed_at: r.get(11)?,
        claim_operator: r.get(12)?,
        forfeit_reason: r.get(13)?,
        void_reason: r.get(14)?,
        is_fixed: r.get::<_, i64>(15)? == 1,
        draw_time: r.get(16)?,
    })
}

fn like(s: &str) -> String {
    format!("%{}%", lottery_core::roster::like_escape(s.trim()))
}

fn clause(f: &RecordFilter) -> (String, Vec<rusqlite::types::Value>) {
    use rusqlite::types::Value as V;
    let mut w = vec!["1=1".to_string()];
    let mut p: Vec<V> = vec![];
    if let Some(a) = f.activity_id {
        w.push("w.activity_id=?".into());
        p.push(V::Integer(a));
    }
    if let Some(z) = f.prize_id {
        w.push("w.ap_id IN (SELECT id FROM activity_prize WHERE prize_id=?)".into());
        p.push(V::Integer(z));
    }
    if let Some(s) = f.claim_status {
        w.push("w.claim_status=?".into());
        p.push(V::Integer(s));
    }
    if let Some(k) = f.keyword.as_deref().filter(|k| !k.trim().is_empty()) {
        w.push("(w.name LIKE ? ESCAPE '\\' OR w.staff_no LIKE ? ESCAPE '\\' OR w.claim_code LIKE ? ESCAPE '\\')".into());
        for _ in 0..3 {
            p.push(V::Text(like(k)));
        }
    }
    (format!("WHERE {}", w.join(" AND ")), p)
}

pub fn page(conn: &Connection, f: &RecordFilter, pg: PageReq) -> R<Page<WinRecord>> {
    let (w, p) = clause(f);
    let total: i64 = conn
        .query_row(
            &format!("SELECT COUNT(*) FROM win_record w {w}"),
            params_from_iter(p.iter()),
            |r| r.get(0),
        )
        .map_err(dberr)?;
    let (off, size) = pg.offset();
    let mut st = conn
        .prepare(&format!(
            "{SEL} {w} ORDER BY w.id DESC LIMIT {size} OFFSET {off}"
        ))
        .map_err(dberr)?;
    let items = st
        .query_map(params_from_iter(p.iter()), map)
        .map_err(dberr)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(dberr)?;
    let (page, size) = pg.norm();
    Ok(Page {
        total,
        page,
        size,
        items,
    })
}

/// 核验检索：`exact=true` 为确认码精确匹配（扫码枪模式，忽略大小写与空白）；否则对工号/姓名/确认码模糊匹配。最多 50 条。
pub fn search(
    conn: &Connection,
    query: &str,
    exact: bool,
    activity_id: Option<i64>,
) -> R<Vec<WinRecord>> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(vec![]);
    }
    let (sql, key) = if exact {
        (
            format!("{SEL} WHERE w.claim_code=?1 AND (?2 IS NULL OR w.activity_id=?2) LIMIT 50"),
            q.to_uppercase(),
        )
    } else {
        (
            format!(
                "{SEL} WHERE (w.name LIKE ?1 ESCAPE '\\' OR w.staff_no LIKE ?1 ESCAPE '\\' OR w.claim_code LIKE ?1 ESCAPE '\\')
                 AND (?2 IS NULL OR w.activity_id=?2) ORDER BY w.id DESC LIMIT 50"
            ),
            like(q),
        )
    };
    let mut st = conn.prepare(&sql).map_err(dberr)?;
    let rows = st
        .query_map(params![key, activity_id], map)
        .map_err(dberr)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(dberr)?;
    Ok(rows)
}

pub fn stats(conn: &Connection, activity_id: Option<i64>) -> R<Stats> {
    let cnt = |s: i64| -> R<i64> {
        conn.query_row(
            "SELECT COUNT(*) FROM win_record WHERE claim_status=?1 AND (?2 IS NULL OR activity_id=?2)",
            params![s, activity_id],
            |r| r.get(0),
        )
        .map_err(dberr)
    };
    let (pending, claimed, forfeited, voided) = (
        cnt(ST_PENDING)?,
        cnt(ST_CLAIMED)?,
        cnt(ST_FORFEITED)?,
        cnt(ST_VOIDED)?,
    );
    let valid = pending + claimed + forfeited;
    Ok(Stats {
        total: valid + voided,
        claimed,
        pending,
        forfeited,
        voided,
        claim_rate: if valid == 0 {
            0.0
        } else {
            claimed as f64 / valid as f64
        },
    })
}

struct Cur {
    status: i64,
    round_status: i64,
    staff_no: String,
}

fn load(tx: &Transaction<'_>, id: i64) -> R<Cur> {
    tx.query_row(
        "SELECT w.claim_status, r.status, w.staff_no FROM win_record w JOIN draw_round r ON r.id=w.round_id WHERE w.id=?1",
        params![id],
        |x| Ok(Cur { status: x.get(0)?, round_status: x.get(1)?, staff_no: x.get(2)? }),
    )
    .optional()
    .map_err(dberr)?
    .ok_or_else(|| CoreError::new(ErrorCode::NotFound))
}

fn not_confirmed() -> CoreError {
    CoreError::with_msg(
        ErrorCode::IllegalTransition,
        "该记录所在轮次尚未“确认有效”，暂不能核验。请先在抽奖控制台确认本轮结果。",
    )
}

/// 批量核销。逐条处理：成功的落库，失败的（已核销 E4009 / 状态不允许 E4004 / 不存在 E1004）不影响其余。
pub fn claim(
    conn: &mut Connection,
    who: Actor<'_>,
    ids: &[i64],
    operator: &str,
    now: i64,
) -> R<ClaimReport> {
    if ids.is_empty() || ids.len() > 200 {
        return Err(CoreError::with_msg(
            ErrorCode::InvalidParam,
            "请选择 1–200 条待核销记录。",
        ));
    }
    let op = if operator.trim().is_empty() {
        who.username
    } else {
        operator.trim()
    };
    if op.chars().count() > 40 {
        return Err(CoreError::with_msg(
            ErrorCode::InvalidParam,
            "核验人姓名过长（最多 40 字）。",
        ));
    }
    let tx = begin(conn)?;
    let mut rep = ClaimReport {
        ok: vec![],
        failed: vec![],
    };
    for id in ids {
        let res: R<()> = (|| {
            let c = load(&tx, *id)?;
            if c.round_status != ROUND_FINISHED {
                return Err(not_confirmed());
            }
            match c.status {
                ST_PENDING => {}
                ST_CLAIMED => {
                    let (at, by): (Option<i64>, Option<String>) = tx
                        .query_row(
                            "SELECT claimed_at, claim_operator FROM win_record WHERE id=?1",
                            params![id],
                            |x| Ok((x.get(0)?, x.get(1)?)),
                        )
                        .map_err(dberr)?;
                    return Err(CoreError::with_msg(
                        ErrorCode::AlreadyClaimed,
                        format!(
                            "工号 {} 的奖品已被核销（核验人：{}，时间戳：{}），请核对后再处理。",
                            c.staff_no,
                            by.unwrap_or_default(),
                            at.unwrap_or(0)
                        ),
                    ));
                }
                _ => {
                    return Err(CoreError::with_msg(
                        ErrorCode::IllegalTransition,
                        format!(
                            "工号 {} 的记录状态为“{}”，不能核销。",
                            c.staff_no,
                            claim_label(c.status)
                        ),
                    ))
                }
            }
            tx.execute(
                "UPDATE win_record SET claim_status=1, claimed_at=?1, claim_operator=?2 WHERE id=?3",
                params![now, op, id],
            )
            .map_err(dberr)?;
            Ok(())
        })();
        match res {
            Ok(()) => rep.ok.push(*id),
            Err(e) => rep.failed.push(ClaimFailure {
                id: *id,
                code: e.code.code().to_string(),
                msg: e.msg,
            }),
        }
    }
    if !rep.ok.is_empty() {
        audit_tx(
            &tx,
            now,
            who,
            "WIN_CLAIM",
            "win",
            &rep.ok.len().to_string(),
            json!({"ids": rep.ok, "operator": op}),
        )?;
    }
    tx.commit().map_err(dberr)?;
    Ok(rep)
}

fn reason_of(r: &str) -> R<String> {
    let r = r.trim();
    if r.is_empty() || r.chars().count() > 200 {
        return Err(CoreError::with_msg(
            ErrorCode::InvalidParam,
            "请填写理由（200 字以内），便于日后追溯。",
        ));
    }
    Ok(r.to_string())
}

/// 弃奖：仅待领取可弃；保留在台账里标记“已弃奖”（仍占名额，由补抽轮接手，PV-05）。
pub fn forfeit(conn: &mut Connection, who: Actor<'_>, id: i64, reason: &str, now: i64) -> R<()> {
    let reason = reason_of(reason)?;
    let tx = begin(conn)?;
    let c = load(&tx, id)?;
    if c.round_status != ROUND_FINISHED {
        return Err(not_confirmed());
    }
    if c.status != ST_PENDING {
        return Err(CoreError::with_msg(
            ErrorCode::IllegalTransition,
            format!(
                "记录状态为“{}”，只有“待领取”可以登记弃奖。",
                claim_label(c.status)
            ),
        ));
    }
    tx.execute(
        "UPDATE win_record SET claim_status=2, forfeit_reason=?1 WHERE id=?2",
        params![reason, id],
    )
    .map_err(dberr)?;
    audit_tx(
        &tx,
        now,
        who,
        "WIN_FORFEIT",
        "win",
        &id.to_string(),
        json!({"reason": reason}),
    )?;
    tx.commit().map_err(dberr)
}

/// 作废：待领取/已领取/已弃奖均可（需 record:void，已领取由上层要求同权限）；释放名额；不物理删除。
pub fn void(conn: &mut Connection, who: Actor<'_>, id: i64, reason: &str, now: i64) -> R<()> {
    let reason = reason_of(reason)?;
    let tx = begin(conn)?;
    let c = load(&tx, id)?;
    if c.status == ST_VOIDED {
        return Err(CoreError::with_msg(
            ErrorCode::IllegalTransition,
            "该记录已作废，无需重复操作。",
        ));
    }
    if c.round_status != ROUND_FINISHED {
        return Err(not_confirmed());
    }
    tx.execute(
        "UPDATE win_record SET claim_status=3, void_reason=?1 WHERE id=?2",
        params![reason, id],
    )
    .map_err(dberr)?;
    audit_tx(
        &tx,
        now,
        who,
        "WIN_VOID",
        "win",
        &id.to_string(),
        json!({"reason": reason, "from": c.status}),
    )?;
    tx.commit().map_err(dberr)
}

/// 台账导出：`unclaimed_only` 时只导出待领取 + 已弃奖（R7 未领取清单）。不含手机号。
pub fn export_ledger(
    conn: &mut Connection,
    who: Actor<'_>,
    activity_id: i64,
    unclaimed_only: bool,
    now: i64,
) -> R<Vec<u8>> {
    let w = if unclaimed_only {
        "AND w.claim_status IN (0,2)"
    } else {
        ""
    };
    let mut st = conn
        .prepare(&format!(
            "{SEL} WHERE w.activity_id=?1 {w} ORDER BY w.round_id, w.seq"
        ))
        .map_err(dberr)?;
    let recs = st
        .query_map(params![activity_id], map)
        .map_err(dberr)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(dberr)?;
    drop(st);
    let rows: Vec<Vec<String>> = recs
        .iter()
        .map(|r| {
            vec![
                r.round_name.clone(),
                r.prize_name.clone(),
                r.staff_no.clone(),
                r.name.clone(),
                r.department.clone(),
                r.claim_code.clone(),
                claim_label(r.claim_status).to_string(),
                r.claimed_at.map(|t| t.to_string()).unwrap_or_default(),
                r.claim_operator.clone().unwrap_or_default(),
                r.forfeit_reason
                    .clone()
                    .or_else(|| r.void_reason.clone())
                    .unwrap_or_default(),
                if r.is_fixed { "是" } else { "否" }.to_string(),
            ]
        })
        .collect();
    let bytes = lottery_core::xlsx::write_table(
        if unclaimed_only {
            "未领取清单"
        } else {
            "中奖台账"
        },
        &[
            "轮次",
            "奖项",
            "工号",
            "姓名",
            "部门",
            "确认码",
            "状态",
            "核销时间(毫秒时间戳)",
            "核验人",
            "弃奖/作废理由",
            "内定",
        ],
        &rows,
        None,
    )?;
    let tx = begin(conn)?;
    audit_tx(
        &tx,
        now,
        who,
        "RECORD_EXPORT",
        "activity",
        &activity_id.to_string(),
        json!({"rows": rows.len(), "unclaimedOnly": unclaimed_only}),
    )?;
    tx.commit().map_err(dberr)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests;
