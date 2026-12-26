//! 数据浏览（设计文档 §10.2-L `ops_db_stats` / `ops_data_browse`）：只读、白名单表、敏感列剔除。

use crate::common::{dberr, Page, PageReq, R};
use lottery_core::{CoreError, ErrorCode};
use rusqlite::types::ValueRef;
use rusqlite::Connection;
use serde::Serialize;
use serde_json::{json, Value};

/// 可浏览的表。会话、用户口令、密钥相关表不在其中；内定名单需专用权限，也不在此浏览。
const TABLES: &[&str] = &[
    "participant",
    "activity",
    "activity_member",
    "prize",
    "activity_prize",
    "draw_round",
    "win_record",
    "draw_event",
    "setting",
    "dict_item",
    "sensitive_word",
    "help_article",
    "backup_record",
    "audit_log",
];

/// 永不输出的列（密文、二进制、种子、内定标记）。
const HIDDEN: &[&str] = &["phone_enc", "photo", "icon", "seed", "payload", "is_fixed"];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TableStat {
    pub name: String,
    pub rows: i64,
}

pub fn stats(conn: &Connection) -> R<Vec<TableStat>> {
    TABLES
        .iter()
        .map(|t| {
            let rows = conn
                .query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get(0))
                .map_err(dberr)?;
            Ok(TableStat {
                name: (*t).to_string(),
                rows,
            })
        })
        .collect()
}

pub fn browse(conn: &Connection, table: &str, pg: PageReq) -> R<Page<Vec<Value>>> {
    // 白名单校验后才拼接表名（表名无法参数绑定）
    let Some(t) = TABLES.iter().find(|x| **x == table) else {
        return Err(CoreError::with_msg(
            ErrorCode::InvalidParam,
            "该表不允许浏览，请从列表中选择数据表。",
        ));
    };
    let cols: Vec<String> = conn
        .prepare(&format!("PRAGMA table_info({t})"))
        .map_err(dberr)?
        .query_map([], |r| r.get::<_, String>(1))
        .map_err(dberr)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(dberr)?
        .into_iter()
        .filter(|c| !HIDDEN.contains(&c.as_str()))
        .collect();
    let total: i64 = conn
        .query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get(0))
        .map_err(dberr)?;
    let (page, size) = pg.norm();
    let sql = format!(
        "SELECT {} FROM {t} ORDER BY rowid DESC LIMIT ?1 OFFSET ?2",
        cols.join(",")
    );
    let mut st = conn.prepare(&sql).map_err(dberr)?;
    let n = cols.len();
    let rows = st
        .query_map(rusqlite::params![size, (page - 1) * size], |r| {
            (0..n)
                .map(|i| {
                    Ok(match r.get_ref(i)? {
                        ValueRef::Null => Value::Null,
                        ValueRef::Integer(v) => json!(v),
                        ValueRef::Real(v) => json!(v),
                        ValueRef::Text(b) => json!(String::from_utf8_lossy(b)),
                        ValueRef::Blob(_) => json!("[二进制]"),
                    })
                })
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(dberr)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(dberr)?;
    // 列名随首行返回：第一行放表头，便于前端通用渲染
    let mut items = vec![cols.iter().map(|c| json!(c)).collect::<Vec<_>>()];
    items.extend(rows);
    Ok(Page {
        items,
        total,
        page,
        size,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::*;

    #[test]
    fn whitelist_and_hidden_columns() {
        let mut c = db();
        person(&mut c, "A1", "张三");
        assert!(stats(&c)
            .unwrap()
            .iter()
            .any(|s| s.name == "participant" && s.rows == 1));
        assert!(browse(&c, "sys_user", PG).is_err());
        assert!(browse(&c, "participant; DROP TABLE x", PG).is_err());
        let p = browse(&c, "participant", PG).unwrap();
        let head: Vec<String> = p.items[0]
            .iter()
            .map(|v| v.as_str().unwrap().into())
            .collect();
        assert!(head.contains(&"name".to_string()));
        assert!(!head.contains(&"phone_enc".to_string()) && !head.contains(&"photo".to_string()));
        assert_eq!(p.items.len(), 2);
    }

    #[test]
    fn fixed_rules_are_not_browsable() {
        // 数据浏览只要求运维权限，不能绕过 strategy:fixed 看到内定名单
        let c = db();
        assert!(browse(&c, "staff_prize_rule", PG).is_err());
        let head = &browse(&c, "win_record", PG).unwrap().items[0];
        assert!(!head.contains(&json!("is_fixed")));
    }
}
