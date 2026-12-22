//! M5 命令：隐私合规（PIPL）、数据浏览、旧系统迁移、关于页。只做守卫与转发。

use crate::auth_cmds::AppState;
use crate::envelope::ApiResponse;
use crate::guard::{authorize, lock_db, run, Access};
use data_encoding::BASE64;
use lottery_core::crypto::MasterKey;
use lottery_core::{CoreError, ErrorCode};
use lottery_repo::common::{Actor, Page, PageReq};
use lottery_repo::dbview::{self, TableStat};
use lottery_repo::legacy::{self, MigrationReport};
use lottery_repo::pii;
use serde_json::Value;

type R<T> = Result<T, CoreError>;

fn key(s: &AppState) -> R<Option<MasterKey>> {
    s.master_key
        .lock()
        .map(|g| *g)
        .map_err(|_| CoreError::new(ErrorCode::WindowFailed))
}

/// 隐私声明确认时间；登录后读取，未确认则前端弹出声明页。
pub fn privacy_status(s: &AppState, token: &str, now: i64) -> ApiResponse<Option<i64>> {
    run(|| {
        let conn = lock_db(&s.db)?;
        authorize(&conn, token, Access::Session, now)?;
        pii::privacy_status(&conn)
    })
}

pub fn privacy_accept(s: &AppState, token: &str, now: i64) -> ApiResponse<i64> {
    run(|| {
        let mut conn = lock_db(&s.db)?;
        let ctx = authorize(&conn, token, Access::Session, now)?;
        let who = Actor {
            id: ctx.user.id,
            username: &ctx.user.username,
        };
        pii::privacy_accept(&mut conn, who, now)
    })
}

pub fn pii_anonymize(s: &AppState, token: &str, ids: Vec<i64>, now: i64) -> ApiResponse<usize> {
    run(|| {
        let mut conn = lock_db(&s.db)?;
        let ctx = authorize(&conn, token, Access::Perm("participant:delete"), now)?;
        let who = Actor {
            id: ctx.user.id,
            username: &ctx.user.username,
        };
        pii::anonymize(&mut conn, who, &ids, now)
    })
}

pub fn pii_retention_preview(
    s: &AppState,
    token: &str,
    activity_id: i64,
    now: i64,
) -> ApiResponse<usize> {
    run(|| {
        let conn = lock_db(&s.db)?;
        authorize(&conn, token, Access::Perm("participant:delete"), now)?;
        pii::retention_preview(&conn, activity_id)
    })
}

pub fn pii_retention_purge(
    s: &AppState,
    token: &str,
    activity_id: i64,
    days: i64,
    confirm: String,
    now: i64,
) -> ApiResponse<usize> {
    run(|| {
        let mut conn = lock_db(&s.db)?;
        let ctx = authorize(&conn, token, Access::Perm("participant:delete"), now)?;
        if confirm != "PURGE" {
            return Err(CoreError::new(ErrorCode::ConfirmMismatch));
        }
        let who = Actor {
            id: ctx.user.id,
            username: &ctx.user.username,
        };
        pii::retention_purge(&mut conn, who, activity_id, days, now)
    })
}

pub fn ops_db_stats(s: &AppState, token: &str, now: i64) -> ApiResponse<Vec<TableStat>> {
    run(|| {
        let conn = lock_db(&s.db)?;
        authorize(&conn, token, Access::Perm("ops:view"), now)?;
        dbview::stats(&conn)
    })
}

pub fn ops_data_browse(
    s: &AppState,
    token: &str,
    table: String,
    page: i64,
    size: i64,
    now: i64,
) -> ApiResponse<Page<Vec<Value>>> {
    run(|| {
        let conn = lock_db(&s.db)?;
        authorize(&conn, token, Access::Perm("ops:view"), now)?;
        dbview::browse(&conn, &table, PageReq { page, size })
    })
}

/// 旧系统迁移：`commit=false` 预检（回滚），`commit=true` 落库。口令只在本次调用内存在。
pub fn migrate_from_v1(
    s: &AppState,
    token: &str,
    data_base64: String,
    passphrase: Option<String>,
    opts: legacy::LegacyOpts,
    commit: bool,
    now: i64,
) -> ApiResponse<MigrationReport> {
    if commit {
        if let Err(e) = crate::round_cmds::disk_guard(s) {
            return ApiResponse::err(&e);
        }
    }
    run(|| {
        let k = key(s)?;
        let mut conn = lock_db(&s.db)?;
        let ctx = authorize(&conn, token, Access::Perm("migrate:run"), now)?;
        let bytes = BASE64.decode(data_base64.as_bytes()).map_err(|_| {
            CoreError::with_msg(
                ErrorCode::InvalidParam,
                "文件内容无法读取，请重新选择文件后重试。",
            )
        })?;
        let who = Actor {
            id: ctx.user.id,
            username: &ctx.user.username,
        };
        legacy::migrate_from_v1(
            &mut conn,
            who,
            k.as_ref(),
            &bytes,
            passphrase.as_deref(),
            &opts,
            commit,
            now,
        )
    })
}

/// 把导出内容写到用户在系统“另存为”对话框里选定的路径（PV-22）。
/// 文件内容可能含个人信息，写入后在 unix 上收紧为仅当前用户可读写。
pub fn write_export(path: &str, data_base64: &str) -> ApiResponse<()> {
    run(|| {
        let bytes = BASE64.decode(data_base64.as_bytes()).map_err(|_| {
            CoreError::with_msg(
                ErrorCode::InvalidParam,
                "文件内容无法读取，请重新导出后重试。",
            )
        })?;
        let p = std::path::Path::new(path);
        std::fs::write(p, bytes).map_err(|_| {
            CoreError::with_msg(
                ErrorCode::IoFailure,
                "文件保存失败，请换一个位置（确认有写入权限且磁盘未满）后重试。",
            )
        })?;
        lottery_repo::backup::private_perms(p);
        Ok(())
    })
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AboutDto {
    pub version: &'static str,
    pub exe_sha256: Option<String>,
}

/// 关于页（§15.5 自校验入口）：版本 + 主程序 sha256。读不到文件时 sha 为 None，不报错。
pub fn app_about(exe: Option<&std::path::Path>) -> ApiResponse<AboutDto> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    // 分块流式计算（PV-52）：不把整个可执行文件读入内存
    let sha = exe.and_then(|p| {
        let mut f = std::fs::File::open(p).ok()?;
        let mut h = Sha256::new();
        let mut buf = vec![0u8; 1 << 20];
        loop {
            let n = f.read(&mut buf).ok()?;
            if n == 0 {
                break;
            }
            h.update(&buf[..n]);
        }
        Some(hex::encode(h.finalize()))
    });
    run(|| {
        Ok(AboutDto {
            version: env!("CARGO_PKG_VERSION"),
            exe_sha256: sha,
        })
    })
}

#[cfg(test)]
mod tests;
