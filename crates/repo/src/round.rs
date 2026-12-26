//! 轮次仓储：四步开奖（准备/冻结 → 开始 → 抽取 → 确认）、补抽、公平性复算（§9.2 / §9.4 / §11.5）。
//!
//! 红线：
//! - F1 冻结时固化名单池并生成种子，只公示 `seed_hash`；种子在轮次 `pending_confirm` 之后才可读出；
//! - F2 结果在事务内由引擎确定，动画只是表演；
//! - F3 内定人员在 `win_record.is_fixed` 与 draw_event 载荷中显式标记（不下发界面，由公平性报告披露）；
//! - F4 所有写操作 `BEGIN IMMEDIATE`；
//! - A2 审计与事件载荷不含手机号。

use crate::common::{audit_tx, begin, dberr, invalid, Actor, R};
use lottery_core::activity::{is_editable, ACT_ACTIVE, RULE_BAN, RULE_FIXED};
use lottery_core::draw::*;
use lottery_core::{CoreError, ErrorCode};
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

// ───────── DTO ─────────

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoundView {
    pub id: i64,
    pub activity_id: i64,
    pub ap_id: i64,
    pub name: String,
    pub kind: i64,
    pub parent_round_id: Option<i64>,
    pub status: i64,
    pub status_label: String,
    pub repeat_policy: i64,
    pub batch_size: i64,
    pub drawn_count: i64,
    pub pool_total: Option<i64>,
    pub member_hash: Option<String>,
    pub seed_hash: Option<String>,
    pub algo_ver: String,
    pub prize_name: String,
    pub prize_level: i64,
    pub total_qty: i64,
    pub remaining_qty: i64,
    pub created_by: String,
    pub created_at: i64,
    pub frozen_at: Option<i64>,
    pub started_at: Option<i64>,
    pub finished_at: Option<i64>,
    pub voided_at: Option<i64>,
    pub void_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpsertReq {
    pub id: Option<i64>,
    pub activity_id: i64,
    pub ap_id: i64,
    pub name: String,
    pub repeat_policy: i64,
    pub batch_size: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FreezeResult {
    pub pool_total: i64,
    pub member_hash: String,
    pub seed_hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WinnerView {
    pub id: i64,
    pub seq: i64,
    pub participant_id: i64,
    pub staff_no: String,
    pub name: String,
    pub department: String,
    pub prize_name: String,
    pub claim_code: String,
    pub claim_status: i64,
    /// 不下发给界面：中奖名单可能投给观众看（披露走公平性报告，红线 F3）。
    #[serde(skip)]
    pub is_fixed: bool,
    pub draw_time: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DrawOutcome {
    pub round_id: i64,
    pub winners: Vec<WinnerView>,
    pub drawn_count: i64,
    pub remaining_qty: i64,
    /// 本批是否已把奖项名额抽满（前端据此提示“结束本轮”）。
    pub quota_full: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventView {
    pub id: i64,
    pub round_id: i64,
    pub ts: i64,
    pub actor: String,
    pub kind: String,
    /// 过程快照（含内定明细），只供复算与审计，不下发给界面。
    #[serde(skip)]
    pub payload: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DrawCheck {
    pub draw_index: i64,
    pub ok: bool,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VerifyReport {
    pub round_id: i64,
    pub status: i64,
    pub seed_hash: Option<String>,
    pub member_hash: Option<String>,
    /// 种子是否已公开（轮次进入待确认之后）。
    pub revealed: bool,
    pub seed_hex: Option<String>,
    pub seed_hash_ok: Option<bool>,
    pub member_hash_ok: bool,
    pub draws: Vec<DrawCheck>,
    /// 全部检查通过；未公开种子时只表示“名单池哈希一致”。
    pub ok: bool,
}

/// 大屏/预览共用的状态（红线 U3：两个窗口走同一函数、同一 DTO）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DisplayState {
    pub activity_id: i64,
    pub activity_name: String,
    pub draw_mode: i64,
    pub style: Value,
    pub round: Option<RoundView>,
    pub winners: Vec<WinnerView>,
    /// 滚动 / 转盘上展示的真实候选人姓名（冻结池内仍可中奖的人，只作表演）
    pub candidates: Vec<String>,
    /// 当前应展示“抽奖品”场次时给出，此时忽略 round
    pub game: Option<GameBoard>,
}

/// 大屏上的“抽奖品”盘面：只含姓名、部门与奖项，不含工号与领奖码。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameBoard {
    pub id: i64,
    pub name: String,
    pub status: i64,
    pub seed_hash: String,
    pub segments: Vec<Segment>,
    pub turns: Vec<BoardTurn>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    /// `None` 为空签
    pub ap_id: Option<i64>,
    pub label: String,
    pub left: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardTurn {
    pub seq: i64,
    pub name: String,
    pub department: String,
    pub ap_id: Option<i64>,
    pub prize_name: Option<String>,
}

/// 中奖榜单（按奖项分组，只含已确认的结果）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HonorGroup {
    pub prize_name: String,
    pub winners: Vec<HonorName>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HonorName {
    pub name: String,
    pub department: String,
    /// 仅同名同部门时给出，用于区分
    pub staff_no: Option<String>,
}

pub fn honor_roll(conn: &Connection, activity_id: i64) -> R<Vec<HonorGroup>> {
    let mut st = conn
        .prepare(
            "SELECT w.ap_id, w.prize_name, w.name, w.department, w.staff_no,
                    (SELECT COUNT(DISTINCT x.participant_id) FROM win_record x
                      WHERE x.activity_id=w.activity_id AND x.name=w.name AND x.department=w.department)
             FROM win_record w JOIN draw_round r ON r.id=w.round_id
             WHERE w.activity_id=?1 AND r.status=?2 AND w.claim_status IN (0,1)
             ORDER BY w.prize_level, w.ap_id, w.id",
        )
        .map_err(dberr)?;
    let rows = st
        .query_map(params![activity_id, ROUND_FINISHED], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, i64>(5)?,
            ))
        })
        .map_err(dberr)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(dberr)?;
    let mut out: Vec<(i64, HonorGroup)> = Vec::new();
    for (ap, prize_name, name, department, staff_no, same) in rows {
        let item = HonorName {
            name,
            department,
            staff_no: (same > 1).then_some(staff_no),
        };
        match out.last_mut() {
            Some((a, g)) if *a == ap => g.winners.push(item),
            _ => out.push((
                ap,
                HonorGroup {
                    prize_name,
                    winners: vec![item],
                },
            )),
        }
    }
    Ok(out.into_iter().map(|x| x.1).collect())
}

/// 从冻结池里等间隔取至多 24 个仍可中奖的姓名（确定性，不引入随机源）。
fn candidate_names(conn: &Connection, round_id: i64) -> R<Vec<String>> {
    let row = load(conn, round_id)?;
    if row.status != ROUND_FROZEN && row.status != ROUND_DRAWING && row.status != ROUND_PENDING {
        return Ok(vec![]);
    }
    let blocked = blocked_ids(conn, &row, round_id)?;
    let mut st = conn
        .prepare(
            "SELECT p.id, p.name FROM draw_round d JOIN pool_member m ON m.snapshot_id=d.pool_snapshot_id
             JOIN participant p ON p.id=m.participant_id WHERE d.id=?1 ORDER BY p.id",
        )
        .map_err(dberr)?;
    let all: Vec<String> = st
        .query_map(params![round_id], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
        })
        .map_err(dberr)?
        .filter_map(Result::ok)
        .filter(|x| !blocked.contains(&x.0))
        .map(|x| x.1)
        .collect();
    let step = all.len().div_ceil(24).max(1);
    Ok(all.into_iter().step_by(step).collect())
}

/// 进行中的场次优先；否则取“最近结束的场次”与“最近的抽人轮次”中较新的一个。
fn board(conn: &Connection, activity_id: i64, round_id: Option<i64>) -> R<Option<GameBoard>> {
    let Some(g) = crate::game::latest(conn, activity_id)? else {
        return Ok(None);
    };
    if g.status != ROUND_DRAWING {
        if let Some(r) = round_id {
            let newer: bool = conn
                .query_row(
                    "SELECT COALESCE(r.started_at, r.frozen_at, r.created_at) >= COALESCE(g.closed_at, g.created_at)
                     FROM draw_round r, prize_game g WHERE r.id=?1 AND g.id=?2",
                    params![r, g.id],
                    |x| x.get(0),
                )
                .map_err(dberr)?;
            if newer {
                return Ok(None);
            }
        }
    }
    let mut segments: Vec<Segment> = g
        .items
        .iter()
        .map(|i| Segment {
            ap_id: Some(i.ap_id),
            label: i.prize_name.clone(),
            left: i.left,
        })
        .collect();
    if g.blank_count > 0 {
        segments.push(Segment {
            ap_id: None,
            label: "谢谢参与".into(),
            left: g.blank_left,
        });
    }
    let turns = g
        .turns
        .into_iter()
        .map(|t| BoardTurn {
            seq: t.seq,
            name: t.name,
            department: t.department,
            ap_id: t.ap_id,
            prize_name: t.prize_name,
        })
        .collect();
    Ok(Some(GameBoard {
        id: g.id,
        name: g.name,
        status: g.status,
        seed_hash: g.seed_hash,
        segments,
        turns,
    }))
}

// ───────── 读取 ─────────

const ROUND_SQL: &str =
    "SELECT r.id, r.activity_id, r.ap_id, r.name, r.kind, r.parent_round_id, r.status,
    r.repeat_policy, r.batch_size, r.drawn_count, s.total, s.member_hash, r.seed_hash, r.algo_ver,
    p.name, p.level, ap.total_qty,
    MAX(0, ap.total_qty - COALESCE((SELECT COUNT(*) FROM win_record w WHERE w.ap_id=r.ap_id
          AND (w.claim_status IN (0,1) OR (w.claim_status=2 AND r.kind<>1))),0)),
    r.created_by, r.created_at, r.frozen_at, r.started_at, r.finished_at, r.voided_at, r.void_reason
  FROM draw_round r
  JOIN activity_prize ap ON ap.id=r.ap_id
  JOIN prize p ON p.id=ap.prize_id
  LEFT JOIN pool_snapshot s ON s.id=r.pool_snapshot_id";

fn map_round(r: &rusqlite::Row<'_>) -> rusqlite::Result<RoundView> {
    let status: i64 = r.get(6)?;
    Ok(RoundView {
        id: r.get(0)?,
        activity_id: r.get(1)?,
        ap_id: r.get(2)?,
        name: r.get(3)?,
        kind: r.get(4)?,
        parent_round_id: r.get(5)?,
        status,
        status_label: round_status_label(status).to_string(),
        repeat_policy: r.get(7)?,
        batch_size: r.get(8)?,
        drawn_count: r.get(9)?,
        pool_total: r.get(10)?,
        member_hash: r.get(11)?,
        seed_hash: r.get(12)?,
        algo_ver: r.get(13)?,
        prize_name: r.get(14)?,
        prize_level: r.get(15)?,
        total_qty: r.get(16)?,
        remaining_qty: r.get(17)?,
        created_by: r.get(18)?,
        created_at: r.get(19)?,
        frozen_at: r.get(20)?,
        started_at: r.get(21)?,
        finished_at: r.get(22)?,
        voided_at: r.get(23)?,
        void_reason: r.get(24)?,
    })
}

pub fn get(conn: &Connection, id: i64) -> R<RoundView> {
    conn.query_row(
        &format!("{ROUND_SQL} WHERE r.id=?1"),
        params![id],
        map_round,
    )
    .optional()
    .map_err(dberr)?
    .ok_or_else(|| CoreError::new(ErrorCode::NotFound))
}

pub fn list(conn: &Connection, activity_id: i64) -> R<Vec<RoundView>> {
    let mut st = conn
        .prepare(&format!("{ROUND_SQL} WHERE r.activity_id=?1 ORDER BY r.id"))
        .map_err(dberr)?;
    let rows = st
        .query_map(params![activity_id], map_round)
        .map_err(dberr)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(dberr)?;
    Ok(rows)
}

/// 本轮的中奖记录（按序号；`include_void=false` 时排除已作废）。
pub fn winners(conn: &Connection, round_id: i64, include_void: bool) -> R<Vec<WinnerView>> {
    let sql = format!(
        "SELECT id, seq, participant_id, staff_no, name, department, prize_name, claim_code,
                claim_status, is_fixed, draw_time
         FROM win_record WHERE round_id=?1 {} ORDER BY seq",
        if include_void {
            ""
        } else {
            "AND claim_status<>3"
        }
    );
    let mut st = conn.prepare(&sql).map_err(dberr)?;
    let rows = st
        .query_map(params![round_id], |r| {
            Ok(WinnerView {
                id: r.get(0)?,
                seq: r.get(1)?,
                participant_id: r.get(2)?,
                staff_no: r.get(3)?,
                name: r.get(4)?,
                department: r.get(5)?,
                prize_name: r.get(6)?,
                claim_code: r.get(7)?,
                claim_status: r.get(8)?,
                is_fixed: r.get::<_, i64>(9)? == 1,
                draw_time: r.get(10)?,
            })
        })
        .map_err(dberr)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(dberr)?;
    Ok(rows)
}

pub fn events(conn: &Connection, round_id: i64) -> R<Vec<EventView>> {
    let mut st = conn
        .prepare("SELECT id, round_id, ts, actor, kind, payload FROM draw_event WHERE round_id=?1 ORDER BY id")
        .map_err(dberr)?;
    let rows = st
        .query_map(params![round_id], |r| {
            let p: String = r.get(5)?;
            Ok(EventView {
                id: r.get(0)?,
                round_id: r.get(1)?,
                ts: r.get(2)?,
                actor: r.get(3)?,
                kind: r.get(4)?,
                payload: serde_json::from_str(&p).unwrap_or(Value::Null),
            })
        })
        .map_err(dberr)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(dberr)?;
    Ok(rows)
}

/// 大屏/预览状态：优先取“进行中”的轮次（冻结/开奖/待确认），否则取最近一轮。
pub fn display_state(conn: &Connection, activity_id: i64) -> R<DisplayState> {
    let (name, mode): (String, i64) = conn
        .query_row(
            "SELECT name, draw_mode FROM activity WHERE id=?1",
            params![activity_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(dberr)?
        .ok_or_else(|| CoreError::new(ErrorCode::NotFound))?;
    let rid: Option<i64> = conn
        .query_row(
            "SELECT id FROM draw_round WHERE activity_id=?1 AND status<>0 AND kind<>2
             ORDER BY (status IN (1,2,3)) DESC, COALESCE(started_at, frozen_at, created_at) DESC, id DESC LIMIT 1",
            params![activity_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(dberr)?;
    let (round, ws) = match rid {
        Some(id) => (Some(get(conn, id)?), winners(conn, id, false)?),
        None => (None, vec![]),
    };
    let candidates = match rid {
        Some(id) => candidate_names(conn, id)?,
        None => vec![],
    };
    let game = board(conn, activity_id, rid)?;
    Ok(DisplayState {
        candidates,
        game,
        activity_id,
        activity_name: name,
        draw_mode: mode,
        // 三层优先级由 Rust 统一解析（PV-29）：大屏拿到的是完整样式
        style: lottery_core::style::resolve(&crate::activity::style_get(conn, activity_id)?),
        round,
        winners: ws,
    })
}

/// 启动扫描（§11.5 崩溃矩阵）：仍处于“开奖中”的轮次，提示人工核验后收束或重抽。
pub fn unfinished(conn: &Connection) -> R<Vec<RoundView>> {
    let mut st = conn
        .prepare(&format!(
            "{ROUND_SQL} WHERE r.kind<>2 AND r.status=?1 ORDER BY r.id"
        ))
        .map_err(dberr)?;
    let rows = st
        .query_map(params![ROUND_DRAWING], map_round)
        .map_err(dberr)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(dberr)?;
    Ok(rows)
}

// ───────── 内部工具 ─────────

pub(crate) struct Row {
    pub(crate) activity_id: i64,
    pub(crate) ap_id: i64,
    pub(crate) prize_id: i64,
    pub(crate) status: i64,
    pub(crate) policy: i64,
    pub(crate) batch: i64,
    pub(crate) kind: i64,
}

pub(crate) fn load(tx: &Connection, id: i64) -> R<Row> {
    tx.query_row(
        "SELECT r.activity_id, r.ap_id, ap.prize_id, r.status, r.repeat_policy, r.batch_size, r.kind
         FROM draw_round r JOIN activity_prize ap ON ap.id=r.ap_id WHERE r.id=?1",
        params![id],
        |r| {
            Ok(Row {
                activity_id: r.get(0)?,
                ap_id: r.get(1)?,
                prize_id: r.get(2)?,
                status: r.get(3)?,
                policy: r.get(4)?,
                batch: r.get(5)?,
                kind: r.get(6)?,
            })
        },
    )
    .optional()
    .map_err(dberr)?
    .ok_or_else(|| CoreError::new(ErrorCode::NotFound))
}

pub(crate) fn remaining(tx: &Transaction<'_>, ap_id: i64) -> R<i64> {
    tx.query_row(
        "SELECT remaining_qty FROM v_activity_prize_progress WHERE ap_id=?1",
        params![ap_id],
        |r| r.get(0),
    )
    .map_err(dberr)
}

/// 本轮还能抽多少个：普通轮 = 奖项剩余名额；补抽轮 = 剩余名额 + 已弃奖名额（弃奖仍占名额，PV-05，由补抽轮“接手”）。
pub(crate) fn quota_left(tx: &Transaction<'_>, ap_id: i64, kind: i64) -> R<i64> {
    let base = remaining(tx, ap_id)?;
    if kind != KIND_REDRAW {
        return Ok(base);
    }
    let forfeited: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM win_record WHERE ap_id=?1 AND claim_status=2",
            params![ap_id],
            |x| x.get(0),
        )
        .map_err(dberr)?;
    Ok(base + forfeited)
}

fn activity_status(tx: &Transaction<'_>, id: i64) -> R<i64> {
    tx.query_row(
        "SELECT status FROM activity WHERE id=?1",
        params![id],
        |r| r.get(0),
    )
    .map_err(dberr)
}

fn reject_game_round(r: &Row) -> R<()> {
    if r.kind == KIND_GAME {
        return Err(CoreError::with_msg(
            ErrorCode::IllegalTransition,
            "这是“抽奖品”场次的记录，请在抽奖控制台的“抽奖品”区域操作。",
        ));
    }
    Ok(())
}

pub(crate) fn require_active(tx: &Transaction<'_>, activity_id: i64) -> R<()> {
    if activity_status(tx, activity_id)? != ACT_ACTIVE {
        return Err(CoreError::new(ErrorCode::ActivityInactive));
    }
    Ok(())
}

fn set_status(tx: &Transaction<'_>, id: i64, from: i64, to: i64) -> R<()> {
    let n = tx
        .execute(
            "UPDATE draw_round SET status=?1 WHERE id=?2 AND status=?3",
            params![to, id, from],
        )
        .map_err(dberr)?;
    if n != 1 {
        return Err(CoreError::new(ErrorCode::IllegalTransition));
    }
    Ok(())
}

pub(crate) fn push_event(
    tx: &Transaction<'_>,
    round: i64,
    now: i64,
    actor: &str,
    kind: &str,
    p: &Value,
) -> R<()> {
    tx.execute(
        "INSERT INTO draw_event(round_id, ts, actor, kind, payload) VALUES (?1,?2,?3,?4,?5)",
        params![round, now, actor, kind, p.to_string()],
    )
    .map_err(dberr)?;
    Ok(())
}

fn validate_round(name: &str, policy: i64, batch: i64) -> R<String> {
    let name = name.trim();
    if name.is_empty()
        || name.chars().count() > 60
        || lottery_core::roster::has_forbidden_chars(name)
    {
        return Err(invalid(
            "轮次名称需为 1–60 个字，且不能含 < > ; \" = 等符号，请修改后重新保存。",
        ));
    }
    validate_repeat_policy(policy)?;
    if !(1..=lottery_core::constants::MAX_BATCH as i64).contains(&batch) {
        return Err(invalid("每批抽取人数需为 1–100，请调整后重新保存。"));
    }
    Ok(name.to_string())
}

// ───────── 增删改 ─────────

/// 新建/修改轮次（仅草稿可改）。批量人数不得超过奖项剩余名额（E4005）。
pub fn upsert(conn: &mut Connection, who: Actor<'_>, req: &UpsertReq, now: i64) -> R<i64> {
    let name = validate_round(&req.name, req.repeat_policy, req.batch_size)?;
    let tx = begin(conn)?;
    let act_st =
        activity_status(&tx, req.activity_id).map_err(|_| CoreError::new(ErrorCode::NotFound))?;
    if !is_editable(act_st) {
        return Err(CoreError::new(ErrorCode::ActivityInactive));
    }
    let ap_ok: Option<i64> = tx
        .query_row(
            "SELECT id FROM activity_prize WHERE id=?1 AND activity_id=?2",
            params![req.ap_id, req.activity_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(dberr)?;
    if ap_ok.is_none() {
        return Err(CoreError::new(ErrorCode::NotFound));
    }
    let kind = match req.id {
        Some(id) => load(&tx, id)?.kind,
        None => 0,
    };
    // 一个奖项只建一个轮次；弃奖或提前收束留下的名额走“补抽”
    if kind == 0 {
        let used: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM draw_round WHERE ap_id=?1 AND status<>?2 AND id<>?3",
                params![req.ap_id, ROUND_VOIDED, req.id.unwrap_or(0)],
                |r| r.get(0),
            )
            .map_err(dberr)?;
        if used > 0 {
            return Err(CoreError::with_msg(
                ErrorCode::StateConflict,
                "该奖项已经建过轮次，请选择其他奖项。剩余名额请在原轮次上点“补抽”。",
            ));
        }
    }
    let left = quota_left(&tx, req.ap_id, kind)?;
    if left < req.batch_size {
        return Err(CoreError::with_msg(
            ErrorCode::QuotaFull,
            format!(
                "该奖项只剩 {} 个名额，每批不能抽 {} 人。请调小每批人数，或先在活动里调整奖项数量。",
                left.max(0),
                req.batch_size
            ),
        ));
    }
    let id = match req.id {
        Some(id) => {
            let r = load(&tx, id)?;
            if r.status != ROUND_DRAFT {
                return Err(CoreError::with_msg(
                    ErrorCode::IllegalTransition,
                    "只有草稿轮次可以修改。已冻结的轮次请先解冻。",
                ));
            }
            tx.execute(
                "UPDATE draw_round SET name=?1, ap_id=?2, repeat_policy=?3, batch_size=?4 WHERE id=?5",
                params![name, req.ap_id, req.repeat_policy, req.batch_size, id],
            )
            .map_err(dberr)?;
            id
        }
        None => {
            tx.execute(
                "INSERT INTO draw_round(activity_id, ap_id, name, kind, status, repeat_policy, batch_size,
                                        algo_ver, created_by, created_at)
                 VALUES (?1,?2,?3,0,0,?4,?5,?6,?7,?8)",
                params![
                    req.activity_id,
                    req.ap_id,
                    name,
                    req.repeat_policy,
                    req.batch_size,
                    lottery_core::constants::ALGO_VER,
                    who.username,
                    now
                ],
            )
            .map_err(dberr)?;
            tx.last_insert_rowid()
        }
    };
    audit_tx(
        &tx,
        now,
        who,
        "ROUND_UPSERT",
        "round",
        &id.to_string(),
        json!({"name": name, "batch": req.batch_size, "policy": req.repeat_policy}),
    )?;
    tx.commit().map_err(dberr)?;
    Ok(id)
}

/// 删除轮次（仅草稿且无中奖记录）。
pub fn delete(conn: &mut Connection, who: Actor<'_>, id: i64, now: i64) -> R<()> {
    let tx = begin(conn)?;
    let r = load(&tx, id)?;
    if r.status != ROUND_DRAFT {
        return Err(CoreError::with_msg(
            ErrorCode::IllegalTransition,
            "只有草稿轮次可以删除。",
        ));
    }
    tx.execute("DELETE FROM draw_round WHERE id=?1", params![id])
        .map_err(dberr)?;
    audit_tx(
        &tx,
        now,
        who,
        "ROUND_DELETE",
        "round",
        &id.to_string(),
        json!({}),
    )?;
    tx.commit().map_err(dberr)
}

// ───────── 四步开奖 ─────────

/// 冻结：固化名单池 + 生成种子，公示 `seed_hash`（F1）。
pub fn freeze(conn: &mut Connection, who: Actor<'_>, id: i64, now: i64) -> R<FreezeResult> {
    let tx = begin(conn)?;
    let r = load(&tx, id)?;
    next_round_status(r.status, RoundAction::Freeze)?;
    require_active(&tx, r.activity_id)?;
    let left = quota_left(&tx, r.ap_id, r.kind)?;
    if left < r.batch {
        return Err(CoreError::with_msg(
            ErrorCode::QuotaFull,
            format!(
                "该奖项只剩 {} 个名额，本轮每批要抽 {} 人。请编辑本轮，把每批人数改为不超过剩余名额。",
                left.max(0),
                r.batch
            ),
        ));
    }
    // 池 = 活动名单池 ∩ 正常状态人员，剔除对该奖项的“禁止中此奖”（活动级与全局级）
    let members: Vec<(i64, String, String, String, i64)> = {
        let mut st = tx
            .prepare(
                "SELECT p.id, p.staff_no, p.name, p.department, p.weight
                 FROM activity_member m JOIN participant p ON p.id=m.participant_id
                 WHERE m.activity_id=?1 AND p.status=0
                   AND NOT EXISTS (SELECT 1 FROM staff_prize_rule x
                        WHERE x.participant_id=p.id AND x.prize_id=?2 AND x.rule_type=?3
                          AND (x.activity_id IS NULL OR x.activity_id=?1))
                 ORDER BY p.id",
            )
            .map_err(dberr)?;
        let v = st
            .query_map(params![r.activity_id, r.prize_id, RULE_BAN], |x| {
                Ok((x.get(0)?, x.get(1)?, x.get(2)?, x.get(3)?, x.get(4)?))
            })
            .map_err(dberr)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(dberr)?;
        v
    };
    if (members.len() as i64) < r.batch {
        return Err(CoreError::with_msg(
            ErrorCode::PoolTooSmall,
            format!(
                "名单池里可参加本奖项抽取的只有 {} 人，少于每批 {} 人。请到活动的“名单池”补充人员，或编辑本轮调小每批人数。",
                members.len(),
                r.batch
            ),
        ));
    }
    ensure_fixed_reachable(&tx, &r, id, &members.iter().map(|m| m.0).collect())?;
    let core_members: Vec<Member> = members
        .iter()
        .map(|m| Member {
            participant_id: m.0,
            staff_no: m.1.clone(),
            weight: m.4,
        })
        .collect();
    let mh = member_hash(&core_members);
    let seed = new_seed()?;
    let sh = seed_hash(&seed, id);
    tx.execute(
        "INSERT INTO pool_snapshot(round_id, taken_at, member_hash, total) VALUES (?1,?2,?3,?4)",
        params![id, now, mh, members.len() as i64],
    )
    .map_err(dberr)?;
    let snap = tx.last_insert_rowid();
    {
        let mut ins = tx
            .prepare(
                "INSERT INTO pool_member(snapshot_id, participant_id, staff_no, name, department, weight)
                 VALUES (?1,?2,?3,?4,?5,?6)",
            )
            .map_err(dberr)?;
        for m in &members {
            ins.execute(params![snap, m.0, m.1, m.2, m.3, m.4])
                .map_err(dberr)?;
        }
    }
    tx.execute(
        "UPDATE draw_round SET status=?1, pool_snapshot_id=?2, seed=?3, seed_hash=?4, frozen_at=?5 WHERE id=?6",
        params![ROUND_FROZEN, snap, seal_seed(&seed)?, sh, now, id],
    )
    .map_err(dberr)?;
    push_event(
        &tx,
        id,
        now,
        who.username,
        "freeze",
        &json!({"poolTotal": members.len(), "memberHash": mh, "seedHash": sh}),
    )?;
    audit_tx(
        &tx,
        now,
        who,
        "ROUND_FREEZE",
        "round",
        &id.to_string(),
        json!({"poolTotal": members.len(), "memberHash": mh, "seedHash": sh}),
    )?;
    tx.commit().map_err(dberr)?;
    Ok(FreezeResult {
        pool_total: members.len() as i64,
        member_hash: mh,
        seed_hash: sh,
    })
}

/// 解冻：仅未开奖（无中奖记录），丢弃快照与种子。
pub fn unfreeze(conn: &mut Connection, who: Actor<'_>, id: i64, now: i64) -> R<()> {
    let tx = begin(conn)?;
    let r = load(&tx, id)?;
    next_round_status(r.status, RoundAction::Unfreeze)?;
    let snap: Option<i64> = tx
        .query_row(
            "SELECT pool_snapshot_id FROM draw_round WHERE id=?1",
            params![id],
            |x| x.get(0),
        )
        .map_err(dberr)?;
    let won: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM win_record WHERE round_id=?1",
            params![id],
            |x| x.get(0),
        )
        .map_err(dberr)?;
    if won > 0 {
        return Err(CoreError::new(ErrorCode::IllegalTransition));
    }
    tx.execute(
        "UPDATE draw_round SET status=0, pool_snapshot_id=NULL, seed=NULL, seed_hash=NULL, frozen_at=NULL WHERE id=?1",
        params![id],
    )
    .map_err(dberr)?;
    if let Some(s) = snap {
        tx.execute("DELETE FROM pool_member WHERE snapshot_id=?1", params![s])
            .map_err(dberr)?;
        tx.execute("DELETE FROM pool_snapshot WHERE id=?1", params![s])
            .map_err(dberr)?;
    }
    push_event(&tx, id, now, who.username, "unfreeze", &json!({}))?;
    audit_tx(
        &tx,
        now,
        who,
        "ROUND_UNFREEZE",
        "round",
        &id.to_string(),
        json!({}),
    )?;
    tx.commit().map_err(dberr)
}

pub fn start(conn: &mut Connection, who: Actor<'_>, id: i64, now: i64) -> R<()> {
    let tx = begin(conn)?;
    let r = load(&tx, id)?;
    let to = next_round_status(r.status, RoundAction::Start)?;
    require_active(&tx, r.activity_id)?;
    let games: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM prize_game WHERE activity_id=?1 AND status=?2",
            params![r.activity_id, ROUND_DRAWING],
            |x| x.get(0),
        )
        .map_err(dberr)?;
    if games > 0 {
        return Err(CoreError::with_msg(
            ErrorCode::StateConflict,
            "“抽奖品”还在进行中，请先结束本场，再开始抽人轮次。",
        ));
    }
    let has_hash: Option<String> = tx
        .query_row(
            "SELECT seed_hash FROM draw_round WHERE id=?1",
            params![id],
            |x| x.get(0),
        )
        .map_err(dberr)?;
    if has_hash.is_none() {
        return Err(CoreError::new(ErrorCode::RoundNotFrozen));
    }
    let snap = load_snapshot(&tx, id)?.ok_or_else(|| CoreError::new(ErrorCode::RoundNotFrozen))?;
    ensure_fixed_reachable(&tx, &r, id, &snap.members.iter().map(|m| m.0).collect())?;
    set_status(&tx, id, r.status, to)?;
    tx.execute(
        "UPDATE draw_round SET started_at=?1 WHERE id=?2",
        params![now, id],
    )
    .map_err(dberr)?;
    push_event(&tx, id, now, who.username, "start", &json!({}))?;
    audit_tx(
        &tx,
        now,
        who,
        "ROUND_START",
        "round",
        &id.to_string(),
        json!({}),
    )?;
    tx.commit().map_err(dberr)
}

struct Snapshot {
    member_hash: String,
    members: Vec<(i64, String, String, String, i64)>,
}

fn load_snapshot(tx: &Transaction<'_>, round_id: i64) -> R<Option<Snapshot>> {
    let head: Option<(i64, String)> = tx
        .query_row(
            "SELECT id, member_hash FROM pool_snapshot WHERE round_id=?1",
            params![round_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(dberr)?;
    let Some((id, member_hash)) = head else {
        return Ok(None);
    };
    let mut st = tx
        .prepare("SELECT participant_id, staff_no, name, department, weight FROM pool_member WHERE snapshot_id=?1 ORDER BY participant_id")
        .map_err(dberr)?;
    let members = st
        .query_map(params![id], |x| {
            Ok((x.get(0)?, x.get(1)?, x.get(2)?, x.get(3)?, x.get(4)?))
        })
        .map_err(dberr)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(dberr)?;
    Ok(Some(Snapshot {
        member_hash,
        members,
    }))
}

fn snapshot_hash(s: &Snapshot) -> String {
    let ms: Vec<Member> = s
        .members
        .iter()
        .map(|m| Member {
            participant_id: m.0,
            staff_no: m.1.clone(),
            weight: m.4,
        })
        .collect();
    member_hash(&ms)
}

/// 进程级种子保护密钥（PV-35）：启动/恢复主密钥后由壳层设置。有密钥时种子以 AES-256-GCM 密文落库，
/// 防止持有数据库文件的人在开奖前读出种子预测结果；无密钥（钥匙串降级）时退化为明文，不阻断业务。
static SEED_KEY: std::sync::RwLock<Option<lottery_core::crypto::MasterKey>> =
    std::sync::RwLock::new(None);

pub fn set_seed_key(k: Option<lottery_core::crypto::MasterKey>) {
    if let Ok(mut g) = SEED_KEY.write() {
        *g = k;
    }
}

fn seed_key() -> Option<lottery_core::crypto::MasterKey> {
    SEED_KEY.read().ok().and_then(|g| *g)
}

/// 落库形态：32 字节 = 明文（降级）；其余 = 密文。
pub(crate) fn seal_seed(seed: &Seed) -> R<Vec<u8>> {
    match seed_key() {
        Some(k) => lottery_core::crypto::seal_secret(&k, seed),
        None => Ok(seed.to_vec()),
    }
}

pub(crate) fn open_seed(blob: Vec<u8>) -> R<Seed> {
    let plain = if blob.len() == 32 {
        blob
    } else {
        let k = seed_key().ok_or_else(|| CoreError::new(ErrorCode::KeyUnavailable))?;
        lottery_core::crypto::open_secret(&k, &blob)?
    };
    plain
        .try_into()
        .map_err(|_| CoreError::new(ErrorCode::PoolMismatch))
}

pub(crate) fn read_seed(tx: &Transaction<'_>, id: i64) -> R<(Seed, String)> {
    let (blob, sh): (Option<Vec<u8>>, Option<String>) = tx
        .query_row(
            "SELECT seed, seed_hash FROM draw_round WHERE id=?1",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(dberr)?;
    let (Some(blob), Some(sh)) = (blob, sh) else {
        return Err(CoreError::new(ErrorCode::RoundNotFrozen));
    };
    Ok((open_seed(blob)?, sh))
}

/// 抽取一批（§11.5 单事务：校验 → 过滤 → 引擎定人 → 落库）。
pub fn draw(conn: &mut Connection, who: Actor<'_>, id: i64, now: i64) -> R<DrawOutcome> {
    let tx = begin(conn)?;
    let r = load(&tx, id)?;
    reject_game_round(&r)?;
    next_round_status(r.status, RoundAction::Draw)?;
    require_active(&tx, r.activity_id)?;
    let left = quota_left(&tx, r.ap_id, r.kind)?;
    if left <= 0 {
        return Err(CoreError::new(ErrorCode::QuotaFull));
    }
    let (seed, sh) = read_seed(&tx, id)?;
    // 哨兵（E4008）：种子与公示哈希一致；快照成员与冻结时哈希一致
    if seed_hash(&seed, id) != sh {
        return Err(CoreError::new(ErrorCode::PoolMismatch));
    }
    let snap = load_snapshot(&tx, id)?.ok_or_else(|| CoreError::new(ErrorCode::RoundNotFrozen))?;
    if snapshot_hash(&snap) != snap.member_hash {
        return Err(CoreError::new(ErrorCode::PoolMismatch));
    }
    let batch = r.batch.min(left) as usize;

    // 过滤：当前被禁抽/回收站、禁奖规则、重复策略
    let blocked = blocked_ids(&tx, &r, id)?;
    let eligible: Vec<(i64, i64)> = snap
        .members
        .iter()
        .filter(|m| !blocked.contains(&m.0))
        .map(|m| (m.0, m.4))
        .collect();
    let excluded = snap.members.len() - eligible.len();
    if eligible.is_empty() {
        return Err(CoreError::new(ErrorCode::NoEligible));
    }
    if eligible.len() < batch {
        return Err(CoreError::with_msg(
            ErrorCode::RepeatPolicy,
            format!(
                "按当前重复中奖策略，可抽取人数只有 {} 人，少于本批 {} 人。请调小每批人数，或结束本轮后另建一轮。",
                eligible.len(),
                batch
            ),
        ));
    }
    let fixed = fixed_ids(&tx, &r)?;
    let draw_index: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM draw_event WHERE round_id=?1 AND kind='draw'",
            params![id],
            |x| x.get(0),
        )
        .map_err(dberr)?;
    let picked = pick(&seed, id, draw_index, &eligible, &fixed, batch);
    if picked.len() < batch {
        return Err(CoreError::new(ErrorCode::RepeatPolicy));
    }

    let (prize_name, prize_level): (String, i64) = tx
        .query_row(
            "SELECT p.name, p.level FROM activity_prize ap JOIN prize p ON p.id=ap.prize_id WHERE ap.id=?1",
            params![r.ap_id],
            |x| Ok((x.get(0)?, x.get(1)?)),
        )
        .map_err(dberr)?;
    let mut seq: i64 = tx
        .query_row(
            "SELECT COALESCE(MAX(seq),0) FROM win_record WHERE round_id=?1",
            params![id],
            |x| x.get(0),
        )
        .map_err(dberr)?;
    let mut ids = Vec::with_capacity(picked.len());
    for p in &picked {
        seq += 1;
        let (no, name, dept, ptype): (String, String, String, i64) = tx
            .query_row(
                "SELECT staff_no, name, department, ptype FROM participant WHERE id=?1",
                params![p.participant_id],
                |x| Ok((x.get(0)?, x.get(1)?, x.get(2)?, x.get(3)?)),
            )
            .map_err(dberr)?;
        let code = unique_claim_code(&tx)?;
        tx.execute(
            "INSERT INTO win_record(round_id, activity_id, ap_id, participant_id, prize_name, prize_level,
                staff_no, name, department, ptype, seq, draw_time, drawn_by, claim_status, claim_code, is_fixed, created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,0,?14,?15,?12)",
            params![id, r.activity_id, r.ap_id, p.participant_id, prize_name, prize_level, no, name, dept, ptype,
                    seq, now, who.username, code, p.is_fixed as i64],
        )
        .map_err(dberr)?;
        ids.push(p.participant_id);
    }
    let fixed_cnt = picked.iter().filter(|p| p.is_fixed).count();
    let fixed_ids_used: Vec<i64> = picked
        .iter()
        .filter(|p| p.is_fixed)
        .map(|p| p.participant_id)
        .collect();
    push_event(
        &tx,
        id,
        now,
        who.username,
        "draw",
        &json!({
            "drawIndex": draw_index, "batch": batch, "algoVer": lottery_core::constants::ALGO_VER,
            "eligibleHash": eligible_hash(&eligible),
            "eligible": eligible.iter().map(|(a, b)| json!([a, b])).collect::<Vec<_>>(),
            "fixedCandidates": fixed, "winners": ids, "fixedWinners": fixed_ids_used, "excluded": excluded,
        }),
    )?;
    push_event(
        &tx,
        id,
        now,
        who.username,
        "winners",
        &json!({"count": ids.len(), "fixed": fixed_cnt, "seqFrom": seq - ids.len() as i64 + 1, "seqTo": seq}),
    )?;
    audit_tx(
        &tx,
        now,
        who,
        "LOTTERY_DRAW",
        "round",
        &id.to_string(),
        json!({"count": ids.len(), "fixed": fixed_cnt, "seqFrom": seq - ids.len() as i64 + 1, "seqTo": seq, "seedHash": sh}),
    )?;
    let out = DrawOutcome {
        round_id: id,
        winners: winners_after(&tx, id, seq - ids.len() as i64)?,
        drawn_count: tx
            .query_row(
                "SELECT drawn_count FROM draw_round WHERE id=?1",
                params![id],
                |x| x.get(0),
            )
            .map_err(dberr)?,
        remaining_qty: quota_left(&tx, r.ap_id, r.kind)?,
        quota_full: quota_left(&tx, r.ap_id, r.kind)? == 0,
    };
    tx.commit().map_err(dberr)?;
    Ok(out)
}

fn winners_after(tx: &Transaction<'_>, round: i64, after_seq: i64) -> R<Vec<WinnerView>> {
    let all = winners(tx, round, true)?;
    Ok(all.into_iter().filter(|w| w.seq > after_seq).collect())
}

pub(crate) fn unique_claim_code(tx: &Transaction<'_>) -> R<String> {
    for _ in 0..8 {
        let c = new_claim_code()?;
        let n: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM win_record WHERE claim_code=?1",
                params![c],
                |x| x.get(0),
            )
            .map_err(dberr)?;
        if n == 0 {
            return Ok(c);
        }
    }
    Err(CoreError::new(ErrorCode::StateConflict))
}

/// 内定人员当前抽不到时拒绝冻结/开奖，而不是抽取时静默跳过。提示里不带人员信息（操作员可能无内定权限）。
fn ensure_fixed_reachable(
    tx: &Transaction<'_>,
    r: &Row,
    round_id: i64,
    pool: &std::collections::HashSet<i64>,
) -> R<()> {
    let fixed = fixed_ids(tx, r)?;
    if fixed.is_empty() {
        return Ok(());
    }
    let blocked = blocked_ids(tx, r, round_id)?;
    let n = fixed
        .iter()
        .filter(|id| !pool.contains(id) || blocked.contains(id))
        .count();
    if n > 0 {
        return Err(CoreError::with_msg(
            ErrorCode::StateConflict,
            format!("本奖项有 {n} 位内定人员当前抽不到（不在名单池、已禁抽，或按本轮的重复中奖策略已被排除）。请用有内定权限的账号到活动的“策略”页核对，或修改本轮的重复中奖策略后再试。"),
        ));
    }
    Ok(())
}

/// 尚未兑现的内定人员：在本奖项已有有效中奖记录的不再重复指定。
fn fixed_ids(tx: &Transaction<'_>, r: &Row) -> R<Vec<i64>> {
    let mut st = tx
        .prepare(
            "SELECT participant_id FROM staff_prize_rule
             WHERE activity_id=?1 AND prize_id=?2 AND rule_type=?3
               AND participant_id NOT IN
                   (SELECT participant_id FROM win_record WHERE ap_id=?4 AND claim_status<>3)
             ORDER BY participant_id",
        )
        .map_err(dberr)?;
    let v = st
        .query_map(
            params![r.activity_id, r.prize_id, RULE_FIXED, r.ap_id],
            |x| x.get(0),
        )
        .map_err(dberr)?
        .collect::<Result<Vec<i64>, _>>()
        .map_err(dberr)?;
    Ok(v)
}

fn blocked_ids(tx: &Connection, r: &Row, round_id: i64) -> R<std::collections::HashSet<i64>> {
    let mut set = std::collections::HashSet::new();
    let mut add = |sql: &str, ps: &[&dyn rusqlite::ToSql]| -> R<()> {
        let mut st = tx.prepare(sql).map_err(dberr)?;
        let rows = st.query_map(ps, |x| x.get::<_, i64>(0)).map_err(dberr)?;
        for v in rows {
            set.insert(v.map_err(dberr)?);
        }
        Ok(())
    };
    // 冻结后被禁抽/删除的人
    add(
        "SELECT p.id FROM participant p JOIN pool_member m ON m.participant_id=p.id
         JOIN draw_round d ON d.pool_snapshot_id=m.snapshot_id WHERE d.id=?1 AND p.status<>0",
        &[&round_id],
    )?;
    // 禁奖规则（活动级 + 全局级）
    add(
        "SELECT participant_id FROM staff_prize_rule WHERE prize_id=?1 AND rule_type=?2
         AND (activity_id IS NULL OR activity_id=?3)",
        &[&r.prize_id, &RULE_BAN, &r.activity_id],
    )?;
    match r.policy {
        POLICY_ROUND => add(
            "SELECT participant_id FROM win_record WHERE round_id=?1 AND claim_status<>3",
            &[&round_id],
        )?,
        POLICY_ACTIVITY => add(
            "SELECT participant_id FROM win_record WHERE activity_id=?1 AND claim_status<>3",
            &[&r.activity_id],
        )?,
        _ => {}
    }
    let _ = r.kind;
    Ok(set)
}

/// 收束本轮（名额满或提前结束）→ 待确认。
pub fn finish(conn: &mut Connection, who: Actor<'_>, id: i64, now: i64) -> R<()> {
    let tx = begin(conn)?;
    let r = load(&tx, id)?;
    reject_game_round(&r)?;
    let to = next_round_status(r.status, RoundAction::Finish)?;
    let n: i64 = tx
        .query_row(
            "SELECT drawn_count FROM draw_round WHERE id=?1",
            params![id],
            |x| x.get(0),
        )
        .map_err(dberr)?;
    if n == 0 {
        return Err(CoreError::with_msg(
            ErrorCode::IllegalTransition,
            "本轮还没有抽出任何人，不能收束。请先抽取，或回到上一步。",
        ));
    }
    set_status(&tx, id, r.status, to)?;
    push_event(&tx, id, now, who.username, "finish", &json!({"drawn": n}))?;
    audit_tx(
        &tx,
        now,
        who,
        "ROUND_FINISH",
        "round",
        &id.to_string(),
        json!({"drawn": n}),
    )?;
    tx.commit().map_err(dberr)
}

/// 确认有效 → 完成（占名额）。轮后自动备份由上层在事务外触发（M4 备份落地前为空操作，PV-30）。
pub fn confirm(conn: &mut Connection, who: Actor<'_>, id: i64, now: i64) -> R<()> {
    let tx = begin(conn)?;
    let r = load(&tx, id)?;
    reject_game_round(&r)?;
    let to = next_round_status(r.status, RoundAction::Confirm)?;
    // 结果生效前自动复算一次：种子、名单池、抽取事件、中奖记录四者必须互相对得上
    ensure_verifiable(&tx, id)?;
    set_status(&tx, id, r.status, to)?;
    tx.execute(
        "UPDATE draw_round SET finished_at=?1 WHERE id=?2",
        params![now, id],
    )
    .map_err(dberr)?;
    push_event(
        &tx,
        id,
        now,
        who.username,
        "confirm",
        &json!({"verified": true}),
    )?;
    audit_tx(
        &tx,
        now,
        who,
        "ROUND_CONFIRM",
        "round",
        &id.to_string(),
        json!({}),
    )?;
    tx.commit().map_err(dberr)
}

/// 确认前的数据互验；不通过则拒绝确认，保留现场。
fn ensure_verifiable(tx: &Transaction<'_>, id: i64) -> R<()> {
    let (blob, sh): (Option<Vec<u8>>, Option<String>) = tx
        .query_row(
            "SELECT seed, seed_hash FROM draw_round WHERE id=?1",
            params![id],
            |x| Ok((x.get(0)?, x.get(1)?)),
        )
        .map_err(dberr)?;
    let snap = load_snapshot(tx, id)?;
    let ok = match (blob.and_then(|b| open_seed(b).ok()), snap) {
        (Some(seed), Some(snap)) => {
            sh.as_deref() == Some(seed_hash(&seed, id).as_str())
                && snapshot_hash(&snap) == snap.member_hash
                && replay(tx, id, &seed, &snap)?.iter().all(|d| d.ok)
        }
        _ => false,
    };
    if ok {
        return Ok(());
    }
    Err(CoreError::with_msg(
        ErrorCode::PoolMismatch,
        "复算校验未通过，本轮结果不能确认。请不要删除或重置数据，到“运维与备份”导出诊断包并联系审计人员；如需重抽，请填写理由作废本轮。",
    ))
}

/// 作废（仅待确认态；理由必填，E1001）：本轮中奖记录一并作废，释放名额。
pub fn void(conn: &mut Connection, who: Actor<'_>, id: i64, reason: &str, now: i64) -> R<()> {
    let reason = reason.trim();
    if reason.is_empty() || reason.chars().count() > 200 {
        return Err(CoreError::with_msg(
            ErrorCode::InvalidParam,
            "请填写作废理由（200 字以内），便于日后追溯。",
        ));
    }
    let tx = begin(conn)?;
    let r = load(&tx, id)?;
    reject_game_round(&r)?;
    let to = next_round_status(r.status, RoundAction::Void)?;
    set_status(&tx, id, r.status, to)?;
    tx.execute(
        "UPDATE draw_round SET voided_at=?1, void_reason=?2 WHERE id=?3",
        params![now, reason, id],
    )
    .map_err(dberr)?;
    let n = tx
        .execute(
            "UPDATE win_record SET claim_status=3, void_reason=?1 WHERE round_id=?2 AND claim_status<>3",
            params![reason, id],
        )
        .map_err(dberr)?;
    push_event(&tx, id, now, who.username, "void", &json!({"records": n}))?;
    audit_tx(
        &tx,
        now,
        who,
        "ROUND_VOID",
        "round",
        &id.to_string(),
        json!({"records": n, "reason": reason}),
    )?;
    tx.commit().map_err(dberr)
}

/// 补抽：基于已完成轮次新建一轮（kind=1，溯源 parent）。
pub fn redraw(
    conn: &mut Connection,
    who: Actor<'_>,
    base_round_id: i64,
    reason: &str,
    batch_size: i64,
    now: i64,
) -> R<i64> {
    let reason = reason.trim();
    if reason.is_empty() || reason.chars().count() > 200 {
        return Err(CoreError::with_msg(
            ErrorCode::InvalidParam,
            "请填写补抽理由（200 字以内）。",
        ));
    }
    let tx = begin(conn)?;
    let base = load(&tx, base_round_id).map_err(|_| CoreError::new(ErrorCode::RedrawBroken))?;
    if base.status != ROUND_FINISHED {
        return Err(CoreError::with_msg(
            ErrorCode::IllegalTransition,
            "只有已完成的轮次才能补抽。请先确认本轮结果。",
        ));
    }
    require_active(&tx, base.activity_id)?;
    // 溯源链完整性：若基础轮自己是补抽轮，其 parent 必须存在
    let parent: Option<i64> = tx
        .query_row(
            "SELECT parent_round_id FROM draw_round WHERE id=?1",
            params![base_round_id],
            |x| x.get(0),
        )
        .map_err(dberr)?;
    if let Some(p) = parent {
        if load(&tx, p).is_err() {
            return Err(CoreError::new(ErrorCode::RedrawBroken));
        }
    }
    let left = quota_left(&tx, base.ap_id, KIND_REDRAW)?;
    if left <= 0 {
        return Err(CoreError::with_msg(
            ErrorCode::QuotaFull,
            "该奖项没有空出的名额，无需补抽。如需增加名额，请先调整奖项数量。",
        ));
    }
    let batch = batch_size
        .clamp(1, left)
        .min(lottery_core::constants::MAX_BATCH as i64);
    let name: String = tx
        .query_row(
            "SELECT name FROM draw_round WHERE id=?1",
            params![base_round_id],
            |x| x.get(0),
        )
        .map_err(dberr)?;
    tx.execute(
        "INSERT INTO draw_round(activity_id, ap_id, name, kind, parent_round_id, status, repeat_policy, batch_size,
                                algo_ver, created_by, created_at)
         VALUES (?1,?2,?3,1,?4,0,?5,?6,?7,?8,?9)",
        params![base.activity_id, base.ap_id, format!("{name}·补抽"), base_round_id, base.policy, batch,
                lottery_core::constants::ALGO_VER, who.username, now],
    )
    .map_err(dberr)?;
    let id = tx.last_insert_rowid();
    push_event(
        &tx,
        id,
        now,
        who.username,
        "redraw",
        &json!({"baseRoundId": base_round_id, "reason": reason}),
    )?;
    audit_tx(
        &tx,
        now,
        who,
        "ROUND_REDRAW",
        "round",
        &id.to_string(),
        json!({"baseRoundId": base_round_id, "reason": reason, "batch": batch}),
    )?;
    tx.commit().map_err(dberr)?;
    Ok(id)
}

// ───────── 公平性复算 ─────────

/// 复算（F1）：校验 seed ↔ seed_hash、快照 ↔ member_hash，并逐次重放抽取与落库结果比对。
/// 种子仅在轮次进入待确认之后公开；此前只校验名单池哈希，不返回种子。
pub fn verify(conn: &mut Connection, who: Actor<'_>, id: i64, now: i64) -> R<VerifyReport> {
    let tx = begin(conn)?;
    let r = load(&tx, id)?;
    let (seed_blob, seed_hash_db): (Option<Vec<u8>>, Option<String>) = tx
        .query_row(
            "SELECT seed, seed_hash FROM draw_round WHERE id=?1",
            params![id],
            |x| Ok((x.get(0)?, x.get(1)?)),
        )
        .map_err(dberr)?;
    let snap = load_snapshot(&tx, id)?;
    let member_hash_db = snap.as_ref().map(|s| s.member_hash.clone());
    let member_ok = snap
        .as_ref()
        .map(|s| snapshot_hash(s) == s.member_hash)
        .unwrap_or(true);
    let revealed = r.status >= ROUND_PENDING;
    // 抽奖品的容器轮次没有名单快照，按整场的签复算
    if r.kind == KIND_GAME {
        let game_id: i64 = tx
            .query_row(
                "SELECT game_id FROM prize_game_item WHERE round_id=?1",
                params![id],
                |x| x.get(0),
            )
            .map_err(dberr)?;
        let g = crate::game::get(&tx, game_id)?;
        let c = crate::game::check(&tx, game_id)?;
        let rep = VerifyReport {
            round_id: id,
            status: r.status,
            seed_hash: Some(g.seed_hash),
            member_hash: None,
            revealed,
            seed_hash_ok: revealed.then_some(c.ok),
            seed_hex: g.seed_hex,
            member_hash_ok: true,
            draws: vec![DrawCheck {
                draw_index: 0,
                ok: c.ok,
                note: c.note,
            }],
            ok: c.ok,
        };
        audit_tx(
            &tx,
            now,
            who,
            "FAIRNESS_VERIFY",
            "round",
            &id.to_string(),
            json!({"ok": rep.ok, "revealed": revealed}),
        )?;
        tx.commit().map_err(dberr)?;
        return Ok(rep);
    }
    let mut rep = VerifyReport {
        round_id: id,
        status: r.status,
        seed_hash: seed_hash_db.clone(),
        member_hash: member_hash_db,
        revealed,
        seed_hex: None,
        seed_hash_ok: None,
        member_hash_ok: member_ok,
        draws: vec![],
        ok: member_ok,
    };
    if revealed {
        if let (Some(blob), Some(snap)) = (seed_blob, snap) {
            let seed: Option<Seed> = open_seed(blob).ok();
            match seed {
                None => {
                    rep.seed_hash_ok = Some(false);
                    rep.ok = false;
                }
                Some(seed) => {
                    rep.seed_hex = Some(hex::encode(seed));
                    let sh_ok = seed_hash_db.as_deref() == Some(seed_hash(&seed, id).as_str());
                    rep.seed_hash_ok = Some(sh_ok);
                    rep.draws = replay(&tx, id, &seed, &snap)?;
                    rep.ok = sh_ok && member_ok && rep.draws.iter().all(|d| d.ok);
                }
            }
        } else {
            rep.ok = false;
        }
    }
    audit_tx(
        &tx,
        now,
        who,
        "FAIRNESS_VERIFY",
        "round",
        &id.to_string(),
        json!({"ok": rep.ok, "revealed": revealed}),
    )?;
    tx.commit().map_err(dberr)?;
    Ok(rep)
}

fn replay(tx: &Transaction<'_>, id: i64, seed: &Seed, snap: &Snapshot) -> R<Vec<DrawCheck>> {
    let evs: Vec<(String,)> = {
        let mut st = tx
            .prepare("SELECT payload FROM draw_event WHERE round_id=?1 AND kind='draw' ORDER BY id")
            .map_err(dberr)?;
        let v = st
            .query_map(params![id], |x| Ok((x.get::<_, String>(0)?,)))
            .map_err(dberr)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(dberr)?;
        v
    };
    let weights: std::collections::HashMap<i64, i64> =
        snap.members.iter().map(|m| (m.0, m.4)).collect();
    // 逐次的中奖记录（按 seq 顺序，含已作废）
    let all = winners(tx, id, true)?;
    let mut cursor = 0usize;
    let mut out = Vec::new();
    for (i, (payload,)) in evs.iter().enumerate() {
        let idx = i as i64;
        let p: Value = serde_json::from_str(payload).unwrap_or(Value::Null);
        let chk = |ok: bool, note: &str| DrawCheck {
            draw_index: idx,
            ok,
            note: note.to_string(),
        };
        let elig: Vec<(i64, i64)> = p["eligible"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|e| Some((e[0].as_i64()?, e[1].as_i64()?)))
                    .collect()
            })
            .unwrap_or_default();
        if p["drawIndex"].as_i64() != Some(idx) {
            out.push(chk(false, "抽取序号不连续"));
            continue;
        }
        if p["eligibleHash"].as_str() != Some(eligible_hash(&elig).as_str()) {
            out.push(chk(false, "候选名单哈希与记录不符"));
            continue;
        }
        if !elig.iter().all(|(pid, w)| weights.get(pid) == Some(w)) {
            out.push(chk(false, "候选名单含快照之外的人员或权重被改动"));
            continue;
        }
        let batch = p["batch"].as_u64().unwrap_or(0) as usize;
        let fixed: Vec<i64> = p["fixedCandidates"]
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_i64).collect())
            .unwrap_or_default();
        let picked = pick(seed, id, idx, &elig, &fixed, batch);
        let expect: Vec<i64> = picked.iter().map(|x| x.participant_id).collect();
        let recorded: Vec<i64> = p["winners"]
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_i64).collect())
            .unwrap_or_default();
        if expect != recorded {
            out.push(chk(false, "按种子复算的结果与事件记录不一致"));
            continue;
        }
        let slice = all.get(cursor..cursor + expect.len());
        cursor += expect.len();
        let rec_ok = slice
            .map(|s| s.iter().map(|w| w.participant_id).collect::<Vec<_>>() == expect)
            .unwrap_or(false);
        if !rec_ok {
            out.push(chk(false, "复算结果与中奖记录不一致"));
            continue;
        }
        out.push(chk(true, "一致"));
    }
    if cursor != all.len() {
        out.push(DrawCheck {
            draw_index: evs.len() as i64,
            ok: false,
            note: "存在没有抽取事件对应的中奖记录".into(),
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
