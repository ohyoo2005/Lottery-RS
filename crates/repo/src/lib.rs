//! Lottery-RS 数据层（设计文档 §8）。
//!
//! 红线 T5：数据库变更只经迁移器；T6：所有 SQL 参数绑定；A1：审计只增。

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod activity;
pub mod audit;
pub mod auditq;
pub mod auth;
pub mod backup;
pub mod common;
pub mod db;
pub mod dbview;
pub mod error;
pub mod game;
pub mod keys;
pub mod legacy;
pub mod media;
pub mod migrate;
pub mod participant;
pub mod pii;
pub mod prize;
pub mod report;
pub mod round;
pub mod rule;
pub mod seed;
pub mod seed_defaults;
pub mod setting;
pub mod support;
pub mod sys;
pub mod users;
pub mod win;

pub use db::{apply_pragmas, open_in_memory, open_path};
pub use error::{Error, Result};
pub use migrate::{migrate, Migration, MigrationError};

/// 全部迁移（版本从 1 连续递增；已发布的永不修改，只追加）。
pub const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "baseline",
        sql: include_str!("../migrations/V1__baseline.sql"),
    },
    Migration {
        version: 2,
        name: "activity_member",
        sql: include_str!("../migrations/V2__activity_member.sql"),
    },
    Migration {
        version: 3,
        name: "activity_archived_at",
        sql: include_str!("../migrations/V3__activity_archived_at.sql"),
    },
    Migration {
        version: 4,
        name: "media_asset",
        sql: include_str!("../migrations/V4__media_asset.sql"),
    },
    Migration {
        version: 5,
        name: "prize_game",
        sql: include_str!("../migrations/V5__prize_game.sql"),
    },
];

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// 打开磁盘库 → PRAGMA 基线 → 迁移 → 种子。迁移失败必须阻断启动（E6002，红线 T5）。
pub fn open_and_migrate(
    path: &std::path::Path,
) -> std::result::Result<rusqlite::Connection, lottery_core::CoreError> {
    let mut conn = open_path(path).map_err(Error::from)?;
    migrate(&mut conn, MIGRATIONS)?;
    seed::ensure_builtin_roles(&conn)?;
    seed_defaults::ensure_defaults(&conn, now_ms())?;
    audit::ensure_genesis(&conn)?;
    Ok(conn)
}

/// 内存库版本，供各层集成测试使用。
pub fn open_in_memory_migrated(
) -> std::result::Result<rusqlite::Connection, lottery_core::CoreError> {
    let mut conn = open_in_memory().map_err(Error::from)?;
    migrate(&mut conn, MIGRATIONS)?;
    seed::ensure_builtin_roles(&conn)?;
    seed_defaults::ensure_defaults(&conn, now_ms())?;
    audit::ensure_genesis(&conn)?;
    Ok(conn)
}

#[cfg(test)]
mod chaos_tests;
#[cfg(test)]
mod lifecycle_tests;
#[cfg(test)]
mod schema_tests;
#[cfg(test)]
pub(crate) mod testutil;
