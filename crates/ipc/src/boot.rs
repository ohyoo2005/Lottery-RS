//! 启动编排与密钥相关命令（设计文档 §15.2 / 降级 D3）。
//!
//! `boot()` 在应用启动时调用一次：创建/重签首个管理员、确保主密钥。
//! 初始密码与恢复码是**一次性展示**的机密：只存内存，不写日志、不写库明文；
//! 操作者点“我已保存”（`app_ack_first_run`）后清除。

use crate::auth_cmds::AppState;
use crate::envelope::ApiResponse;
use crate::guard::{lock_db, run};
use lottery_core::keystore::KeyStore;
use lottery_core::{CoreError, ErrorCode};
use lottery_repo::auth::bootstrap_admin;
use lottery_repo::keys::{ensure_master_key, recover_with_code, KeyOutcome};
use serde::{Deserialize, Serialize};

/// 首次运行需要展示给操作者的机密。
#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FirstRun {
    pub username: Option<String>,
    pub initial_password: Option<String>,
    pub recovery_code: Option<String>,
}

// 手写 Debug：绝不把机密打进日志/断言输出
impl std::fmt::Debug for FirstRun {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FirstRun")
            .field("secrets", &"<redacted>")
            .finish()
    }
}

impl FirstRun {
    fn is_empty(&self) -> bool {
        self.initial_password.is_none() && self.recovery_code.is_none()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BootInfo {
    /// 需要用户输入恢复码才能解锁手机号等加密字段（E5003）。
    pub need_recovery: bool,
    /// keyring 不可用，密钥仅驻留内存：界面常驻黄条（D3）。
    pub keyring_degraded: bool,
    pub first_run: Option<FirstRun>,
}

/// 启动编排。基础设施失败返回 Err（启动期允许直接退出，§11.3）。
pub fn boot(state: &AppState, store: &dyn KeyStore, now: i64) -> Result<(), CoreError> {
    let mut conn = lock_db(&state.db)?;
    let initial_password = bootstrap_admin(&mut conn, now)?;
    let outcome = ensure_master_key(&conn, store)?;
    drop(conn);

    let mut first = FirstRun {
        username: initial_password.as_ref().map(|_| "admin".to_string()),
        initial_password,
        recovery_code: None,
    };
    let mut info = BootInfo::default();
    match outcome {
        KeyOutcome::Ready {
            key,
            new_recovery_code,
            keyring_degraded,
        } => {
            lottery_repo::round::set_seed_key(Some(key));
            *state
                .master_key
                .lock()
                .map_err(|_| CoreError::new(ErrorCode::WindowFailed))? = Some(key);
            first.recovery_code = new_recovery_code;
            info.keyring_degraded = keyring_degraded;
        }
        KeyOutcome::NeedRecovery { keyring_degraded } => {
            info.need_recovery = true;
            info.keyring_degraded = keyring_degraded;
        }
    }
    info.first_run = if first.is_empty() { None } else { Some(first) };
    *state
        .boot
        .lock()
        .map_err(|_| CoreError::new(ErrorCode::WindowFailed))? = info;
    Ok(())
}

/// 前端启动时查询（未确认前可重复读取，防止刷新页面丢失机密）。
pub fn app_boot_info(state: &AppState) -> ApiResponse<BootInfo> {
    run(|| {
        state
            .boot
            .lock()
            .map(|g| g.clone())
            .map_err(|_| CoreError::new(ErrorCode::WindowFailed))
    })
}

/// 操作者确认已保存初始密码/恢复码后清除内存中的机密。
pub fn app_ack_first_run(state: &AppState) -> ApiResponse<()> {
    run(|| {
        let mut b = state
            .boot
            .lock()
            .map_err(|_| CoreError::new(ErrorCode::WindowFailed))?;
        b.first_run = None;
        Ok(())
    })
}

/// 用恢复码恢复主密钥（E5003 流程）。错误恢复码 → E5007。
pub fn key_recover(state: &AppState, store: &dyn KeyStore, code: &str) -> ApiResponse<()> {
    run(|| {
        let conn = lock_db(&state.db)?;
        let (key, degraded) = recover_with_code(&conn, store, code)?;
        drop(conn);
        lottery_repo::round::set_seed_key(Some(key));
        *state
            .master_key
            .lock()
            .map_err(|_| CoreError::new(ErrorCode::WindowFailed))? = Some(key);
        let mut b = state
            .boot
            .lock()
            .map_err(|_| CoreError::new(ErrorCode::WindowFailed))?;
        b.need_recovery = false;
        b.keyring_degraded = degraded;
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use lottery_core::keystore::{BrokenKeyStore, MemoryKeyStore};
    use lottery_repo::open_in_memory_migrated;
    use serde_json::Value;

    const T0: i64 = 1_000;

    fn st() -> AppState {
        AppState::new(open_in_memory_migrated().unwrap())
    }

    fn j<T: Serialize>(r: ApiResponse<T>) -> Value {
        serde_json::to_value(r).unwrap()
    }

    #[test]
    fn first_boot_yields_initial_password_and_recovery_code_once_acked() {
        let s = st();
        boot(&s, &MemoryKeyStore::new(), T0).unwrap();
        let v = j(app_boot_info(&s));
        assert_eq!(v["data"]["needRecovery"], false);
        assert_eq!(v["data"]["firstRun"]["username"], "admin");
        assert_eq!(
            v["data"]["firstRun"]["initialPassword"]
                .as_str()
                .unwrap()
                .len(),
            14
        );
        assert_eq!(
            v["data"]["firstRun"]["recoveryCode"]
                .as_str()
                .unwrap()
                .len(),
            32
        );
        assert!(s.master_key.lock().unwrap().is_some());
        // 未确认前刷新页面仍可读取
        assert!(j(app_boot_info(&s))["data"]["firstRun"].is_object());
        // 确认后清除
        j(app_ack_first_run(&s));
        assert!(j(app_boot_info(&s))["data"]["firstRun"].is_null());
    }

    #[test]
    fn debug_output_never_leaks_secrets() {
        let s = st();
        boot(&s, &MemoryKeyStore::new(), T0).unwrap();
        let info = s.boot.lock().unwrap().clone();
        let dbg = format!("{info:?}");
        let fr = info.first_run.unwrap();
        assert!(!dbg.contains(fr.initial_password.as_deref().unwrap()));
        assert!(!dbg.contains(fr.recovery_code.as_deref().unwrap()));
    }

    #[test]
    fn restart_before_first_login_reissues_password_but_not_recovery_code() {
        let s = st();
        let store = MemoryKeyStore::new();
        boot(&s, &store, T0).unwrap();
        let first = s.boot.lock().unwrap().first_run.clone().unwrap();
        boot(&s, &store, T0 + 1).unwrap();
        let second = s.boot.lock().unwrap().first_run.clone().unwrap();
        assert_ne!(first.initial_password, second.initial_password);
        assert!(
            second.recovery_code.is_none(),
            "恢复码只在首次生成时给出一次"
        );
    }

    #[test]
    fn broken_keyring_on_first_run_is_degraded_but_usable() {
        let s = st();
        boot(&s, &BrokenKeyStore, T0).unwrap();
        let b = s.boot.lock().unwrap().clone();
        assert!(b.keyring_degraded && !b.need_recovery);
        assert!(
            s.master_key.lock().unwrap().is_some(),
            "降级模式密钥驻留内存"
        );
    }

    #[test]
    fn lost_keyring_needs_recovery_then_wrong_and_right_code() {
        let s = st();
        boot(&s, &MemoryKeyStore::new(), T0).unwrap();
        let code = s
            .boot
            .lock()
            .unwrap()
            .first_run
            .clone()
            .unwrap()
            .recovery_code
            .unwrap();
        let key = s.master_key.lock().unwrap().unwrap();

        // 模拟重装/换机：新的空 keyring，应用内存状态清空
        let s2 = AppState::new(std::mem::replace(
            &mut *s.db.lock().unwrap(),
            open_in_memory_migrated().unwrap(),
        ));
        let fresh = MemoryKeyStore::new();
        boot(&s2, &fresh, T0 + 5).unwrap();
        assert!(s2.boot.lock().unwrap().need_recovery);
        assert!(s2.master_key.lock().unwrap().is_none());

        assert_eq!(
            j(key_recover(&s2, &fresh, "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"))["code"],
            "E5007"
        );
        assert_eq!(j(key_recover(&s2, &fresh, &code))["ok"], true);
        assert!(!s2.boot.lock().unwrap().need_recovery);
        assert_eq!(*s2.master_key.lock().unwrap(), Some(key));
    }
}
