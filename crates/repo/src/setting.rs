//! 系统设置仓储（FR-20，§10.2-K）。取值校验在 `core::settings`；库里存 JSON 文本。

use crate::common::{audit_tx, begin, dberr, Actor, R};
use lottery_core::settings::{check_spin_range, defaults, is_valid_scope, scope_of, validate};
use lottery_core::{CoreError, ErrorCode};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Map, Value};

fn stored(conn: &Connection, key: &str) -> R<Option<Value>> {
    let raw: Option<String> = conn
        .query_row(
            "SELECT value FROM setting WHERE key=?1",
            params![key],
            |r| r.get(0),
        )
        .optional()
        .map_err(dberr)?;
    // 库内值损坏/被改成非法值时按“未设置”处理，回落到默认（fail-safe）
    Ok(raw
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| validate(key, &v).ok()))
}

/// 取某作用域（appearance/display/style/draw/security/data）的全部设置，缺省项补默认值；
/// `scope=None` 返回全部。
pub fn get(conn: &Connection, scope: Option<&str>) -> R<Map<String, Value>> {
    if let Some(s) = scope {
        if !is_valid_scope(s) {
            return Err(CoreError::with_msg(
                ErrorCode::InvalidParam,
                format!("设置分组「{s}」不存在，请刷新页面后重试。"),
            ));
        }
    }
    let mut out = Map::new();
    for (k, def) in defaults() {
        if scope.is_some() && scope_of(k) != scope {
            continue;
        }
        out.insert(k.to_string(), stored(conn, k)?.unwrap_or(def));
    }
    Ok(out)
}

/// 读单个设置（含默认）。
pub fn get_one(conn: &Connection, key: &str) -> R<Value> {
    let v = validate(
        key,
        &defaults()
            .into_iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| v)
            .unwrap_or(Value::Null),
    )?;
    Ok(stored(conn, key)?.unwrap_or(v))
}

pub fn set(conn: &mut Connection, who: Actor<'_>, key: &str, value: &Value, now: i64) -> R<Value> {
    let v = validate(key, value)?;
    if key == "draw.spin_min_secs" || key == "draw.spin_max_secs" {
        let other_key = if key == "draw.spin_min_secs" {
            "draw.spin_max_secs"
        } else {
            "draw.spin_min_secs"
        };
        let other = get_one(conn, other_key)?.as_i64().unwrap_or(0);
        let me = v.as_i64().unwrap_or(0);
        if key == "draw.spin_min_secs" {
            check_spin_range(me, other)?
        } else {
            check_spin_range(other, me)?
        }
    }
    let old = get_one(conn, key)?;
    let tx = begin(conn)?;
    tx.execute(
        "INSERT INTO setting(key, value, updated_by, updated_at) VALUES (?1,?2,?3,?4)
         ON CONFLICT(key) DO UPDATE SET value=excluded.value, updated_by=excluded.updated_by,
                                        updated_at=excluded.updated_at",
        params![key, v.to_string(), who.username, now],
    )
    .map_err(dberr)?;
    audit_tx(
        &tx,
        now,
        who,
        "SETTING_UPDATE",
        "setting",
        key,
        json!({"old": old, "new": v}),
    )?;
    tx.commit().map_err(dberr)?;
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::open_in_memory_migrated;

    const WHO: Actor<'static> = Actor {
        id: 1,
        username: "admin",
    };

    #[test]
    fn defaults_fill_in_and_scope_filters() {
        let c = open_in_memory_migrated().unwrap();
        let all = get(&c, None).unwrap();
        assert_eq!(all["security.idle_lock_minutes"], json!(30));
        let d = get(&c, Some("display")).unwrap();
        assert!(d.keys().all(|k| k.starts_with("display.")) && !d.is_empty());
        assert!(get(&c, Some("zzz")).is_err());
    }

    #[test]
    fn set_validates_persists_and_audits_old_new() {
        let mut c = open_in_memory_migrated().unwrap();
        assert_eq!(
            set(&mut c, WHO, "appearance.theme", &json!("dark"), 10).unwrap(),
            json!("dark")
        );
        assert_eq!(get_one(&c, "appearance.theme").unwrap(), json!("dark"));
        assert!(set(&mut c, WHO, "appearance.theme", &json!("neon"), 11).is_err());
        assert!(set(&mut c, WHO, "nope.key", &json!(1), 11).is_err());
        let detail: String = c
            .query_row("SELECT detail FROM audit_log WHERE action='SETTING_UPDATE' ORDER BY seq DESC LIMIT 1", [], |r| r.get(0))
            .unwrap();
        assert!(detail.contains("festive") && detail.contains("dark"));
        // 失败的写入不留审计
        let n: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM audit_log WHERE action='SETTING_UPDATE'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 1);
        assert!(crate::audit::verify_all(&c).unwrap().ok());
    }

    #[test]
    fn spin_range_is_cross_checked() {
        let mut c = open_in_memory_migrated().unwrap();
        assert!(
            set(&mut c, WHO, "draw.spin_min_secs", &json!(8), 1).is_err(),
            "默认最大 6，最小 8 非法"
        );
        set(&mut c, WHO, "draw.spin_max_secs", &json!(9), 2).unwrap();
        set(&mut c, WHO, "draw.spin_min_secs", &json!(8), 3).unwrap();
        assert!(set(&mut c, WHO, "draw.spin_max_secs", &json!(7), 4).is_err());
    }

    #[test]
    fn tampered_stored_value_falls_back_to_default() {
        let c = open_in_memory_migrated().unwrap();
        c.execute("INSERT INTO setting(key,value,updated_by,updated_at) VALUES ('display.music_volume','999','x',1)", []).unwrap();
        assert_eq!(get_one(&c, "display.music_volume").unwrap(), json!(60));
    }
}
