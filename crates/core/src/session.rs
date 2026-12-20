//! 会话令牌与登录锁定的**纯决策逻辑**（设计文档 §12.5，FR-01）。
//! 持久化与审计由 `repo::auth` 在同一事务内完成。

use crate::constants::{LOGIN_FAIL_LOCK_COUNT, LOGIN_FAIL_LOCK_SECS};
use crate::crypto::random_bytes;
use crate::error::CoreError;
use sha2::{Digest, Sha256};

/// 生成会话令牌：返回 `(明文令牌, 令牌哈希)`。库里只存哈希，明文只发给前端内存。
pub fn new_session_token() -> Result<(String, String), CoreError> {
    let token = hex::encode(random_bytes::<32>()?);
    let hash = token_hash(&token);
    Ok((token, hash))
}

/// 令牌哈希（SHA256 十六进制）。
pub fn token_hash(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

/// 账号当前是否处于锁定中；返回剩余毫秒。
pub fn lock_remaining_ms(locked_until: Option<i64>, now_ms: i64) -> Option<i64> {
    locked_until.filter(|t| *t > now_ms).map(|t| t - now_ms)
}

/// 登录失败后的新状态：`(failed_attempts, locked_until)`。
/// 达到阈值即锁定 `LOGIN_FAIL_LOCK_SECS` 秒，并把失败计数清零（PV-06）。
pub fn on_login_failure(prev_failed: u32, now_ms: i64) -> (u32, Option<i64>) {
    let failed = prev_failed.saturating_add(1);
    if failed >= LOGIN_FAIL_LOCK_COUNT {
        (0, Some(now_ms + (LOGIN_FAIL_LOCK_SECS as i64) * 1000))
    } else {
        (failed, None)
    }
}

/// 向上取整到分钟，用于“请 N 分钟后再试”文案。
pub fn minutes_ceil(ms: i64) -> i64 {
    (ms.max(0) + 59_999) / 60_000
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_random_and_hash_matches() {
        let (t1, h1) = new_session_token().unwrap();
        let (t2, _) = new_session_token().unwrap();
        assert_ne!(t1, t2);
        assert_eq!(t1.len(), 64);
        assert_eq!(token_hash(&t1), h1);
        assert_ne!(t1, h1, "库内只存哈希，不得等于明文");
    }

    #[test]
    fn lock_triggers_on_fifth_failure_and_resets_counter() {
        let mut failed = 0;
        for i in 1..LOGIN_FAIL_LOCK_COUNT {
            let (f, lock) = on_login_failure(failed, 1_000);
            assert_eq!((f, lock), (i, None));
            failed = f;
        }
        let (f, lock) = on_login_failure(failed, 1_000);
        assert_eq!(f, 0);
        assert_eq!(lock, Some(1_000 + 600_000));
    }

    #[test]
    fn lock_remaining_and_expiry() {
        assert_eq!(lock_remaining_ms(Some(5_000), 1_000), Some(4_000));
        assert_eq!(lock_remaining_ms(Some(1_000), 1_000), None);
        assert_eq!(lock_remaining_ms(None, 1_000), None);
        assert_eq!(minutes_ceil(1), 1);
        assert_eq!(minutes_ceil(600_000), 10);
        assert_eq!(minutes_ceil(600_001), 11);
    }
}
