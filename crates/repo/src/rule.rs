//! 策略规则仓储（§10.2-C prize_rule_*）：内定（1）与禁止中此奖（2）。
//!
//! 红线 F3：内定必须有理由、专用权限（在 ipc 守卫）、审计留痕，且不可隐藏——
//! 规则落库即会进入公平性报告（M3/M4）。

use crate::common::{audit_tx, begin, dberr, Actor, R};
use lottery_core::activity::{is_editable, validate_rule, RULE_BAN, RULE_FIXED};
use lottery_core::{CoreError, ErrorCode};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::json;

fn conflict(msg: impl Into<String>) -> CoreError {
    CoreError::with_msg(ErrorCode::StateConflict, msg)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleView {
    pub id: i64,
    /// `None` 表示全局规则（适用于所有活动）。
    pub activity_id: Option<i64>,
    pub prize_id: i64,
    pub prize_name: String,
    pub participant_id: i64,
    pub staff_no: String,
    pub name: String,
    pub rule_type: i64,
    pub reason: String,
    pub created_by: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetReq {
    pub activity_id: Option<i64>,
    pub prize_id: i64,
    pub participant_ids: Vec<i64>,
    pub rule_type: i64,
    #[serde(default)]
    pub reason: String,
}

/// 公平性闸门（PV-33）：该活动的该奖项只要有轮次处于冻结/开奖中/待确认，就不允许再改内定/禁奖，
/// 否则公示的名单池与种子哈希之后会被悄悄改变结果。作废或确认后即可恢复修改。
fn ensure_no_live_round(tx: &rusqlite::Transaction<'_>, activity_id: i64, prize_id: i64) -> R<()> {
    let n: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM draw_round r JOIN activity_prize ap ON ap.id=r.ap_id
             WHERE ap.activity_id=?1 AND ap.prize_id=?2 AND r.status IN (1,2,3)",
            params![activity_id, prize_id],
            |r| r.get(0),
        )
        .map_err(dberr)?;
    if n > 0 {
        return Err(conflict(
            "该奖项有轮次已冻结或正在开奖，策略已锁定。请先确认或作废该轮次后再修改。",
        ));
    }
    Ok(())
}

/// 设置规则（幂等：已存在的同类规则不重复）。返回涉及的规则 id。
pub fn set(conn: &mut Connection, who: Actor<'_>, req: &SetReq, now: i64) -> R<Vec<i64>> {
    let reason = validate_rule(req.rule_type, &req.reason)?;
    if req.participant_ids.is_empty() || req.participant_ids.len() > 1000 {
        return Err(CoreError::with_msg(
            ErrorCode::InvalidParam,
            "请选择 1–1000 位人员后再保存。",
        ));
    }
    if req.rule_type == RULE_FIXED && req.activity_id.is_none() {
        return Err(CoreError::with_msg(
            ErrorCode::InvalidParam,
            "内定必须指定具体活动，不能设为全局规则。",
        ));
    }
    let tx = begin(conn)?;
    let prize_name: String = tx
        .query_row(
            "SELECT name FROM prize WHERE id=?1",
            params![req.prize_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(dberr)?
        .ok_or_else(|| CoreError::new(ErrorCode::NotFound))?;
    let mut total_qty: Option<i64> = None;
    if let Some(a) = req.activity_id {
        let st: i64 = tx
            .query_row("SELECT status FROM activity WHERE id=?1", params![a], |r| {
                r.get(0)
            })
            .optional()
            .map_err(dberr)?
            .ok_or_else(|| CoreError::new(ErrorCode::NotFound))?;
        if !is_editable(st) {
            return Err(conflict("活动已结束或归档，不能再修改策略。"));
        }
        total_qty = tx
            .query_row(
                "SELECT total_qty FROM activity_prize WHERE activity_id=?1 AND prize_id=?2",
                params![a, req.prize_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(dberr)?;
        if total_qty.is_none() {
            return Err(conflict("该奖项还没有绑定到此活动，请先在活动中绑定奖项。"));
        }
        ensure_no_live_round(&tx, a, req.prize_id)?;
    }
    let other = if req.rule_type == RULE_FIXED {
        RULE_BAN
    } else {
        RULE_FIXED
    };
    let mut ids = Vec::new();
    let mut staff = Vec::new();
    for pid in &req.participant_ids {
        let p: Option<(String, i64)> = tx
            .query_row(
                "SELECT staff_no, status FROM participant WHERE id=?1",
                params![pid],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(dberr)?;
        let (no, st) = p.ok_or_else(|| CoreError::new(ErrorCode::NotFound))?;
        if st == 2 {
            return Err(conflict(format!(
                "工号 {no} 的人员在回收站中，不能设置规则。"
            )));
        }
        if req.rule_type == RULE_FIXED && st == 1 {
            return Err(conflict(format!(
                "工号 {no} 的人员已被“禁抽”，不能设为内定。请先解除禁抽。"
            )));
        }
        // 内定对象必须在本活动名单池里，否则开奖时抽不到
        if let (true, Some(a)) = (req.rule_type == RULE_FIXED, req.activity_id) {
            let in_pool: i64 = tx
                .query_row(
                    "SELECT COUNT(*) FROM activity_member WHERE activity_id=?1 AND participant_id=?2",
                    params![a, pid],
                    |r| r.get(0),
                )
                .map_err(dberr)?;
            if in_pool == 0 {
                return Err(conflict(format!(
                    "工号 {no} 的人员不在本活动名单池中，开奖时抽不到。请先到“名单池”把他加入，再设置内定。"
                )));
            }
        }
        let clash: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM staff_prize_rule
                 WHERE activity_id IS ?1 AND prize_id=?2 AND participant_id=?3 AND rule_type=?4",
                params![req.activity_id, req.prize_id, pid, other],
                |r| r.get(0),
            )
            .map_err(dberr)?;
        if clash > 0 {
            return Err(conflict(format!(
                "工号 {no} 已有相反的规则（内定与禁止互斥），请先移除后再设置。"
            )));
        }
        let existing: Option<i64> = tx
            .query_row(
                "SELECT id FROM staff_prize_rule
                 WHERE activity_id IS ?1 AND prize_id=?2 AND participant_id=?3 AND rule_type=?4",
                params![req.activity_id, req.prize_id, pid, req.rule_type],
                |r| r.get(0),
            )
            .optional()
            .map_err(dberr)?;
        let id = match existing {
            Some(id) => {
                // 重复提交视为更新理由
                tx.execute(
                    "UPDATE staff_prize_rule SET reason=?1 WHERE id=?2",
                    params![reason, id],
                )
                .map_err(dberr)?;
                id
            }
            None => {
                tx.execute(
                    "INSERT INTO staff_prize_rule(activity_id, prize_id, participant_id, rule_type, reason, created_by, created_at)
                     VALUES (?1,?2,?3,?4,?5,?6,?7)",
                    params![req.activity_id, req.prize_id, pid, req.rule_type, reason, who.username, now],
                )
                .map_err(dberr)?;
                tx.last_insert_rowid()
            }
        };
        ids.push(id);
        staff.push(no);
    }
    if req.rule_type == RULE_FIXED {
        let (Some(a), Some(q)) = (req.activity_id, total_qty) else {
            return Err(CoreError::new(ErrorCode::InvalidParam));
        };
        let fixed: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM staff_prize_rule WHERE activity_id=?1 AND prize_id=?2 AND rule_type=1",
                params![a, req.prize_id],
                |r| r.get(0),
            )
            .map_err(dberr)?;
        if fixed > q {
            return Err(conflict(format!(
                "该奖项共 {q} 个名额，内定人数不能超过名额（当前将达 {fixed} 人）。"
            )));
        }
    }
    let action = if req.rule_type == RULE_FIXED {
        "STRATEGY_FIXED_SET"
    } else {
        "STRATEGY_UPDATE"
    };
    audit_tx(
        &tx,
        now,
        who,
        action,
        "staff_prize_rule",
        &req.prize_id.to_string(),
        json!({"activityId": req.activity_id, "prizeId": req.prize_id, "prize": prize_name,
               "ruleType": req.rule_type, "reason": reason, "staffNos": staff}),
    )?;
    tx.commit().map_err(dberr)?;
    Ok(ids)
}

/// 移除规则。调用方传入规则类型，所有 id 必须属于该类型（权限按类型判定，见 ipc）。
pub fn remove(
    conn: &mut Connection,
    who: Actor<'_>,
    rule_type: i64,
    ids: &[i64],
    reason: &str,
    now: i64,
) -> R<usize> {
    if ids.is_empty() || ids.len() > 1000 {
        return Err(CoreError::with_msg(
            ErrorCode::InvalidParam,
            "请选择 1–1000 条规则后再移除。",
        ));
    }
    if rule_type == RULE_FIXED && reason.trim().is_empty() {
        return Err(CoreError::with_msg(
            ErrorCode::InvalidParam,
            "移除内定需要填写理由，请补充后重试。",
        ));
    }
    let tx = begin(conn)?;
    let mut removed = Vec::new();
    for id in ids {
        let row: Option<(i64, i64, i64, i64)> = tx
            .query_row(
                "SELECT r.rule_type, r.prize_id, r.participant_id, COALESCE(r.activity_id, 0)
                 FROM staff_prize_rule r WHERE r.id=?1",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()
            .map_err(dberr)?;
        let (rt, prize, part, act) = row.ok_or_else(|| CoreError::new(ErrorCode::NotFound))?;
        if rt != rule_type {
            return Err(conflict("所选规则类型不一致，请刷新列表后重试。"));
        }
        if act != 0 {
            let st: i64 = tx
                .query_row(
                    "SELECT status FROM activity WHERE id=?1",
                    params![act],
                    |r| r.get(0),
                )
                .map_err(dberr)?;
            if !is_editable(st) {
                return Err(conflict("活动已结束或归档，不能再修改策略。"));
            }
            ensure_no_live_round(&tx, act, prize)?;
        }
        tx.execute("DELETE FROM staff_prize_rule WHERE id=?1", params![id])
            .map_err(dberr)?;
        removed.push(
            json!({"ruleId": id, "prizeId": prize, "participantId": part, "activityId": act}),
        );
    }
    let action = if rule_type == RULE_FIXED {
        "STRATEGY_FIXED_SET"
    } else {
        "STRATEGY_UPDATE"
    };
    audit_tx(
        &tx,
        now,
        who,
        action,
        "staff_prize_rule",
        "remove",
        json!({"removed": removed, "ruleType": rule_type, "reason": reason.trim()}),
    )?;
    tx.commit().map_err(dberr)?;
    Ok(removed.len())
}

/// 列表：`activity_id=Some(a)` 返回该活动规则 + 全局规则；`None` 返回全部。
pub fn list(
    conn: &Connection,
    activity_id: Option<i64>,
    rule_type: Option<i64>,
) -> R<Vec<RuleView>> {
    let mut st = conn
        .prepare(
            "SELECT r.id, r.activity_id, r.prize_id, pz.name, r.participant_id, p.staff_no, p.name,
                    r.rule_type, r.reason, r.created_by, r.created_at
             FROM staff_prize_rule r
             JOIN prize pz ON pz.id=r.prize_id
             JOIN participant p ON p.id=r.participant_id
             WHERE (?1 IS NULL OR r.activity_id=?1 OR r.activity_id IS NULL)
               AND (?2 IS NULL OR r.rule_type=?2)
             ORDER BY r.activity_id, r.prize_id, r.id",
        )
        .map_err(dberr)?;
    let v = st
        .query_map(params![activity_id, rule_type], |r| {
            Ok(RuleView {
                id: r.get(0)?,
                activity_id: r.get(1)?,
                prize_id: r.get(2)?,
                prize_name: r.get(3)?,
                participant_id: r.get(4)?,
                staff_no: r.get(5)?,
                name: r.get(6)?,
                rule_type: r.get(7)?,
                reason: r.get(8)?,
                created_by: r.get(9)?,
                created_at: r.get(10)?,
            })
        })
        .map_err(dberr)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(dberr)?;
    Ok(v)
}

#[cfg(test)]
mod tests;
