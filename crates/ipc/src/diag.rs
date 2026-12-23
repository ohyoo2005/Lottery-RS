//! 故障定位支持：前端异常落盘与“诊断包”导出。
//!
//! 目标是让维护人员拿到复现条件，同时不带出用户数据：前端送来的文字在这里（信任边界）统一脱敏，
//! 诊断包只含版本、环境、结构版本、健康检查、各表行数与运行日志。

use crate::envelope::ApiResponse;
use crate::guard::{authorize, lock_db, run, Access};
use crate::prep_cmds::FileDto;
use crate::AppState;
use data_encoding::BASE64;
use lottery_repo::{dbview, sys};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

/// 单次运行最多接收的前端异常条数（防止异常循环刷爆磁盘）。
const MAX_CLIENT_LOGS: usize = 500;
const MAX_FIELD: usize = 600;
const MAX_LOG_LINES: usize = 2_000;

static CLIENT_LOGS: AtomicUsize = AtomicUsize::new(0);

/// 脱敏：只保留 ASCII 可见字符（中文姓名、部门等随之去掉），抹掉引号内的内容，长数字串打码。
pub fn scrub(input: &str) -> String {
    let mut out = String::new();
    let mut quote: Option<char> = None;
    let mut digits = String::new();
    let flush = |out: &mut String, digits: &mut String| {
        if digits.len() >= 6 {
            out.push_str("<num>");
        } else {
            out.push_str(digits);
        }
        digits.clear();
    };
    for c in input.chars() {
        if let Some(q) = quote {
            if c == q {
                quote = None;
                out.push_str("<str>");
            } else if c == '\n' {
                quote = None;
                out.push_str("<str> ");
            }
            continue;
        }
        if c.is_ascii_digit() {
            digits.push(c);
            continue;
        }
        flush(&mut out, &mut digits);
        match c {
            '"' | '\'' | '`' => quote = Some(c),
            '\n' | '\t' => out.push(' '),
            c if c.is_ascii_graphic() || c == ' ' => out.push(c),
            _ => {}
        }
        if out.len() >= MAX_FIELD {
            break;
        }
    }
    flush(&mut out, &mut digits);
    if quote.is_some() {
        out.push_str("<str>");
    }
    out.truncate(MAX_FIELD);
    out
}

fn token_like(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ':' | '.'))
        .take(64)
        .collect()
}

/// 前端异常入日志。无需令牌：登录页、白屏时也要能记录。
pub fn client_log(
    source: &str,
    incident: &str,
    cmd: &str,
    code: &str,
    message: &str,
    now: i64,
) -> ApiResponse<()> {
    if CLIENT_LOGS.fetch_add(1, Ordering::Relaxed) < MAX_CLIENT_LOGS {
        crate::runlog::write(
            "ERROR",
            "client_error",
            json!({
                "source": token_like(source),
                "incident": token_like(incident),
                "cmd": token_like(cmd),
                "code": token_like(code),
                "message": scrub(message),
            }),
            now,
        );
    }
    ApiResponse::ok(())
}

/// 读运行日志尾部（按文件名顺序，最新在后）。
fn log_tail(dir: &Path, max: usize) -> Vec<String> {
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "log"))
        .collect();
    files.sort();
    let mut lines: Vec<String> = Vec::new();
    for f in files.iter().rev() {
        let text = std::fs::read_to_string(f).unwrap_or_default();
        let mut chunk: Vec<String> = text.lines().map(str::to_string).collect();
        chunk.append(&mut lines);
        lines = chunk;
        if lines.len() >= max {
            break;
        }
    }
    let skip = lines.len().saturating_sub(max);
    lines.split_off(skip)
}

/// 导出诊断包（JSON 文本）。
pub fn diag_export(s: &AppState, token: &str, now: i64) -> ApiResponse<FileDto> {
    run(|| {
        let data_dir = s
            .backup_dir
            .lock()
            .ok()
            .and_then(|d| d.as_ref().and_then(|p| p.parent().map(Path::to_path_buf)));
        let degraded = s.boot.lock().map(|b| b.keyring_degraded).unwrap_or(false);
        let conn = lock_db(&s.db)?;
        authorize(&conn, token, Access::Perm("ops:view"), now)?;
        let dir = data_dir.clone().unwrap_or_else(std::env::temp_dir);
        let info = sys::info(&conn, &dir, degraded)?;
        let backup_dir = dir.join("backups");
        let health = sys::health(&conn, &backup_dir, degraded, now)?;
        let tables: Vec<Value> = dbview::stats(&conn)?
            .into_iter()
            .map(|t| serde_json::to_value(t).unwrap_or(Value::Null))
            .collect();
        let startup = std::fs::read_to_string(dir.join("startup-error.log"))
            .map(|t| scrub(&t))
            .ok();
        let bundle = json!({
            "generatedAtMs": now,
            "os": std::env::consts::OS,
            "arch": std::env::consts::ARCH,
            "info": info,
            "health": health,
            "tables": tables,
            "startupError": startup,
            "logs": log_tail(&dir.join("logs"), MAX_LOG_LINES),
        });
        let text = serde_json::to_string_pretty(&bundle).unwrap_or_default();
        Ok(FileDto {
            mime: "application/json",
            data_base64: BASE64.encode(text.as_bytes()),
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrub_removes_names_quoted_values_and_long_numbers() {
        let s = scrub("张三 failed \"王小明,13812345678\" at app.js:12:3 id=13812345678 '李四");
        assert!(!s.contains('张') && !s.contains("138") && !s.contains("王"));
        assert!(s.contains("app.js:12:3") && s.contains("<str>") && s.contains("<num>"));
        assert!(scrub(&"a".repeat(5_000)).len() <= MAX_FIELD);
    }

    #[test]
    fn log_tail_keeps_newest_lines_across_files() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("app-20260101.log"), "1\n2\n").unwrap();
        std::fs::write(d.path().join("app-20260102.log"), "3\n4\n").unwrap();
        assert_eq!(log_tail(d.path(), 3), vec!["2", "3", "4"]);
        assert!(log_tail(&d.path().join("nope"), 3).is_empty());
    }
}
