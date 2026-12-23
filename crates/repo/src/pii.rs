//! 个人信息保护（设计文档 §15.4 / PIPL）：隐私声明确认、单人/批量匿名化、归档活动到期清除。
//!
//! 匿名化清除姓名/手机号/头像/部门，保留中奖统计；同时把人员置为“禁抽”防止再次入池。
//! 名单快照 pool_member 与中奖记录同步匿名化；快照指纹 member_hash（v2）只含 id 与权重，匿名化后仍可复算（PV-48）。

use crate::common::{audit_tx, begin, dberr, Actor, R};
use lottery_core::activity::ACT_ARCHIVED;
use lottery_core::{CoreError, ErrorCode};
use rusqlite::{params, Connection};
use serde_json::json;

const KEY_PRIVACY: &str = "privacy_accepted_at";

/// 隐私声明确认时间（毫秒）；未确认返回 None。
pub fn privacy_status(conn: &Connection) -> R<Option<i64>> {
    let v: Option<String> = conn
        .query_row(
            "SELECT value FROM app_meta WHERE key=?1",
            params![KEY_PRIVACY],
            |r| r.get(0),
        )
        .map(Some)
        .or_else(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => Ok(None),
            e => Err(e),
        })
        .map_err(dberr)?;
    Ok(v.and_then(|s| s.parse().ok()))
}

/// 确认隐私声明（幂等：已确认则保持首次时间）。
pub fn privacy_accept(conn: &mut Connection, who: Actor<'_>, now: i64) -> R<i64> {
    if let Some(t) = privacy_status(conn)? {
        return Ok(t);
    }
    let tx = begin(conn)?;
    tx.execute(
        "INSERT INTO app_meta(key, value) VALUES (?1, ?2)",
        params![KEY_PRIVACY, now.to_string()],
    )
    .map_err(dberr)?;
    audit_tx(
        &tx,
        now,
        who,
        "PRIVACY_ACCEPT",
        "system",
        "privacy",
        json!({}),
    )?;
    tx.commit().map_err(dberr)?;
    Ok(now)
}

fn anonymize_ids(tx: &rusqlite::Transaction<'_>, ids: &[i64], now: i64) -> R<usize> {
    let mut n = 0;
    for id in ids {
        let c = tx
            .execute(
                "UPDATE participant SET name=?1, staff_no=?2, department='', phone_enc=NULL,
                 phone_mask=NULL, photo=NULL, tags='[]', status=1, updated_at=?3
                 WHERE id=?4 AND staff_no NOT LIKE 'ANON-%'",
                params![format!("已匿名{id}"), format!("ANON-{id}"), now, id],
            )
            .map_err(dberr)?;
        if c > 0 {
            tx.execute(
                "UPDATE win_record SET name=?1, staff_no=?2, department='' WHERE participant_id=?3",
                params![format!("已匿名{id}"), format!("ANON-{id}"), id],
            )
            .map_err(dberr)?;
            // PV-48：名单快照同步清除个人信息；member_hash（v2）只含 id 与权重，复算不受影响
            tx.execute(
                "UPDATE pool_member SET name=?1, staff_no=?2, department='' WHERE participant_id=?3",
                params![format!("已匿名{id}"), format!("ANON-{id}"), id],
            )
            .map_err(dberr)?;
            n += c;
        }
    }
    Ok(n)
}

/// 单人/批量匿名化（删除权）。审计只记数量与 id，不记姓名。
pub fn anonymize(conn: &mut Connection, who: Actor<'_>, ids: &[i64], now: i64) -> R<usize> {
    if ids.is_empty() {
        return Err(CoreError::with_msg(
            ErrorCode::InvalidParam,
            "请先选择要清除个人信息的人员，再重试。",
        ));
    }
    let tx = begin(conn)?;
    let n = anonymize_ids(&tx, ids, now)?;
    audit_tx(
        &tx,
        now,
        who,
        "PII_ANONYMIZE",
        "participant",
        "-",
        json!({ "count": n, "ids": ids }),
    )?;
    tx.commit().map_err(dberr)?;
    Ok(n)
}

/// 归档活动的名单池成员（且不在任何未归档活动的名单池中）。
fn retention_candidates(conn: &Connection, activity_id: i64) -> R<Vec<i64>> {
    let status: i64 = conn
        .query_row(
            "SELECT status FROM activity WHERE id=?1",
            params![activity_id],
            |r| r.get(0),
        )
        .map_err(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => {
                CoreError::with_msg(ErrorCode::NotFound, "活动不存在，请刷新列表后重试。")
            }
            e => dberr(e),
        })?;
    if status != ACT_ARCHIVED {
        return Err(CoreError::with_msg(
            ErrorCode::StateConflict,
            "只有已归档的活动才能按保留期清除个人信息，请先归档活动。",
        ));
    }
    let mut st = conn
        .prepare(
            "SELECT m.participant_id FROM activity_member m
             WHERE m.activity_id=?1 AND NOT EXISTS (
               SELECT 1 FROM activity_member m2 JOIN activity a ON a.id=m2.activity_id
               WHERE m2.participant_id=m.participant_id AND a.status<>?2)",
        )
        .map_err(dberr)?;
    let rows = st
        .query_map(params![activity_id, ACT_ARCHIVED], |r| r.get::<_, i64>(0))
        .map_err(dberr)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(dberr)?;
    Ok(rows)
}

/// 预览：返回将被清除的人数（不改库）。
pub fn retention_preview(conn: &Connection, activity_id: i64) -> R<usize> {
    Ok(retention_candidates(conn, activity_id)?.len())
}

/// 保留期清除：活动归档满 `days` 天（以活动 updated_at 计）后一键匿名化其名单池成员。
pub fn retention_purge(
    conn: &mut Connection,
    who: Actor<'_>,
    activity_id: i64,
    days: i64,
    now: i64,
) -> R<usize> {
    if !(0..=3650).contains(&days) {
        return Err(CoreError::with_msg(
            ErrorCode::InvalidParam,
            "保留天数须在 0–3650 之间，请修改后重试。",
        ));
    }
    let ids = retention_candidates(conn, activity_id)?;
    let archived_at: i64 = conn
        .query_row(
            "SELECT COALESCE(archived_at, updated_at) FROM activity WHERE id=?1",
            params![activity_id],
            |r| r.get(0),
        )
        .map_err(dberr)?;
    if now < archived_at + days * 86_400_000 {
        return Err(CoreError::with_msg(
            ErrorCode::StateConflict,
            format!("该活动归档未满 {days} 天，暂不能清除，请到期后再操作。"),
        ));
    }
    let tx = begin(conn)?;
    let n = anonymize_ids(&tx, &ids, now)?;
    audit_tx(
        &tx,
        now,
        who,
        "PII_RETENTION_PURGE",
        "activity",
        &activity_id.to_string(),
        json!({ "count": n, "days": days }),
    )?;
    tx.commit().map_err(dberr)?;
    Ok(n)
}

#[cfg(test)]
mod tests;
