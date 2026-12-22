//! 审计查询与导出（§10.2-I）。只读审计链；校验动作本身也留痕（AUDIT_VERIFY）。

use crate::common::{audit_tx, begin, dberr, Actor, Page, PageReq, R};
use rusqlite::{params_from_iter, types::Value as V, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditFilter {
    pub action: Option<String>,
    pub username: Option<String>,
    /// 起止时间（毫秒，闭区间）。
    pub from: Option<i64>,
    pub to: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditItem {
    pub seq: i64,
    pub ts: i64,
    pub username: String,
    pub action: String,
    pub target_kind: String,
    pub target_id: String,
    pub detail: Value,
    pub hash: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChainResult {
    pub checked: u64,
    pub broken_at: Option<i64>,
    pub ok: bool,
}

fn clause(f: &AuditFilter) -> (String, Vec<V>) {
    let mut w = vec!["1=1".to_string()];
    let mut p = vec![];
    if let Some(a) = f.action.as_deref().filter(|s| !s.trim().is_empty()) {
        w.push("action=?".into());
        p.push(V::Text(a.trim().to_string()));
    }
    if let Some(u) = f.username.as_deref().filter(|s| !s.trim().is_empty()) {
        w.push("username=?".into());
        p.push(V::Text(u.trim().to_string()));
    }
    if let Some(t) = f.from {
        w.push("ts>=?".into());
        p.push(V::Integer(t));
    }
    if let Some(t) = f.to {
        w.push("ts<=?".into());
        p.push(V::Integer(t));
    }
    (format!("WHERE {}", w.join(" AND ")), p)
}

fn map(r: &rusqlite::Row<'_>) -> rusqlite::Result<AuditItem> {
    let d: String = r.get(6)?;
    Ok(AuditItem {
        seq: r.get(0)?,
        ts: r.get(1)?,
        username: r.get(2)?,
        action: r.get(3)?,
        target_kind: r.get(4)?,
        target_id: r.get(5)?,
        detail: serde_json::from_str(&d).unwrap_or(Value::Null),
        hash: r.get(7)?,
    })
}

const SEL: &str =
    "SELECT seq, ts, username, action, target_kind, target_id, detail, hash FROM audit_log";

pub fn page(conn: &Connection, f: &AuditFilter, pg: PageReq) -> R<Page<AuditItem>> {
    let (w, p) = clause(f);
    let total: i64 = conn
        .query_row(
            &format!("SELECT COUNT(*) FROM audit_log {w}"),
            params_from_iter(p.iter()),
            |r| r.get(0),
        )
        .map_err(dberr)?;
    let (off, size) = pg.offset();
    let mut st = conn
        .prepare(&format!(
            "{SEL} {w} ORDER BY seq DESC LIMIT {size} OFFSET {off}"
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

/// 可筛选的动作清单（审计页下拉）。
pub fn actions(conn: &Connection) -> R<Vec<String>> {
    let mut st = conn
        .prepare("SELECT DISTINCT action FROM audit_log ORDER BY action")
        .map_err(dberr)?;
    let v = st
        .query_map([], |r| r.get(0))
        .map_err(dberr)?
        .collect::<Result<Vec<String>, _>>()
        .map_err(dberr)?;
    Ok(v)
}

/// 导出（最多 5 万条，按 seq 升序）。detail 以 JSON 文本写入。
pub fn export(conn: &mut Connection, who: Actor<'_>, f: &AuditFilter, now: i64) -> R<Vec<u8>> {
    let (w, p) = clause(f);
    let mut st = conn
        .prepare(&format!("{SEL} {w} ORDER BY seq LIMIT 50000"))
        .map_err(dberr)?;
    let items = st
        .query_map(params_from_iter(p.iter()), map)
        .map_err(dberr)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(dberr)?;
    drop(st);
    let rows: Vec<Vec<String>> = items
        .iter()
        .map(|i| {
            vec![
                i.seq.to_string(),
                i.ts.to_string(),
                i.username.clone(),
                i.action.clone(),
                i.target_kind.clone(),
                i.target_id.clone(),
                i.detail.to_string(),
                i.hash.clone(),
            ]
        })
        .collect();
    let bytes = lottery_core::xlsx::write_table(
        "审计日志",
        &[
            "序号",
            "时间(毫秒时间戳)",
            "操作人",
            "动作",
            "对象类型",
            "对象",
            "详情",
            "哈希",
        ],
        &rows,
        None,
    )?;
    let tx = begin(conn)?;
    audit_tx(
        &tx,
        now,
        who,
        "AUDIT_EXPORT",
        "audit",
        "",
        json!({"rows": rows.len()}),
    )?;
    tx.commit().map_err(dberr)?;
    Ok(bytes)
}

/// 链校验（审计动作本身会追加一条，但校验结果基于追加前的链）。
pub fn verify_chain(conn: &mut Connection, who: Actor<'_>, now: i64) -> R<ChainResult> {
    let rep = crate::audit::verify_all(conn).map_err(lottery_core::CoreError::from)?;
    let tx = begin(conn)?;
    audit_tx(
        &tx,
        now,
        who,
        "AUDIT_VERIFY",
        "audit",
        "",
        json!({"checked": rep.checked, "ok": rep.ok(), "brokenAt": rep.broken_at}),
    )?;
    tx.commit().map_err(dberr)?;
    Ok(ChainResult {
        checked: rep.checked,
        broken_at: rep.broken_at,
        ok: rep.ok(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::*;

    fn seed(c: &mut Connection) {
        person(c, "E1", "甲");
        person(c, "E2", "乙");
    }

    #[test]
    fn page_filters_and_orders_desc() {
        let mut c = db();
        seed(&mut c);
        let all = page(&c, &AuditFilter::default(), PG).unwrap();
        assert!(all.total >= 2);
        assert!(all.items.windows(2).all(|w| w[0].seq > w[1].seq));
        let f = AuditFilter {
            action: Some("PARTICIPANT_CREATE".into()),
            ..Default::default()
        };
        let r = page(&c, &f, PG).unwrap();
        assert!(r.items.iter().all(|i| i.action == "PARTICIPANT_CREATE"));
        assert_eq!(r.total, 2);
        let f = AuditFilter {
            from: Some(10_000),
            ..Default::default()
        };
        assert_eq!(page(&c, &f, PG).unwrap().total, 0);
        assert!(actions(&c)
            .unwrap()
            .contains(&"PARTICIPANT_CREATE".to_string()));
    }

    #[test]
    fn verify_ok_then_detects_tamper() {
        let mut c = db();
        seed(&mut c);
        let r = verify_chain(&mut c, WHO, 500).unwrap();
        assert!(r.ok && r.checked >= 2);
        assert_eq!(audit_count(&c, "AUDIT_VERIFY"), 1);
        // 绕过触发器篡改一条 detail（测试直连库）
        c.execute_batch("DROP TRIGGER audit_log_no_update").unwrap();
        c.execute("UPDATE audit_log SET detail='{\"x\":1}' WHERE seq=2", []) // redline-ok: 篡改检测测试
            .unwrap();
        let r = verify_chain(&mut c, WHO, 501).unwrap();
        assert!(!r.ok);
        assert_eq!(r.broken_at, Some(2));
    }

    #[test]
    fn export_returns_xlsx() {
        let mut c = db();
        seed(&mut c);
        let b = export(&mut c, WHO, &AuditFilter::default(), 600).unwrap();
        assert!(b.starts_with(b"PK"));
        assert_eq!(audit_count(&c, "AUDIT_EXPORT"), 1);
    }
}
