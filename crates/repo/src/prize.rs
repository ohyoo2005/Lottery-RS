//! 奖项库仓储（§10.2-C）：全局奖项的增改、软删除（停用）与分页。
//! 奖项被活动引用后不物理删除，只“停用”（is_enabled=0），保证历史中奖记录语义稳定。

use crate::common::{audit_tx, begin, dberr, Actor, Page, PageReq, R};
use lottery_core::activity::validate_prize;
use lottery_core::roster::like_escape;
use lottery_core::{CoreError, ErrorCode};
use rusqlite::types::Value as Sql;
use rusqlite::{params, params_from_iter, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrizeView {
    pub id: i64,
    pub name: String,
    pub level: i64,
    pub has_icon: bool,
    pub remark: String,
    pub is_enabled: bool,
    /// 被多少个活动绑定。
    pub bound_activities: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrizeReq {
    pub id: Option<i64>,
    pub name: String,
    #[serde(default)]
    pub level: i64,
    #[serde(default)]
    pub remark: String,
    #[serde(default = "yes")]
    pub is_enabled: bool,
}

fn yes() -> bool {
    true
}

pub fn page(
    conn: &Connection,
    keyword: Option<&str>,
    enabled: Option<bool>,
    pg: PageReq,
) -> R<Page<PrizeView>> {
    let mut w = vec!["1=1".to_string()];
    let mut p: Vec<Sql> = vec![];
    if let Some(k) = keyword.map(str::trim).filter(|k| !k.is_empty()) {
        w.push("name LIKE ? ESCAPE '\\'".into());
        p.push(Sql::Text(format!("%{}%", like_escape(k))));
    }
    if let Some(e) = enabled {
        w.push("is_enabled = ?".into());
        p.push(Sql::Integer(e as i64));
    }
    let w = w.join(" AND ");
    let total: i64 = conn
        .query_row(
            &format!("SELECT COUNT(*) FROM prize WHERE {w}"),
            params_from_iter(p.iter()),
            |r| r.get(0),
        )
        .map_err(dberr)?;
    let (off, size) = pg.offset();
    p.push(Sql::Integer(size));
    p.push(Sql::Integer(off));
    let mut st = conn
        .prepare(&format!(
            "SELECT id, name, level, icon IS NOT NULL, remark, is_enabled, updated_at,
                    (SELECT COUNT(*) FROM activity_prize ap WHERE ap.prize_id = prize.id)
             FROM prize WHERE {w} ORDER BY level, id LIMIT ? OFFSET ?"
        ))
        .map_err(dberr)?;
    let items = st
        .query_map(params_from_iter(p.iter()), |r| {
            Ok(PrizeView {
                id: r.get(0)?,
                name: r.get(1)?,
                level: r.get(2)?,
                has_icon: r.get(3)?,
                remark: r.get(4)?,
                is_enabled: r.get::<_, i64>(5)? != 0,
                updated_at: r.get(6)?,
                bound_activities: r.get(7)?,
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

pub fn upsert(conn: &mut Connection, who: Actor<'_>, req: &PrizeReq, now: i64) -> R<i64> {
    let (name, remark) = validate_prize(&req.name, req.level, &req.remark)?;
    let tx = begin(conn)?;
    let (id, action) = match req.id {
        Some(id) => {
            let n = tx
                .execute(
                    "UPDATE prize SET name=?1, level=?2, remark=?3, is_enabled=?4, updated_at=?5 WHERE id=?6",
                    params![name, req.level, remark, req.is_enabled, now, id],
                )
                .map_err(dberr)?;
            if n == 0 {
                return Err(CoreError::new(ErrorCode::NotFound));
            }
            (id, "PRIZE_UPDATE")
        }
        None => {
            tx.execute(
                "INSERT INTO prize(name, level, remark, is_enabled, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?5)",
                params![name, req.level, remark, req.is_enabled, now],
            )
            .map_err(dberr)?;
            (tx.last_insert_rowid(), "PRIZE_CREATE")
        }
    };
    audit_tx(
        &tx,
        now,
        who,
        action,
        "prize",
        &id.to_string(),
        json!({"name": name, "level": req.level, "enabled": req.is_enabled}),
    )?;
    tx.commit().map_err(dberr)?;
    Ok(id)
}

/// 删除奖项：未被任何活动引用 → 物理删除；已被引用 → E1005 并提示改为停用
/// （设计文档 §10.2-C“被活动引用时提示”）。
pub fn delete(conn: &mut Connection, who: Actor<'_>, id: i64, now: i64) -> R<()> {
    let tx = begin(conn)?;
    let name: Option<String> = tx
        .query_row("SELECT name FROM prize WHERE id=?1", params![id], |r| {
            r.get(0)
        })
        .optional()
        .map_err(dberr)?;
    let name = name.ok_or_else(|| CoreError::new(ErrorCode::NotFound))?;
    let refs: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM activity_prize WHERE prize_id=?1",
            params![id],
            |r| r.get(0),
        )
        .map_err(dberr)?;
    if refs > 0 {
        return Err(CoreError::with_msg(
            ErrorCode::StateConflict,
            format!(
                "该奖项已被 {refs} 个活动使用，不能删除。请先在活动中解绑，或将奖项改为“停用”。"
            ),
        ));
    }
    let strat: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM staff_prize_rule WHERE prize_id=?1",
            params![id],
            |r| r.get(0),
        )
        .map_err(dberr)?;
    if strat > 0 {
        return Err(CoreError::with_msg(
            ErrorCode::StateConflict,
            "该奖项存在策略规则（内定/禁奖），不能删除。请先移除相关规则，或将奖项改为“停用”。",
        ));
    }
    tx.execute("DELETE FROM prize WHERE id=?1", params![id])
        .map_err(dberr)?;
    audit_tx(
        &tx,
        now,
        who,
        "PRIZE_DELETE",
        "prize",
        &id.to_string(),
        json!({"name": name}),
    )?;
    tx.commit().map_err(dberr)
}

/// 奖项图标：沿用头像的格式与 64KB 限制。
pub fn icon_set(conn: &mut Connection, who: Actor<'_>, id: i64, bytes: &[u8], now: i64) -> R<()> {
    lottery_core::roster::validate_photo(bytes)?;
    let tx = begin(conn)?;
    let n = tx
        .execute(
            "UPDATE prize SET icon=?1, updated_at=?2 WHERE id=?3",
            params![bytes, now, id],
        )
        .map_err(dberr)?;
    if n == 0 {
        return Err(CoreError::new(ErrorCode::NotFound));
    }
    audit_tx(
        &tx,
        now,
        who,
        "PRIZE_UPDATE",
        "prize",
        &id.to_string(),
        json!({"icon": true}),
    )?;
    tx.commit().map_err(dberr)
}

pub fn icon_get(conn: &Connection, id: i64) -> R<Option<(&'static str, Vec<u8>)>> {
    let blob: Option<Option<Vec<u8>>> = conn
        .query_row("SELECT icon FROM prize WHERE id=?1", params![id], |r| {
            r.get(0)
        })
        .optional()
        .map_err(dberr)?;
    match blob {
        None => Err(CoreError::new(ErrorCode::NotFound)),
        Some(None) => Ok(None),
        Some(Some(b)) => Ok(Some((
            lottery_core::roster::validate_photo(&b).unwrap_or("image/jpeg"),
            b,
        ))),
    }
}

#[cfg(test)]
mod tests;
