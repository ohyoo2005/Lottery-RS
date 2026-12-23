//! 审计链仓储（§13.4）。链的哈希算法在 `lottery_core::audit`，此处只做持久化。
//!
//! **事务约定**：业务写与审计写必须在同一事务内完成（业务回滚则审计不入链）。
//! 因此 `append` 接收 `&Connection`，调用方传入已开启事务的 `Transaction`（可 deref）。
//! 红线 A1：本模块没有任何对 `audit_log` 的 UPDATE/DELETE，库层另有触发器兜底。

use crate::error::{Error, Result};
use lottery_core::audit::{canonical_json, compute_hash, verify_chain, AuditRow, ChainReport};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;

const GENESIS_KEY: &str = "audit_genesis_hash";

/// 一条待写入的审计事件。`detail` 禁止含明文手机号（§13.5），由调用方保证。
#[derive(Debug, Clone)]
pub struct NewAudit<'a> {
    pub ts: i64,
    pub user_id: Option<i64>,
    pub username: &'a str,
    pub action: &'a str,
    pub target_kind: &'a str,
    pub target_id: &'a str,
    pub detail: Value,
}

/// 读取创世哈希；首次调用时用 OS 熵生成并写入 `app_meta`（幂等）。
pub fn ensure_genesis(conn: &Connection) -> Result<String> {
    if let Some(h) = genesis(conn)? {
        return Ok(h);
    }
    let mut buf = [0u8; 32];
    getrandom::fill(&mut buf).map_err(|_| Error::Entropy)?;
    let h = hex::encode(buf);
    conn.execute(
        "INSERT OR IGNORE INTO app_meta(key, value) VALUES (?1, ?2)",
        params![GENESIS_KEY, h],
    )?;
    // 并发下以库内值为准
    Ok(genesis(conn)?.unwrap_or(h))
}

fn genesis(conn: &Connection) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT value FROM app_meta WHERE key = ?1",
            params![GENESIS_KEY],
            |r| r.get(0),
        )
        .optional()?)
}

/// 追加一条审计，返回其 `seq`。
pub fn append(conn: &Connection, ev: &NewAudit<'_>) -> Result<i64> {
    let genesis = ensure_genesis(conn)?;
    let last: Option<(i64, String)> = conn
        .query_row(
            "SELECT seq, hash FROM audit_log ORDER BY seq DESC LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let (seq, prev_hash) = match last {
        Some((s, h)) => (s + 1, h),
        None => (1, genesis),
    };
    let detail = canonical_json(&ev.detail);
    let hash = compute_hash(
        &prev_hash,
        ev.ts,
        ev.username,
        ev.action,
        ev.target_kind,
        ev.target_id,
        &detail,
    );
    conn.execute(
        "INSERT INTO audit_log(seq, ts, user_id, username, action, target_kind, target_id, detail, prev_hash, hash)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            seq, ev.ts, ev.user_id, ev.username, ev.action, ev.target_kind, ev.target_id, detail,
            prev_hash, hash
        ],
    )?;
    Ok(seq)
}

/// 审计记录摘要（运行日志镜像用，**不含 detail**）。
pub struct AuditBrief {
    pub seq: i64,
    pub username: String,
    pub action: String,
    pub target_type: String,
    pub target_id: String,
}

/// 末尾序号；空表为 0。
pub fn last_seq(conn: &Connection) -> Result<i64> {
    Ok(
        conn.query_row("SELECT COALESCE(MAX(seq),0) FROM audit_log", [], |r| {
            r.get(0)
        })?,
    )
}

/// 序号大于 `after` 的记录摘要，按序号升序，最多 `limit` 条。
pub fn brief_after(conn: &Connection, after: i64, limit: i64) -> Result<Vec<AuditBrief>> {
    let mut st = conn.prepare(
        "SELECT seq, username, action, target_kind, target_id FROM audit_log
         WHERE seq > ?1 ORDER BY seq LIMIT ?2",
    )?;
    let rows = st.query_map(params![after, limit], |r| {
        Ok(AuditBrief {
            seq: r.get(0)?,
            username: r.get(1)?,
            action: r.get(2)?,
            target_type: r.get(3)?,
            target_id: r.get(4)?,
        })
    })?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

/// 全量校验审计链（`audit_verify_chain` 命令的数据层实现）。
pub fn verify_all(conn: &Connection) -> Result<ChainReport> {
    let genesis = ensure_genesis(conn)?;
    let mut stmt = conn.prepare(
        "SELECT seq, ts, username, action, target_kind, target_id, detail, prev_hash, hash
         FROM audit_log ORDER BY seq ASC",
    )?;
    let rows = stmt
        .query_map([], |r| {
            Ok(AuditRow {
                seq: r.get(0)?,
                ts: r.get(1)?,
                username: r.get(2)?,
                action: r.get(3)?,
                target_kind: r.get(4)?,
                target_id: r.get(5)?,
                detail: r.get(6)?,
                prev_hash: r.get(7)?,
                hash: r.get(8)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(verify_chain(&genesis, &rows))
}
