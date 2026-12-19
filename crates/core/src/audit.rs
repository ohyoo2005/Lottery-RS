//! 审计哈希链（设计文档 §13.4，红线 A1 / NFR-09）。
//!
//! `hash = SHA256(prev_hash || '\n' || ts || '|' || username || '|' || action
//!                || '|' || target_kind || '|' || target_id || '|' || canonical(detail))`
//! canonical = JSON 键排序的紧凑串。本模块是**纯函数**，不碰数据库；
//! 写入与读取由 `repo` 负责，且业务写与审计写必须同一事务。

use serde_json::Value;
use sha2::{Digest, Sha256};

/// 审计链上的一行（仅哈希相关字段）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditRow {
    pub seq: i64,
    pub ts: i64,
    pub username: String,
    pub action: String,
    pub target_kind: String,
    pub target_id: String,
    /// 已规范化（canonical）的 detail JSON 串。
    pub detail: String,
    pub prev_hash: String,
    pub hash: String,
}

/// 链校验结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainReport {
    pub checked: u64,
    /// 首个断裂位置的 seq；`None` 表示链完整。
    pub broken_at: Option<i64>,
}

impl ChainReport {
    pub fn ok(&self) -> bool {
        self.broken_at.is_none()
    }
}

/// 把 JSON 规范化：对象键按字典序、无空白。同一语义的 detail 必得同一字符串。
pub fn canonical_json(v: &Value) -> String {
    let mut out = String::new();
    write_canonical(v, &mut out);
    out
}

fn write_canonical(v: &Value, out: &mut String) {
    match v {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            out.push('{');
            for (i, k) in keys.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                // 字符串序列化不会失败；失败时退化为空串，哈希比对仍会暴露差异
                out.push_str(&serde_json::to_string(k).unwrap_or_default());
                out.push(':');
                if let Some(child) = map.get(*k) {
                    write_canonical(child, out);
                }
            }
            out.push('}');
        }
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_canonical(item, out);
            }
            out.push(']');
        }
        other => out.push_str(&serde_json::to_string(other).unwrap_or_default()),
    }
}

/// 计算一行的哈希（小写十六进制）。
pub fn compute_hash(
    prev_hash: &str,
    ts: i64,
    username: &str,
    action: &str,
    target_kind: &str,
    target_id: &str,
    canonical_detail: &str,
) -> String {
    let mut h = Sha256::new();
    h.update(prev_hash.as_bytes());
    h.update(b"\n");
    h.update(ts.to_string().as_bytes());
    for part in [username, action, target_kind, target_id, canonical_detail] {
        h.update(b"|");
        h.update(part.as_bytes());
    }
    hex::encode(h.finalize())
}

/// 全量重算并比对。`rows` 必须按 seq 升序；`genesis_prev` 为首条的 prev_hash。
/// 同时检查：seq 连续（从首条起 +1）、prev_hash 衔接、hash 重算一致。
pub fn verify_chain(genesis_prev: &str, rows: &[AuditRow]) -> ChainReport {
    let mut prev = genesis_prev.to_string();
    let mut expected_seq: Option<i64> = None;
    let mut checked = 0u64;
    for r in rows {
        let seq_ok = match expected_seq {
            Some(s) => s == r.seq,
            None => true,
        };
        let link_ok = r.prev_hash == prev;
        let recomputed = compute_hash(
            &r.prev_hash,
            r.ts,
            &r.username,
            &r.action,
            &r.target_kind,
            &r.target_id,
            &r.detail,
        );
        if !(seq_ok && link_ok && recomputed == r.hash) {
            return ChainReport {
                checked,
                broken_at: Some(r.seq),
            };
        }
        checked += 1;
        prev = r.hash.clone();
        expected_seq = Some(r.seq + 1);
    }
    ChainReport {
        checked,
        broken_at: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn build_chain(n: i64) -> Vec<AuditRow> {
        let mut prev = "genesis".to_string();
        (1..=n)
            .map(|seq| {
                let detail = canonical_json(&json!({"b": seq, "a": "x"}));
                let hash = compute_hash(&prev, 1000 + seq, "op01", "LOGIN", "user", "1", &detail);
                let row = AuditRow {
                    seq,
                    ts: 1000 + seq,
                    username: "op01".into(),
                    action: "LOGIN".into(),
                    target_kind: "user".into(),
                    target_id: "1".into(),
                    detail,
                    prev_hash: prev.clone(),
                    hash: hash.clone(),
                };
                prev = hash;
                row
            })
            .collect()
    }

    #[test]
    fn canonical_sorts_keys_recursively() {
        let a = canonical_json(&json!({"z": 1, "a": {"y": [2, {"d": 1, "c": 2}], "x": null}}));
        assert_eq!(a, r#"{"a":{"x":null,"y":[2,{"c":2,"d":1}]},"z":1}"#);
    }

    #[test]
    fn intact_chain_verifies() {
        let rows = build_chain(50);
        let rep = verify_chain("genesis", &rows);
        assert!(rep.ok());
        assert_eq!(rep.checked, 50);
    }

    #[test]
    fn tampered_detail_is_located() {
        let mut rows = build_chain(10);
        rows[6].detail = canonical_json(&json!({"a": "evil", "b": 7}));
        assert_eq!(verify_chain("genesis", &rows).broken_at, Some(7));
    }

    #[test]
    fn deleted_row_breaks_chain() {
        let mut rows = build_chain(10);
        rows.remove(4); // 删掉 seq=5
        assert_eq!(verify_chain("genesis", &rows).broken_at, Some(6));
    }

    #[test]
    fn wrong_genesis_breaks_at_first_row() {
        let rows = build_chain(3);
        assert_eq!(verify_chain("other", &rows).broken_at, Some(1));
    }

    #[test]
    fn rewritten_hash_without_relink_is_detected() {
        let mut rows = build_chain(5);
        // 攻击者改了 detail 并重算该行 hash，但没有重算后续行
        rows[1].detail = canonical_json(&json!({"a": "evil", "b": 2}));
        rows[1].hash = compute_hash(
            &rows[1].prev_hash,
            rows[1].ts,
            &rows[1].username,
            &rows[1].action,
            &rows[1].target_kind,
            &rows[1].target_id,
            &rows[1].detail,
        );
        assert_eq!(verify_chain("genesis", &rows).broken_at, Some(3));
    }
}
