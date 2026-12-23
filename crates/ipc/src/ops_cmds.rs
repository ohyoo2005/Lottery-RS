//! M4 领奖与治理命令（设计文档 §10.2 G/H/I/J/L）：核验台账、审计、备份恢复、重置、健康检查、公平性报告。
//!
//! 本层只做守卫与转发。备份口令/恢复确认文本只在入参里短暂存在，不进日志与审计。

use crate::auth_cmds::AppState;
use crate::envelope::ApiResponse;
use crate::guard::{authorize, lock_db, run, Access};
use crate::prep_cmds::FileDto;
use data_encoding::BASE64;
use lottery_core::{CoreError, ErrorCode};
use lottery_repo::auditq::{self, AuditFilter, AuditItem, ChainResult};
use lottery_repo::auth::SessionCtx;
use lottery_repo::backup::{
    self, BackupRecord, RestoreReport, VerifyReport, KIND_MANUAL, MIN_FREE_BYTES,
};
use lottery_repo::common::{Actor, Page, PageReq};
use lottery_repo::report;
use lottery_repo::sys::{self, Check, RecoverNote, ResetScope, SysInfo};
use lottery_repo::win::{self, ClaimReport, RecordFilter, Stats, WinRecord};
use rusqlite::Connection;
use serde::Serialize;
use std::path::PathBuf;

type R<T> = Result<T, CoreError>;

const XLSX: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

fn actor(c: &SessionCtx) -> Actor<'_> {
    Actor {
        id: c.user.id,
        username: &c.user.username,
    }
}

fn file(bytes: Vec<u8>, mime: &'static str) -> FileDto {
    FileDto {
        mime,
        data_base64: BASE64.encode(&bytes),
    }
}

fn dir(s: &AppState) -> R<PathBuf> {
    s.backup_dir
        .lock()
        .map_err(|_| CoreError::new(ErrorCode::WindowFailed))?
        .clone()
        .ok_or_else(|| {
            CoreError::with_msg(ErrorCode::IoFailure, "备份目录尚未就绪，请重启应用后重试。")
        })
}

fn read<T: Serialize>(
    s: &AppState,
    token: &str,
    perm: &str,
    now: i64,
    f: impl FnOnce(&Connection, &SessionCtx) -> R<T>,
) -> ApiResponse<T> {
    run(|| {
        let conn = lock_db(&s.db)?;
        let ctx = authorize(&conn, token, Access::Perm(perm), now)?;
        f(&conn, &ctx)
    })
}

fn write<T: Serialize>(
    s: &AppState,
    token: &str,
    perm: &str,
    now: i64,
    f: impl FnOnce(&mut Connection, &SessionCtx) -> R<T>,
) -> ApiResponse<T> {
    run(|| {
        let mut conn = lock_db(&s.db)?;
        let ctx = authorize(&conn, token, Access::Perm(perm), now)?;
        f(&mut conn, &ctx)
    })
}

// ───── 中奖核验与台账 ─────

pub fn win_search(
    s: &AppState,
    token: &str,
    query: String,
    exact: bool,
    activity_id: Option<i64>,
    now: i64,
) -> ApiResponse<Vec<WinRecord>> {
    read(s, token, "record:view", now, |c, _| {
        win::search(c, &query, exact, activity_id)
    })
}

pub fn record_page(
    s: &AppState,
    token: &str,
    filter: RecordFilter,
    page: i64,
    size: i64,
    now: i64,
) -> ApiResponse<Page<WinRecord>> {
    read(s, token, "record:view", now, |c, _| {
        win::page(c, &filter, PageReq { page, size })
    })
}

pub fn record_stats(
    s: &AppState,
    token: &str,
    activity_id: Option<i64>,
    now: i64,
) -> ApiResponse<Stats> {
    read(s, token, "record:view", now, |c, _| {
        win::stats(c, activity_id)
    })
}

pub fn win_claim(
    s: &AppState,
    token: &str,
    ids: Vec<i64>,
    operator: String,
    now: i64,
) -> ApiResponse<ClaimReport> {
    write(s, token, "record:claim", now, |c, x| {
        win::claim(c, actor(x), &ids, &operator, now)
    })
}

pub fn win_forfeit(
    s: &AppState,
    token: &str,
    id: i64,
    reason: String,
    now: i64,
) -> ApiResponse<()> {
    write(s, token, "record:forfeit", now, |c, x| {
        win::forfeit(c, actor(x), id, &reason, now)
    })
}

pub fn win_void(s: &AppState, token: &str, id: i64, reason: String, now: i64) -> ApiResponse<()> {
    write(s, token, "record:void", now, |c, x| {
        win::void(c, actor(x), id, &reason, now)
    })
}

pub fn win_export_ledger(
    s: &AppState,
    token: &str,
    activity_id: i64,
    unclaimed_only: bool,
    now: i64,
) -> ApiResponse<FileDto> {
    write(s, token, "record:export", now, |c, x| {
        win::export_ledger(c, actor(x), activity_id, unclaimed_only, now).map(|b| file(b, XLSX))
    })
}

pub fn fairness_report(
    s: &AppState,
    token: &str,
    activity_id: i64,
    now: i64,
) -> ApiResponse<FileDto> {
    write(s, token, "record:view", now, |c, x| {
        report::fairness_report(c, actor(x), activity_id, now).map(|b| file(b, "text/html"))
    })
}

// ───── 审计 ─────

pub fn audit_page(
    s: &AppState,
    token: &str,
    filter: AuditFilter,
    page: i64,
    size: i64,
    now: i64,
) -> ApiResponse<Page<AuditItem>> {
    read(s, token, "log:view", now, |c, _| {
        auditq::page(c, &filter, PageReq { page, size })
    })
}

pub fn audit_actions(s: &AppState, token: &str, now: i64) -> ApiResponse<Vec<String>> {
    read(s, token, "log:view", now, |c, _| auditq::actions(c))
}

pub fn audit_export(
    s: &AppState,
    token: &str,
    filter: AuditFilter,
    now: i64,
) -> ApiResponse<FileDto> {
    write(s, token, "log:view", now, |c, x| {
        auditq::export(c, actor(x), &filter, now).map(|b| file(b, XLSX))
    })
}

pub fn audit_verify_chain(s: &AppState, token: &str, now: i64) -> ApiResponse<ChainResult> {
    write(s, token, "audit:verify", now, |c, x| {
        auditq::verify_chain(c, actor(x), now)
    })
}

// ───── 备份与重置 ─────

/// 手动备份。`target_dir` 给定时备份到该目录（如 U 盘），必须是已存在的目录。
pub fn backup_create(
    s: &AppState,
    token: &str,
    encrypt: bool,
    passphrase: Option<String>,
    target_dir: Option<String>,
    now: i64,
) -> ApiResponse<i64> {
    run(|| {
        let default = dir(s)?;
        let mut conn = lock_db(&s.db)?;
        let ctx = authorize(&conn, token, Access::Perm("backup:export"), now)?;
        let d = match target_dir
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
        {
            Some(t) => {
                let p = PathBuf::from(t);
                if !p.is_dir() {
                    return Err(CoreError::with_msg(
                        ErrorCode::IoFailure,
                        "指定的备份目录不存在，请检查路径或插好 U 盘后重试。",
                    ));
                }
                p
            }
            None => default,
        };
        let pass = if encrypt {
            Some(passphrase.unwrap_or_default())
        } else {
            None
        };
        backup::create(
            &mut conn,
            actor(&ctx),
            &d,
            KIND_MANUAL,
            pass.as_deref(),
            "手动备份",
            MIN_FREE_BYTES,
            now,
        )
    })
}

pub fn backup_list(s: &AppState, token: &str, now: i64) -> ApiResponse<Vec<BackupRecord>> {
    read(s, token, "backup:manage", now, |c, _| backup::list(c))
}

pub fn backup_verify(
    s: &AppState,
    token: &str,
    id: Option<i64>,
    file_path: Option<String>,
    passphrase: Option<String>,
    now: i64,
) -> ApiResponse<VerifyReport> {
    run(|| {
        let d = dir(s)?;
        let conn = lock_db(&s.db)?;
        authorize(&conn, token, Access::Perm("backup:manage"), now)?;
        backup::verify(&conn, &d, id, file_path.as_deref(), passphrase.as_deref())
    })
}

pub fn backup_restore(
    s: &AppState,
    token: &str,
    file_path: String,
    passphrase: Option<String>,
    confirm_text: String,
    now: i64,
) -> ApiResponse<RestoreReport> {
    run(|| {
        let d = dir(s)?;
        let mut conn = lock_db(&s.db)?;
        let ctx = authorize(&conn, token, Access::Perm("backup:restore"), now)?;
        backup::restore(
            &mut conn,
            actor(&ctx),
            &d,
            &file_path,
            passphrase.as_deref(),
            &confirm_text,
            MIN_FREE_BYTES,
            now,
        )
    })
}

pub fn backup_prune(s: &AppState, token: &str, now: i64) -> ApiResponse<usize> {
    write(s, token, "backup:manage", now, |c, x| {
        backup::prune(c, actor(x), now)
    })
}

/// 数据重置的管理员确认信息（只在内存中使用，不落库、不记日志）。
#[derive(serde::Deserialize)]
pub struct AdminProof {
    pub username: String,
    pub password: String,
}

pub fn data_reset(
    s: &AppState,
    token: &str,
    scope: String,
    confirm_text: String,
    reason: String,
    admin: AdminProof,
    now: i64,
) -> ApiResponse<i64> {
    run(|| {
        let d = dir(s)?;
        let scope = ResetScope::parse(&scope)?;
        let mut conn = lock_db(&s.db)?;
        let ctx = authorize(&conn, token, Access::Perm("system:reset"), now)?;
        // 不可逆操作：权限之外还要管理员口令（口令不入日志与审计）
        lottery_repo::auth::verify_admin_password(
            &mut conn,
            &admin.username,
            &admin.password,
            now,
        )?;
        sys::data_reset(
            &mut conn,
            actor(&ctx),
            &d,
            scope,
            &confirm_text,
            &reason,
            MIN_FREE_BYTES,
            now,
        )
    })
}

// ───── 系统与运维 ─────

fn degraded(s: &AppState) -> bool {
    s.boot.lock().map(|b| b.keyring_degraded).unwrap_or(false)
}

pub fn sys_info(s: &AppState, token: &str, now: i64) -> ApiResponse<SysInfo> {
    run(|| {
        let d = dir(s).unwrap_or_else(|_| std::env::temp_dir());
        let conn = lock_db(&s.db)?;
        let ctx = authorize(&conn, token, Access::Session, now)?;
        if ctx.user.must_change_pwd {
            return Err(CoreError::new(ErrorCode::MustChangePwd));
        }
        sys::info(&conn, &d, degraded(s))
    })
}

pub fn sys_health(s: &AppState, token: &str, now: i64) -> ApiResponse<Vec<Check>> {
    run(|| {
        let d = dir(s).unwrap_or_else(|_| std::env::temp_dir());
        let conn = lock_db(&s.db)?;
        authorize(&conn, token, Access::Perm("ops:view"), now)?;
        sys::health(&conn, &d, degraded(s), now)
    })
}

/// 启动自愈提示（D1）；登录后读取，用于运维页横幅。
pub fn sys_recover_note(s: &AppState, token: &str, now: i64) -> ApiResponse<Option<RecoverNote>> {
    read(s, token, "ops:view", now, |_, _| {
        Ok(s.recover_note
            .lock()
            .map_err(|_| CoreError::new(ErrorCode::WindowFailed))?
            .clone())
    })
}

// ───── 自动备份（§15.3 备份节奏；失败强提示 D10）─────

const SYSTEM: Actor<'static> = Actor {
    id: 0,
    username: "system",
};

/// 启动自动备份：`data.auto_backup_on_start` 开启，或距上次备份已超 24 小时（每日首次运行）。
/// 返回新备份 id；无需备份返回 `Ok(None)`；失败返回带“手动导出”提示的错误，由壳层广播 `system://degraded`。
pub fn auto_backup_on_start(s: &AppState, now: i64) -> R<Option<i64>> {
    let d = dir(s)?;
    let mut conn = lock_db(&s.db)?;
    let on = lottery_repo::setting::get_one(&conn, "data.auto_backup_on_start")
        .ok()
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let last = backup::latest_at(&conn)?;
    let stale = last.map(|t| now - t > 24 * 3600 * 1000).unwrap_or(true);
    if !on && !stale {
        return Ok(None);
    }
    let kind = if on {
        backup::KIND_AUTO_START
    } else {
        backup::KIND_AUTO_DAILY
    };
    let id = backup::auto(&mut conn, SYSTEM, &d, kind, MIN_FREE_BYTES, now)?;
    let _ = backup::prune(&mut conn, SYSTEM, now);
    Ok(Some(id))
}

/// 定时检查（壳层每 30 分钟调用）：距上次备份超过 24 小时则做一次“每日自动备份”。
/// 失败写入降级告警，避免长时间无人察觉（D10）。
pub fn auto_backup_if_stale(s: &AppState, now: i64) -> R<Option<i64>> {
    let d = dir(s)?;
    let mut conn = lock_db(&s.db)?;
    let stale = backup::latest_at(&conn)?
        .map(|t| now - t > 24 * 3600 * 1000)
        .unwrap_or(true);
    if !stale {
        return Ok(None);
    }
    let r = backup::auto(
        &mut conn,
        SYSTEM,
        &d,
        backup::KIND_AUTO_DAILY,
        MIN_FREE_BYTES,
        now,
    );
    match r {
        Ok(id) => {
            let _ = backup::prune(&mut conn, SYSTEM, now);
            Ok(Some(id))
        }
        Err(e) => {
            s.push_alert(&e.msg);
            Err(e)
        }
    }
}

/// 读取后台降级告警（登录即可）。
pub fn sys_alerts(s: &AppState, token: &str, now: i64) -> ApiResponse<Vec<String>> {
    run(|| {
        let conn = lock_db(&s.db)?;
        authorize(&conn, token, Access::Session, now)?;
        Ok(s.alerts.lock().map(|a| a.clone()).unwrap_or_default())
    })
}

/// 确认并清除告警（管理员处理后）。
pub fn sys_alerts_clear(s: &AppState, token: &str, now: i64) -> ApiResponse<()> {
    run(|| {
        let conn = lock_db(&s.db)?;
        authorize(&conn, token, Access::Perm("ops:view"), now)?;
        if let Ok(mut a) = s.alerts.lock() {
            a.clear();
        }
        Ok(())
    })
}

/// 每轮确认后自动备份（在事务外调用，失败只告警，不影响已确认的结果）。
pub fn auto_backup_after_round(s: &AppState, now: i64) -> R<i64> {
    let d = dir(s)?;
    let mut conn = lock_db(&s.db)?;
    let id = backup::auto(
        &mut conn,
        SYSTEM,
        &d,
        backup::KIND_AUTO_ROUND,
        MIN_FREE_BYTES,
        now,
    )?;
    let _ = backup::prune(&mut conn, SYSTEM, now);
    Ok(id)
}

#[cfg(test)]
mod tests;
