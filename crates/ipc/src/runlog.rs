//! 运行日志（设计文档 §13）：`{数据目录}/logs/app-YYYYMMDD.log`，一行一个 JSON。
//! 单日超 20MB 轮转，保留 14 天。与审计表双轨：审计事件镜像为 `evt=audit`，权威源仍是数据库哈希链。
//!
//! 保护用户数据与商业秘密：只记录事件名、错误码、实体 id 等元数据，**不记录错误文案与审计明细**
//! （其中可能含业务内容）；写入前再统一掩码手机号兜底。日志失败一律忽略，绝不影响业务。

use serde_json::{json, Value};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// 单文件上限。
pub const MAX_BYTES: u64 = 20 * 1024 * 1024;
/// 保留天数。
pub const KEEP_DAYS: i64 = 14;
const DAY_MS: i64 = 86_400_000;
/// 东八区偏移（§13.1 统一 Asia/Shanghai）。
const CN_MS: i64 = 8 * 3_600_000;

struct Logger {
    dir: PathBuf,
    /// 已镜像到的审计序号。
    audit_seq: i64,
}

static LOGGER: Mutex<Option<Logger>> = Mutex::new(None);

/// 启用日志并清理过期文件。`audit_seq` 为当前审计末尾（历史记录不重复镜像）。
pub fn init(dir: &Path, audit_seq: i64, now_ms: i64) {
    if fs::create_dir_all(dir).is_err() {
        return;
    }
    cleanup(dir, now_ms);
    if let Ok(mut g) = LOGGER.lock() {
        *g = Some(Logger {
            dir: dir.to_path_buf(),
            audit_seq,
        });
    }
}

/// 写一条日志；未启用时什么都不做。
pub fn write(level: &str, evt: &str, detail: Value, now_ms: i64) {
    if let Ok(g) = LOGGER.lock() {
        if let Some(l) = g.as_ref() {
            append(&l.dir, level, evt, detail, now_ms);
        }
    }
}

/// 把新增的审计记录镜像进运行日志（只取动作、实体与序号）。
pub fn mirror_audit(conn: &rusqlite::Connection, now_ms: i64) {
    let Ok(mut g) = LOGGER.lock() else { return };
    let Some(l) = g.as_mut() else { return };
    let Ok(rows) = lottery_repo::audit::brief_after(conn, l.audit_seq, 500) else {
        return;
    };
    for r in rows {
        append(
            &l.dir,
            "INFO",
            "audit",
            json!({"seq": r.seq, "action": r.action, "user": r.username,
                   "targetType": r.target_type, "targetId": r.target_id}),
            now_ms,
        );
        l.audit_seq = r.seq;
    }
}

fn append(dir: &Path, level: &str, evt: &str, detail: Value, now_ms: i64) {
    let (y, m, d, hh, mm, ss) = civil(now_ms + CN_MS);
    let line = json!({
        "ts": format!("{y:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}.{:03}+08:00", now_ms.rem_euclid(1000)),
        "lvl": level,
        "evt": evt,
        "detail": mask_value(detail),
    });
    let path = dir.join(format!("app-{y:04}{m:02}{d:02}.log"));
    if fs::metadata(&path).map(|x| x.len()).unwrap_or(0) >= MAX_BYTES {
        let mut n = 1;
        while dir.join(format!("app-{y:04}{m:02}{d:02}.{n}.log")).exists() {
            n += 1;
        }
        let _ = fs::rename(&path, dir.join(format!("app-{y:04}{m:02}{d:02}.{n}.log")));
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "{line}");
    }
}

/// 删除超过保留期的日志（按文件名日期判断，只动 `app-YYYYMMDD*.log`）。
pub fn cleanup(dir: &Path, now_ms: i64) {
    let (y, m, d, ..) = civil(now_ms + CN_MS - KEEP_DAYS * DAY_MS);
    let oldest = y * 10_000 + m * 100 + d;
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let date = name
            .strip_prefix("app-")
            .filter(|_| name.ends_with(".log"))
            .and_then(|s| s.get(..8))
            .and_then(|s| s.parse::<i64>().ok());
        if date.is_some_and(|x| x < oldest) {
            let _ = fs::remove_file(e.path());
        }
    }
}

/// 递归掩码字符串中的 11 位手机号（红线 A2）。
fn mask_value(v: Value) -> Value {
    match v {
        Value::String(s) => Value::String(mask_phones(&s)),
        Value::Array(a) => Value::Array(a.into_iter().map(mask_value).collect()),
        Value::Object(o) => Value::Object(o.into_iter().map(|(k, v)| (k, mask_value(v))).collect()),
        other => other,
    }
}

fn mask_phones(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < c.len() {
        let mut j = i;
        while j < c.len() && c[j].is_ascii_digit() {
            j += 1;
        }
        if j == i {
            out.push(c[i]);
            i += 1;
            continue;
        }
        if j - i == 11 && c[i] == '1' {
            out.extend(&c[i..i + 3]);
            out.push_str("****");
            out.extend(&c[i + 7..j]);
        } else {
            out.extend(&c[i..j]);
        }
        i = j;
    }
    out
}

/// epoch 毫秒 → (年, 月, 日, 时, 分, 秒)（公历换算，无时区库依赖）。
fn civil(ms: i64) -> (i64, i64, i64, i64, i64, i64) {
    let secs = ms.div_euclid(1000);
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d, rem / 3600, rem % 3600 / 60, rem % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_797_984_000_000; // 2026-12-23T00:00:00Z

    #[test]
    fn civil_and_mask() {
        assert_eq!(civil(0), (1970, 1, 1, 0, 0, 0));
        assert_eq!(civil(NOW), (2026, 12, 23, 0, 0, 0));
        assert_eq!(mask_phones("电话13812345678。"), "电话138****5678。");
        assert_eq!(mask_phones("id 123456789012"), "id 123456789012");
    }

    #[test]
    fn append_rotates_and_cleans_up() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        append(p, "INFO", "t", json!({"x": "13812345678"}), NOW);
        let today = p.join("app-20261223.log");
        let line: Value = serde_json::from_str(fs::read_to_string(&today).unwrap().trim()).unwrap();
        assert_eq!(line["ts"], "2026-12-23T08:00:00.000+08:00");
        assert_eq!(line["detail"]["x"], "138****5678");

        fs::File::create(&today)
            .unwrap()
            .set_len(MAX_BYTES)
            .unwrap();
        append(p, "INFO", "t", json!({}), NOW);
        assert!(p.join("app-20261223.1.log").exists());
        assert!(fs::metadata(&today).unwrap().len() < 1000);

        fs::write(p.join("app-20261101.log"), "old").unwrap();
        fs::write(p.join("other.txt"), "keep").unwrap();
        cleanup(p, NOW);
        assert!(!p.join("app-20261101.log").exists());
        assert!(today.exists() && p.join("other.txt").exists());
    }

    #[test]
    fn audit_mirror_carries_no_detail() {
        let mut c = lottery_repo::open_in_memory_migrated().unwrap();
        lottery_repo::auth::bootstrap_admin(&mut c, NOW).unwrap();
        let dir = tempfile::tempdir().unwrap();
        init(dir.path(), 0, NOW);
        mirror_audit(&c, NOW);
        let s = fs::read_to_string(dir.path().join("app-20261223.log")).unwrap();
        assert!(s.contains("\"evt\":\"audit\""));
        assert!(!s.contains("\"prevHash\"") && !s.contains("password"));
    }
}
