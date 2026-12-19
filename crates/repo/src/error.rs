//! 数据层错误（§11.1）：只转译为错误码，**不向上透传 SQL / 路径细节**。

use lottery_core::{CoreError, ErrorCode};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("数据库操作失败")]
    Db(#[from] rusqlite::Error),
    #[error("系统随机源不可用")]
    Entropy,
}

impl Error {
    /// 映射为业务错误码。审计触发器的 `E5006` 前缀、磁盘满、库损坏有专门码。
    pub fn code(&self) -> ErrorCode {
        use rusqlite::ErrorCode as Sq;
        match self {
            Error::Entropy => ErrorCode::KeyUnavailable,
            Error::Db(e) => {
                if e.to_string().contains("E5006") {
                    return ErrorCode::AuditAppendOnly;
                }
                match e.sqlite_error_code() {
                    Some(Sq::DiskFull) => ErrorCode::DiskFull,
                    Some(Sq::DatabaseCorrupt | Sq::NotADatabase) => ErrorCode::DbCorrupt,
                    Some(Sq::CannotOpen) => ErrorCode::DbOpenFailed,
                    _ => ErrorCode::IoFailure,
                }
            }
        }
    }
}

impl From<Error> for CoreError {
    fn from(e: Error) -> Self {
        CoreError::new(e.code())
    }
}

pub type Result<T> = std::result::Result<T, Error>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audit_trigger_message_maps_to_e5006() {
        let c = crate::open_in_memory().unwrap();
        c.execute_batch(
            "CREATE TABLE t(a); CREATE TRIGGER x BEFORE INSERT ON t
             BEGIN SELECT RAISE(ABORT, 'E5006: 审计日志只增'); END;",
        )
        .unwrap();
        let err = Error::from(c.execute("INSERT INTO t VALUES (1)", []).unwrap_err());
        assert_eq!(err.code(), ErrorCode::AuditAppendOnly);
        // 对外只剩错误码文案，不含 SQL 细节
        assert!(!CoreError::from(err).msg.contains("INSERT"));
    }
}
