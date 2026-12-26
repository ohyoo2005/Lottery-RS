//! 活动仓储（§10.2-C/D）：活动 CRUD、奖项绑定、名单池、状态迁移、样式配置。

use crate::common::{audit_tx, begin, conflict, dberr, Actor, Page, PageReq, R};
use lottery_core::activity::{
    is_editable, next_status, validate_activity, Action, ACT_ACTIVE, ACT_ARCHIVED, ACT_DRAFT,
};
use lottery_core::roster::{field_error, like_escape};
use lottery_core::{CoreError, ErrorCode};
use rusqlite::types::Value as Sql;
use rusqlite::{params, params_from_iter, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

const MAX_QTY: i64 = 100_000;
const MAX_STYLE_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityView {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub draw_mode: i64,
    pub status: i64,
    pub plan_start: Option<i64>,
    pub plan_end: Option<i64>,
    pub created_by: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub prize_count: i64,
    pub member_count: i64,
}

const ACT_SELECT: &str =
    "SELECT a.id, a.name, a.description, a.draw_mode, a.status, a.plan_start, a.plan_end,
        a.created_by, a.created_at, a.updated_at,
        (SELECT COUNT(*) FROM activity_prize ap WHERE ap.activity_id = a.id),
        (SELECT COUNT(*) FROM activity_member m JOIN participant p ON p.id = m.participant_id
          WHERE m.activity_id = a.id AND p.status <> 2)
 FROM activity a";

fn map_act(r: &rusqlite::Row<'_>) -> rusqlite::Result<ActivityView> {
    Ok(ActivityView {
        id: r.get(0)?,
        name: r.get(1)?,
        description: r.get(2)?,
        draw_mode: r.get(3)?,
        status: r.get(4)?,
        plan_start: r.get(5)?,
        plan_end: r.get(6)?,
        created_by: r.get(7)?,
        created_at: r.get(8)?,
        updated_at: r.get(9)?,
        prize_count: r.get(10)?,
        member_count: r.get(11)?,
    })
}

pub fn page(
    conn: &Connection,
    status: Option<i64>,
    keyword: Option<&str>,
    pg: PageReq,
) -> R<Page<ActivityView>> {
    let mut w = vec!["1=1".to_string()];
    let mut p: Vec<Sql> = vec![];
    if let Some(s) = status {
        w.push("a.status = ?".into());
        p.push(Sql::Integer(s));
    }
    if let Some(k) = keyword.map(str::trim).filter(|k| !k.is_empty()) {
        w.push("a.name LIKE ? ESCAPE '\\'".into());
        p.push(Sql::Text(format!("%{}%", like_escape(k))));
    }
    let w = w.join(" AND ");
    let total: i64 = conn
        .query_row(
            &format!("SELECT COUNT(*) FROM activity a WHERE {w}"),
            params_from_iter(p.iter()),
            |r| r.get(0),
        )
        .map_err(dberr)?;
    let (off, size) = pg.offset();
    p.push(Sql::Integer(size));
    p.push(Sql::Integer(off));
    let mut st = conn
        .prepare(&format!(
            "{ACT_SELECT} WHERE {w} ORDER BY a.id DESC LIMIT ? OFFSET ?"
        ))
        .map_err(dberr)?;
    let items = st
        .query_map(params_from_iter(p.iter()), map_act)
        .map_err(dberr)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(dberr)?;
    Ok(Page {
        total,
        page: pg.norm().0,
        size,
        items,
    })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityPrizeView {
    pub ap_id: i64,
    pub prize_id: i64,
    pub prize_name: String,
    pub prize_level: i64,
    pub total_qty: i64,
    pub drawn_qty: i64,
    pub remaining_qty: i64,
    /// 因弃奖空出、可用“补抽”补上的名额。
    pub redraw_qty: i64,
    pub sort_order: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityDetail {
    #[serde(flatten)]
    pub activity: ActivityView,
    pub prizes: Vec<ActivityPrizeView>,
}

fn load(conn: &Connection, id: i64) -> R<ActivityView> {
    conn.query_row(
        &format!("{ACT_SELECT} WHERE a.id = ?1"),
        params![id],
        map_act,
    )
    .optional()
    .map_err(dberr)?
    .ok_or_else(|| CoreError::new(ErrorCode::NotFound))
}

/// 详情 + 各奖项进度（来自视图 `v_activity_prize_progress`，不落冗余列）。
pub fn get(conn: &Connection, id: i64) -> R<ActivityDetail> {
    let activity = load(conn, id)?;
    let mut st = conn
        .prepare(
            "SELECT ap.id, ap.prize_id, p.name, p.level, v.total_qty, v.drawn_qty, MAX(0, v.remaining_qty),
                    ap.sort_order,
                    MAX(0, v.total_qty - (SELECT COUNT(*) FROM win_record w
                                          WHERE w.ap_id = ap.id AND w.claim_status IN (0,1)))
                      - MAX(0, v.remaining_qty)
             FROM activity_prize ap
             JOIN prize p ON p.id = ap.prize_id
             JOIN v_activity_prize_progress v ON v.ap_id = ap.id
             WHERE ap.activity_id = ?1 ORDER BY ap.sort_order, ap.id",
        )
        .map_err(dberr)?;
    let prizes = st
        .query_map(params![id], |r| {
            Ok(ActivityPrizeView {
                ap_id: r.get(0)?,
                prize_id: r.get(1)?,
                prize_name: r.get(2)?,
                prize_level: r.get(3)?,
                total_qty: r.get(4)?,
                drawn_qty: r.get(5)?,
                remaining_qty: r.get(6)?,
                sort_order: r.get(7)?,
                redraw_qty: r.get(8)?,
            })
        })
        .map_err(dberr)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(dberr)?;
    Ok(ActivityDetail { activity, prizes })
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityReq {
    pub id: Option<i64>,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_mode")]
    pub draw_mode: i64,
    pub plan_start: Option<i64>,
    pub plan_end: Option<i64>,
}

fn default_mode() -> i64 {
    1
}

fn status_of(tx: &Connection, id: i64) -> R<i64> {
    tx.query_row(
        "SELECT status FROM activity WHERE id=?1",
        params![id],
        |r| r.get(0),
    )
    .optional()
    .map_err(dberr)?
    .ok_or_else(|| CoreError::new(ErrorCode::NotFound))
}

fn require_editable(tx: &Connection, id: i64) -> R<i64> {
    let st = status_of(tx, id)?;
    if !is_editable(st) {
        return Err(conflict(format!(
            "活动当前为「{}」，已不能修改。如需调整，请新建活动。",
            lottery_core::activity::status_label(st)
        )));
    }
    Ok(st)
}

pub fn upsert(conn: &mut Connection, who: Actor<'_>, req: &ActivityReq, now: i64) -> R<i64> {
    let (name, desc) = validate_activity(
        &req.name,
        &req.description,
        req.draw_mode,
        req.plan_start,
        req.plan_end,
    )?;
    let tx = begin(conn)?;
    let (id, action) = match req.id {
        Some(id) => {
            require_editable(&tx, id)?;
            tx.execute(
                "UPDATE activity SET name=?1, description=?2, draw_mode=?3, plan_start=?4, plan_end=?5,
                        updated_at=?6 WHERE id=?7",
                params![name, desc, req.draw_mode, req.plan_start, req.plan_end, now, id],
            )
            .map_err(dberr)?;
            (id, "ACTIVITY_UPDATE")
        }
        None => {
            tx.execute(
                "INSERT INTO activity(name, description, draw_mode, plan_start, plan_end, created_by,
                        created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?7)",
                params![name, desc, req.draw_mode, req.plan_start, req.plan_end, who.username, now],
            )
            .map_err(dberr)?;
            (tx.last_insert_rowid(), "ACTIVITY_CREATE")
        }
    };
    audit_tx(
        &tx,
        now,
        who,
        action,
        "activity",
        &id.to_string(),
        json!({"name": name, "drawMode": req.draw_mode}),
    )?;
    tx.commit().map_err(dberr)?;
    Ok(id)
}

/// 删除活动：仅草稿、且尚无轮次；需输入活动名称确认（E1006）。
pub fn delete(
    conn: &mut Connection,
    who: Actor<'_>,
    id: i64,
    confirm_text: &str,
    now: i64,
) -> R<()> {
    let tx = begin(conn)?;
    let (name, st): (String, i64) = tx
        .query_row(
            "SELECT name, status FROM activity WHERE id=?1",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(dberr)?
        .ok_or_else(|| CoreError::new(ErrorCode::NotFound))?;
    if st != ACT_DRAFT {
        return Err(conflict(
            "只有“草稿”状态的活动可以删除。已开始的活动请使用“结束/归档”。",
        ));
    }
    if confirm_text != name {
        return Err(CoreError::new(ErrorCode::ConfirmMismatch));
    }
    let rounds: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM draw_round WHERE activity_id=?1",
            params![id],
            |r| r.get(0),
        )
        .map_err(dberr)?;
    if rounds > 0 {
        return Err(conflict(format!(
            "该活动已建立 {rounds} 个轮次，不能删除。请先删除轮次。"
        )));
    }
    for sql in [
        "DELETE FROM staff_prize_rule WHERE activity_id=?1",
        "DELETE FROM activity_member WHERE activity_id=?1",
        "DELETE FROM activity_prize WHERE activity_id=?1",
        "DELETE FROM activity WHERE id=?1",
    ] {
        tx.execute(sql, params![id]).map_err(dberr)?;
    }
    audit_tx(
        &tx,
        now,
        who,
        "ACTIVITY_DELETE",
        "activity",
        &id.to_string(),
        json!({"name": name}),
    )?;
    tx.commit().map_err(dberr)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusChange {
    pub status: i64,
    /// 激活时名单池为空：提示但不阻断（§9.1）。
    pub pool_empty: bool,
}

pub fn set_status(
    conn: &mut Connection,
    who: Actor<'_>,
    id: i64,
    action: Action,
    now: i64,
) -> R<StatusChange> {
    let tx = begin(conn)?;
    let cur = status_of(&tx, id)?;
    let to = next_status(cur, action)?;
    let mut pool_empty = false;
    match action {
        Action::Activate if cur == ACT_DRAFT => {
            let n: i64 = tx
                .query_row(
                    "SELECT COUNT(*) FROM activity_prize WHERE activity_id=?1",
                    params![id],
                    |r| r.get(0),
                )
                .map_err(dberr)?;
            if n == 0 {
                return Err(conflict("活动还没有绑定任何奖项，不能激活。请先绑定奖项。"));
            }
        }
        Action::Complete => {
            let busy: i64 = tx
                .query_row(
                    "SELECT COUNT(*) FROM draw_round WHERE activity_id=?1 AND status IN (2,3)",
                    params![id],
                    |r| r.get(0),
                )
                .map_err(dberr)?;
            if busy > 0 {
                return Err(conflict(format!(
                    "还有 {busy} 个轮次正在开奖或待确认，请先确认或作废后再结束活动。"
                )));
            }
        }
        _ => {}
    }
    if to == ACT_ACTIVE {
        pool_empty = member_count(&tx, id)? == 0;
    }
    tx.execute(
        "UPDATE activity SET status=?1, updated_at=?2,
           archived_at=CASE WHEN ?1=4 THEN ?2 ELSE archived_at END WHERE id=?3",
        params![to, now, id],
    )
    .map_err(dberr)?;
    let act = if to == ACT_ARCHIVED {
        "ACTIVITY_ARCHIVE"
    } else {
        "ACTIVITY_STATUS_CHANGE"
    };
    audit_tx(
        &tx,
        now,
        who,
        act,
        "activity",
        &id.to_string(),
        json!({"from": cur, "to": to}),
    )?;
    tx.commit().map_err(dberr)?;
    Ok(StatusChange {
        status: to,
        pool_empty,
    })
}

// ───────── 奖项绑定 ─────────

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BindReq {
    pub activity_id: i64,
    pub prize_id: i64,
    pub total_qty: i64,
}

fn check_qty(q: i64) -> R<()> {
    if !(0..=MAX_QTY).contains(&q) {
        return Err(field_error("数量", &format!("应为 0–{MAX_QTY} 的整数")));
    }
    Ok(())
}

pub fn prize_bind(conn: &mut Connection, who: Actor<'_>, req: &BindReq, now: i64) -> R<i64> {
    check_qty(req.total_qty)?;
    let tx = begin(conn)?;
    require_editable(&tx, req.activity_id)?;
    let enabled: Option<i64> = tx
        .query_row(
            "SELECT is_enabled FROM prize WHERE id=?1",
            params![req.prize_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(dberr)?;
    match enabled {
        None => return Err(CoreError::new(ErrorCode::NotFound)),
        Some(0) => {
            return Err(conflict(
                "该奖项已停用，不能绑定。请先在奖项库启用，或选择其他奖项。",
            ))
        }
        _ => {}
    }
    let next: i64 = tx
        .query_row(
            "SELECT COALESCE(MAX(sort_order), 0) + 1 FROM activity_prize WHERE activity_id=?1",
            params![req.activity_id],
            |r| r.get(0),
        )
        .map_err(dberr)?;
    let res = tx.execute(
        "INSERT INTO activity_prize(activity_id, prize_id, total_qty, sort_order) VALUES (?1,?2,?3,?4)",
        params![req.activity_id, req.prize_id, req.total_qty, next],
    );
    match res {
        Ok(_) => {}
        Err(e) if e.sqlite_error_code() == Some(rusqlite::ErrorCode::ConstraintViolation) => {
            return Err(conflict("该奖项已绑定到本活动，请直接修改数量。"))
        }
        Err(e) => return Err(dberr(e)),
    }
    let ap = tx.last_insert_rowid();
    audit_tx(
        &tx,
        now,
        who,
        "ACTIVITY_PRIZE_BIND",
        "activity_prize",
        &ap.to_string(),
        json!({"activityId": req.activity_id, "prizeId": req.prize_id, "totalQty": req.total_qty}),
    )?;
    tx.commit().map_err(dberr)?;
    Ok(ap)
}

fn ap_row(tx: &Connection, ap_id: i64) -> R<(i64, i64)> {
    tx.query_row(
        "SELECT activity_id, prize_id FROM activity_prize WHERE id=?1",
        params![ap_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()
    .map_err(dberr)?
    .ok_or_else(|| CoreError::new(ErrorCode::NotFound))
}

/// 调整数量。数量不得低于已占名额（有效 + 待领取/已领取/弃奖）。
pub fn prize_update(
    conn: &mut Connection,
    who: Actor<'_>,
    ap_id: i64,
    total_qty: i64,
    now: i64,
) -> R<()> {
    check_qty(total_qty)?;
    let tx = begin(conn)?;
    let (act, prize) = ap_row(&tx, ap_id)?;
    require_editable(&tx, act)?;
    let drawn: i64 = tx
        .query_row(
            "SELECT drawn_qty FROM v_activity_prize_progress WHERE ap_id=?1",
            params![ap_id],
            |r| r.get(0),
        )
        .map_err(dberr)?;
    if total_qty < drawn {
        return Err(conflict(format!(
            "该奖项已占用 {drawn} 个名额，数量不能少于已占用数。"
        )));
    }
    tx.execute(
        "UPDATE activity_prize SET total_qty=?1 WHERE id=?2",
        params![total_qty, ap_id],
    )
    .map_err(dberr)?;
    audit_tx(
        &tx,
        now,
        who,
        "ACTIVITY_PRIZE_BIND",
        "activity_prize",
        &ap_id.to_string(),
        json!({"activityId": act, "prizeId": prize, "totalQty": total_qty, "updated": true}),
    )?;
    tx.commit().map_err(dberr)
}

/// 解绑：已有轮次或有效中奖记录时禁止（§10.2-C）；同时清理该活动下该奖项的策略规则并写入审计。
pub fn prize_unbind(conn: &mut Connection, who: Actor<'_>, ap_id: i64, now: i64) -> R<()> {
    let tx = begin(conn)?;
    let (act, prize) = ap_row(&tx, ap_id)?;
    require_editable(&tx, act)?;
    let used: i64 = tx
        .query_row(
            "SELECT (SELECT COUNT(*) FROM draw_round WHERE ap_id=?1) + (SELECT COUNT(*) FROM win_record WHERE ap_id=?1)",
            params![ap_id],
            |r| r.get(0),
        )
        .map_err(dberr)?;
    if used > 0 {
        return Err(conflict(
            "该奖项已有轮次或中奖记录，不能解绑。如需停用，请在奖项库中将其“停用”。",
        ));
    }
    let rules = tx
        .execute(
            "DELETE FROM staff_prize_rule WHERE activity_id=?1 AND prize_id=?2",
            params![act, prize],
        )
        .map_err(dberr)?;
    tx.execute("DELETE FROM activity_prize WHERE id=?1", params![ap_id])
        .map_err(dberr)?;
    audit_tx(
        &tx,
        now,
        who,
        "ACTIVITY_PRIZE_UNBIND",
        "activity_prize",
        &ap_id.to_string(),
        json!({"activityId": act, "prizeId": prize, "removedRules": rules}),
    )?;
    tx.commit().map_err(dberr)
}

pub fn prize_sort(conn: &mut Connection, activity_id: i64, ap_ids: &[i64]) -> R<()> {
    let tx = begin(conn)?;
    require_editable(&tx, activity_id)?;
    for (i, id) in ap_ids.iter().enumerate() {
        tx.execute(
            "UPDATE activity_prize SET sort_order=?1 WHERE id=?2 AND activity_id=?3",
            params![i as i64 + 1, id, activity_id],
        )
        .map_err(dberr)?;
    }
    tx.commit().map_err(dberr)
}

// ───────── 名单池 ─────────

fn member_count(tx: &Connection, id: i64) -> R<i64> {
    tx.query_row(
        "SELECT COUNT(*) FROM activity_member m JOIN participant p ON p.id=m.participant_id
         WHERE m.activity_id=?1 AND p.status<>2",
        params![id],
        |r| r.get(0),
    )
    .map_err(dberr)
}

/// 加入名单池：`ids=None` 表示“名单库内全部未删除人员”。返回新增人数（已在池内的不重复）。
pub fn pool_add(
    conn: &mut Connection,
    who: Actor<'_>,
    activity_id: i64,
    ids: Option<&[i64]>,
    now: i64,
) -> R<usize> {
    let tx = begin(conn)?;
    require_editable(&tx, activity_id)?;
    let added = match ids {
        None => tx
            .execute(
                "INSERT OR IGNORE INTO activity_member(activity_id, participant_id, added_at)
                 SELECT ?1, id, ?2 FROM participant WHERE status<>2",
                params![activity_id, now],
            )
            .map_err(dberr)?,
        Some(ids) => {
            if ids.is_empty() || ids.len() > lottery_core::constants::MAX_IMPORT_ROWS {
                return Err(field_error(
                    "人员",
                    "请选择要加入的人员（单次不超过 2 万人）",
                ));
            }
            let mut n = 0;
            for id in ids {
                n += tx
                    .execute(
                        "INSERT OR IGNORE INTO activity_member(activity_id, participant_id, added_at)
                         SELECT ?1, id, ?2 FROM participant WHERE id=?3 AND status<>2",
                        params![activity_id, now, id],
                    )
                    .map_err(dberr)?;
            }
            n
        }
    };
    audit_tx(
        &tx,
        now,
        who,
        "ACTIVITY_UPDATE",
        "activity",
        &activity_id.to_string(),
        json!({"poolAdded": added, "all": ids.is_none()}),
    )?;
    tx.commit().map_err(dberr)?;
    Ok(added)
}

/// 按人员类型把名单库内未删除的人员加入名单池（FR-06）。返回新增人数。
pub fn pool_add_type(
    conn: &mut Connection,
    who: Actor<'_>,
    activity_id: i64,
    ptype: i64,
    now: i64,
) -> R<usize> {
    let tx = begin(conn)?;
    require_editable(&tx, activity_id)?;
    let added = tx
        .execute(
            "INSERT OR IGNORE INTO activity_member(activity_id, participant_id, added_at)
             SELECT ?1, id, ?2 FROM participant WHERE status<>2 AND ptype=?3",
            params![activity_id, now, ptype],
        )
        .map_err(dberr)?;
    audit_tx(
        &tx,
        now,
        who,
        "ACTIVITY_UPDATE",
        "activity",
        &activity_id.to_string(),
        json!({"poolAdded": added, "ptype": ptype}),
    )?;
    tx.commit().map_err(dberr)?;
    Ok(added)
}

pub fn pool_remove(
    conn: &mut Connection,
    who: Actor<'_>,
    activity_id: i64,
    ids: &[i64],
    now: i64,
) -> R<usize> {
    if ids.is_empty() {
        return Err(field_error("人员", "请选择要移出的人员"));
    }
    let tx = begin(conn)?;
    require_editable(&tx, activity_id)?;
    let mut n = 0;
    for id in ids {
        n += tx
            .execute(
                "DELETE FROM activity_member WHERE activity_id=?1 AND participant_id=?2",
                params![activity_id, id],
            )
            .map_err(dberr)?;
    }
    audit_tx(
        &tx,
        now,
        who,
        "ACTIVITY_UPDATE",
        "activity",
        &activity_id.to_string(),
        json!({"poolRemoved": n}),
    )?;
    tx.commit().map_err(dberr)?;
    Ok(n)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PoolMember {
    pub id: i64,
    pub staff_no: String,
    pub name: String,
    pub department: String,
    pub status: i64,
    pub weight: i64,
}

pub fn pool_page(
    conn: &Connection,
    activity_id: i64,
    keyword: Option<&str>,
    pg: PageReq,
) -> R<Page<PoolMember>> {
    load(conn, activity_id)?;
    let like = keyword
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .map(|k| format!("%{}%", like_escape(k)));
    let filter = "m.activity_id=?1 AND p.status<>2 AND (?2 IS NULL OR p.name LIKE ?2 ESCAPE '\\'
                  OR p.staff_no LIKE ?2 ESCAPE '\\' OR p.department LIKE ?2 ESCAPE '\\')";
    let total: i64 = conn
        .query_row(
            &format!("SELECT COUNT(*) FROM activity_member m JOIN participant p ON p.id=m.participant_id WHERE {filter}"),
            params![activity_id, like],
            |r| r.get(0),
        )
        .map_err(dberr)?;
    let (off, size) = pg.offset();
    let mut st = conn
        .prepare(&format!(
            "SELECT p.id, p.staff_no, p.name, p.department, p.status, p.weight
             FROM activity_member m JOIN participant p ON p.id=m.participant_id
             WHERE {filter} ORDER BY p.sort_order, p.id LIMIT ?3 OFFSET ?4"
        ))
        .map_err(dberr)?;
    let items = st
        .query_map(params![activity_id, like, size, off], |r| {
            Ok(PoolMember {
                id: r.get(0)?,
                staff_no: r.get(1)?,
                name: r.get(2)?,
                department: r.get(3)?,
                status: r.get(4)?,
                weight: r.get(5)?,
            })
        })
        .map_err(dberr)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(dberr)?;
    Ok(Page {
        total,
        page: pg.norm().0,
        size,
        items,
    })
}

/// 从上一场复制名单池（R9）。只复制未删除人员；返回新增人数。
pub fn pool_copy(conn: &mut Connection, who: Actor<'_>, from: i64, to: i64, now: i64) -> R<usize> {
    if from == to {
        return Err(conflict("来源活动与目标活动不能相同，请重新选择。"));
    }
    let tx = begin(conn)?;
    status_of(&tx, from)?;
    require_editable(&tx, to)?;
    let n = tx
        .execute(
            "INSERT OR IGNORE INTO activity_member(activity_id, participant_id, added_at)
             SELECT ?2, m.participant_id, ?3 FROM activity_member m
             JOIN participant p ON p.id=m.participant_id
             WHERE m.activity_id=?1 AND p.status<>2",
            params![from, to, now],
        )
        .map_err(dberr)?;
    audit_tx(
        &tx,
        now,
        who,
        "ACTIVITY_POOL_COPY",
        "activity",
        &to.to_string(),
        json!({"from": from, "added": n}),
    )?;
    tx.commit().map_err(dberr)?;
    Ok(n)
}

// ───────── 样式配置 ─────────

/// 读取样式 JSON（未设置返回空对象）。
pub fn style_get(conn: &Connection, id: i64) -> R<Value> {
    let s: String = conn
        .query_row(
            "SELECT style_config FROM activity WHERE id=?1",
            params![id],
            |r| r.get(0),
        )
        .optional()
        .map_err(dberr)?
        .ok_or_else(|| CoreError::new(ErrorCode::NotFound))?;
    Ok(serde_json::from_str(&s).unwrap_or_else(|_| json!({})))
}

fn depth(v: &Value) -> usize {
    match v {
        Value::Array(a) => 1 + a.iter().map(depth).max().unwrap_or(0),
        Value::Object(o) => 1 + o.values().map(depth).max().unwrap_or(0),
        _ => 0,
    }
}

/// 保存样式 JSON：结构校验（对象、≤64KB、嵌套≤8 层）+ Rust 侧字段级 Schema 与对比度校验（PV-21/29）。
pub fn style_set(conn: &mut Connection, who: Actor<'_>, id: i64, style: &Value, now: i64) -> R<()> {
    let text = style.to_string();
    if !style.is_object() || text.len() > MAX_STYLE_BYTES || depth(style) > 8 {
        return Err(CoreError::with_msg(
            ErrorCode::InvalidParam,
            "样式配置格式不正确（需为 JSON 对象，不超过 64KB、8 层嵌套），请检查后重新保存。",
        ));
    }
    lottery_core::style::validate(style)?;
    let tx = begin(conn)?;
    require_editable(&tx, id)?;
    tx.execute(
        "UPDATE activity SET style_config=?1, updated_at=?2 WHERE id=?3",
        params![text, now, id],
    )
    .map_err(dberr)?;
    audit_tx(
        &tx,
        now,
        who,
        "ACTIVITY_UPDATE",
        "activity",
        &id.to_string(),
        json!({"style": true, "bytes": text.len()}),
    )?;
    tx.commit().map_err(dberr)
}

#[cfg(test)]
mod tests;
