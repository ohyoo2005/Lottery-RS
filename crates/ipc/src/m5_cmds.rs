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
    commit: bool,
    now: i64,
) -> ApiResponse<MigrationReport> {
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
            commit,
            now,
        )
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
    let sha = exe
        .and_then(|p| std::fs::read(p).ok())
        .map(|b| hex::encode(Sha256::digest(b)));
    run(|| {
        Ok(AboutDto {
            version: env!("CARGO_PKG_VERSION"),
            exe_sha256: sha,
        })
    })
}

#[cfg(test)]
mod tests;
