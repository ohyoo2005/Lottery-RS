//! 迁移器（§8.5）：`PRAGMA user_version` 递进，事务内执行，失败整体回滚并阻断启动（E6002）。

use lottery_core::{CoreError, ErrorCode};
use rusqlite::Connection;
use thiserror::Error;

/// 一条迁移：版本号必须从 1 起连续递增。
#[derive(Debug, Clone, Copy)]
pub struct Migration {
    pub version: u32,
    pub name: &'static str,
    pub sql: &'static str,
}

#[derive(Debug, Error)]
pub enum MigrationError {
    #[error("迁移列表版本不连续：期望 {expected}，实际 {actual}")]
    NonContiguous { expected: u32, actual: u32 },
    #[error("数据库版本 {db} 高于程序支持的最新版本 {app}")]
    DbNewerThanApp { db: u32, app: u32 },
    #[error("迁移 V{version}__{name} 执行失败")]
    Failed {
        version: u32,
        name: &'static str,
        #[source]
        source: rusqlite::Error,
    },
    #[error("读取数据库版本失败")]
    Db(#[from] rusqlite::Error),
}

impl From<MigrationError> for CoreError {
    fn from(e: MigrationError) -> Self {
        // 不向上透传 SQL 细节（§11.1），仅映射错误码
        match e {
            MigrationError::DbNewerThanApp { .. } => CoreError::new(ErrorCode::BackupVersion),
            _ => CoreError::new(ErrorCode::MigrationFailed),
        }
    }
}

/// 执行所有未应用的迁移，返回最终版本号。
pub fn migrate(conn: &mut Connection, migrations: &[Migration]) -> Result<u32, MigrationError> {
    for (i, m) in migrations.iter().enumerate() {
        let expected = u32::try_from(i + 1).unwrap_or(u32::MAX);
        if m.version != expected {
            return Err(MigrationError::NonContiguous {
                expected,
                actual: m.version,
            });
        }
    }
    let app_latest = u32::try_from(migrations.len()).unwrap_or(u32::MAX);
    let current: u32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if current > app_latest {
        return Err(MigrationError::DbNewerThanApp {
            db: current,
            app: app_latest,
        });
    }
    for m in migrations.iter().filter(|m| m.version > current) {
        let tx = conn.transaction()?;
        let run = || -> rusqlite::Result<()> {
            tx.execute_batch(m.sql)?;
            // PRAGMA 不支持参数绑定；version 来自受信常量 u32，无注入面
            tx.execute_batch(&format!("PRAGMA user_version = {}", m.version))
        };
        run().map_err(|source| MigrationError::Failed {
            version: m.version,
            name: m.name,
            source,
        })?;
        tx.commit()?;
    }
    Ok(app_latest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_in_memory;

    const M1: Migration = Migration {
        version: 1,
        name: "t1",
        sql: "CREATE TABLE a(id INTEGER);",
    };
    const M2: Migration = Migration {
        version: 2,
        name: "t2",
        sql: "CREATE TABLE b(id INTEGER);",
    };
    const BAD: Migration = Migration {
        version: 2,
        name: "bad",
        sql: "CREATE TABLE a(id INTEGER);",
    };

    #[test]
    fn applies_in_order_and_is_idempotent() {
        let mut c = open_in_memory().unwrap();
        assert_eq!(migrate(&mut c, &[M1, M2]).unwrap(), 2);
        assert_eq!(migrate(&mut c, &[M1, M2]).unwrap(), 2);
        let v: u32 = c
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v, 2);
    }

    #[test]
    fn failed_migration_rolls_back_and_keeps_version() {
        let mut c = open_in_memory().unwrap();
        migrate(&mut c, &[M1]).unwrap();
        let err = migrate(&mut c, &[M1, BAD]).unwrap_err();
        assert!(matches!(err, MigrationError::Failed { version: 2, .. }));
        let v: u32 = c
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v, 1);
        assert_eq!(CoreError::from(err).code, ErrorCode::MigrationFailed);
    }

    #[test]
    fn rejects_non_contiguous_and_newer_db() {
        let mut c = open_in_memory().unwrap();
        assert!(matches!(
            migrate(&mut c, &[M2]).unwrap_err(),
            MigrationError::NonContiguous {
                expected: 1,
                actual: 2
            }
        ));
        migrate(&mut c, &[M1, M2]).unwrap();
        assert!(matches!(
            migrate(&mut c, &[M1]).unwrap_err(),
            MigrationError::DbNewerThanApp { db: 2, app: 1 }
        ));
    }
}
