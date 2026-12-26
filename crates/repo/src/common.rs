//! 仓储层共用小工具：错误转译、操作人、事务内审计、分页。

use crate::audit::{append, NewAudit};
use crate::error::Error;
use lottery_core::{CoreError, ErrorCode};
use rusqlite::{Connection, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub type R<T> = Result<T, CoreError>;

pub fn dberr(e: rusqlite::Error) -> CoreError {
    Error::from(e).into()
}

/// E1001：参数不合法，`msg` 要说明下一步。
pub(crate) fn invalid(msg: impl Into<String>) -> CoreError {
    CoreError::with_msg(ErrorCode::InvalidParam, msg)
}

/// 当前状态不允许该操作，`msg` 要说明下一步。
pub(crate) fn conflict(msg: impl Into<String>) -> CoreError {
    CoreError::with_msg(ErrorCode::StateConflict, msg)
}

/// 操作人（来自已校验的会话）。
#[derive(Debug, Clone, Copy)]
pub struct Actor<'a> {
    pub id: i64,
    pub username: &'a str,
}

/// 开启 IMMEDIATE 事务（设计文档 F4：写操作串行化，避免并发写竞争）。
pub fn begin(conn: &mut Connection) -> R<Transaction<'_>> {
    conn.transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(dberr)
}

/// 在业务事务内追加审计（业务回滚则审计不入链）。`detail` 禁止含手机号明文（§13.5）。
pub fn audit_tx(
    tx: &Transaction<'_>,
    now: i64,
    who: Actor<'_>,
    action: &str,
    target_kind: &str,
    target_id: &str,
    detail: Value,
) -> R<()> {
    append(
        tx,
        &NewAudit {
            ts: now,
            user_id: Some(who.id),
            username: who.username,
            action,
            target_kind,
            target_id,
            detail,
        },
    )
    .map_err(CoreError::from)?;
    Ok(())
}

/// 分页入参（服务端兜底：page ≥ 1，size 取 1–200）。
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageReq {
    pub page: i64,
    pub size: i64,
}

impl PageReq {
    pub fn norm(self) -> (i64, i64) {
        let size = self.size.clamp(1, 200);
        (self.page.max(1), size)
    }
    pub fn offset(self) -> (i64, i64) {
        let (p, s) = self.norm();
        ((p - 1) * s, s)
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page<T> {
    pub total: i64,
    pub page: i64,
    pub size: i64,
    pub items: Vec<T>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_is_clamped() {
        assert_eq!(
            PageReq {
                page: 0,
                size: 9999
            }
            .norm(),
            (1, 200)
        );
        assert_eq!(PageReq { page: 3, size: 20 }.offset(), (40, 20));
        assert_eq!(PageReq { page: -5, size: 0 }.offset(), (0, 1));
    }
}
