//! 会话与权限守卫（设计文档 §10.1 鉴权、§11.3 panic 策略）。
//!
//! 注意：这里只做“谁能调用”的判定，不含业务规则（业务在 core）。

use crate::envelope::ApiResponse;
use lottery_core::permission::{has_permission, permission_label};
use lottery_core::{CoreError, ErrorCode};
use lottery_repo::auth::{validate_session, SessionCtx};
use lottery_repo::common::Actor;
use rusqlite::Connection;
use serde::Serialize;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Mutex;

/// 命令所需的访问级别。
#[derive(Debug, Clone, Copy)]
pub enum Access<'a> {
    /// 只要求已登录；允许“待强制改密”的会话（改密 / 登出）。
    Session,
    /// 已登录、已完成强制改密，且具备指定权限码（含继承规则）。
    Perm(&'a str),
    /// 同 `Perm`，但具备其中任一权限即可（只读回看类命令：控制台与审计员共用）。
    AnyPerm(&'a [&'a str]),
}

/// 校验令牌并按访问级别放行。
/// 权限不足 → E1003；待改密会话调用业务命令 → E2005。
pub fn authorize(
    conn: &Connection,
    token: &str,
    access: Access<'_>,
    now: i64,
) -> Result<SessionCtx, CoreError> {
    let ctx = validate_session(conn, token, now)?;
    let required: &[&str] = match &access {
        Access::Session => &[],
        Access::Perm(p) => std::slice::from_ref(p),
        Access::AnyPerm(p) => p,
    };
    if let Some(first) = required.first() {
        if ctx.user.must_change_pwd {
            return Err(CoreError::new(ErrorCode::MustChangePwd));
        }
        if !required.iter().any(|p| has_permission(&ctx.permissions, p)) {
            return Err(permission_denied(first));
        }
    }
    Ok(ctx)
}

/// 权限不足（E1003），文案含中文权限名与下一步（红线 U1）。
pub fn permission_denied(perm: &str) -> CoreError {
    CoreError::with_msg(
        ErrorCode::PermissionDenied,
        format!(
            "当前账号没有「{}」权限，请联系管理员开通。",
            permission_label(perm)
        ),
    )
}

/// 命令执行包装：捕获 panic 转 E6003，**进程不崩**（§11.3）；Mutex 中毒同样转 E6003。
pub fn run<T, F>(f: F) -> ApiResponse<T>
where
    T: Serialize,
    F: FnOnce() -> Result<T, CoreError>,
{
    let r = catch_unwind(AssertUnwindSafe(f))
        .unwrap_or_else(|_| Err(CoreError::new(ErrorCode::WindowFailed)));
    if let Err(e) = &r {
        // 只记错误码：文案可能含业务内容
        crate::runlog::write(
            "WARN",
            "command_error",
            serde_json::json!({"code": e.code.code()}),
            now_ms(),
        );
    }
    r.into()
}

/// 会话用户即操作人（写审计用）。
pub(crate) fn actor(ctx: &SessionCtx) -> Actor<'_> {
    Actor {
        id: ctx.user.id,
        username: &ctx.user.username,
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// 取库连接锁；中毒视为内部通信故障。
pub fn lock_db(m: &Mutex<Connection>) -> Result<std::sync::MutexGuard<'_, Connection>, CoreError> {
    m.lock()
        .map_err(|_| CoreError::new(ErrorCode::WindowFailed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use lottery_repo::auth::{bootstrap_admin, change_password, create_user, login, LoginReq};
    use lottery_repo::open_in_memory_migrated;

    const T0: i64 = 5_000_000;

    fn login_as(c: &mut Connection, u: &str, p: &str) -> String {
        login(
            c,
            &LoginReq {
                username: u,
                password: p,
                window_kind: "admin",
            },
            T0,
        )
        .unwrap()
        .token
    }

    #[test]
    fn forced_password_change_gates_business_commands() {
        let mut c = open_in_memory_migrated().unwrap();
        let pwd = bootstrap_admin(&mut c, T0).unwrap().unwrap();
        let tok = login_as(&mut c, "admin", &pwd);
        // 仅登录级命令可用
        assert!(authorize(&c, &tok, Access::Session, T0).is_ok());
        let e = authorize(&c, &tok, Access::Perm("lottery:draw"), T0).unwrap_err();
        assert_eq!(e.code, ErrorCode::MustChangePwd);
        // 改密后放行
        let ok = change_password(&mut c, &tok, &pwd, "NewPassw0rd9", T0).unwrap();
        assert!(authorize(&c, &ok.token, Access::Perm("lottery:draw"), T0).is_ok());
    }

    #[test]
    fn permission_denied_for_auditor_and_inherited_for_operator() {
        let mut c = open_in_memory_migrated().unwrap();
        bootstrap_admin(&mut c, T0).unwrap();
        create_user(&c, "aud", "审计", "Passw0rd123", "auditor", false, T0).unwrap();
        create_user(&c, "op", "操作员", "Passw0rd123", "operator", false, T0).unwrap();
        let aud = login_as(&mut c, "aud", "Passw0rd123");
        let op = login_as(&mut c, "op", "Passw0rd123");

        let e = authorize(&c, &aud, Access::Perm("lottery:draw"), T0).unwrap_err();
        assert_eq!(e.code, ErrorCode::PermissionDenied);
        assert!(e.msg.contains("联系管理员") && e.msg.contains("执行抽奖"));
        assert!(authorize(&c, &aud, Access::Perm("audit:verify"), T0).is_ok());
        // operator 拥有 participant:manage，继承 participant:import；但没有 strategy:fixed
        assert!(authorize(&c, &op, Access::Perm("participant:import"), T0).is_ok());
        assert_eq!(
            authorize(&c, &op, Access::Perm("strategy:fixed"), T0)
                .unwrap_err()
                .code,
            ErrorCode::PermissionDenied
        );
    }

    #[test]
    fn invalid_token_is_session_expired() {
        let c = open_in_memory_migrated().unwrap();
        let e = authorize(&c, "nope", Access::Session, T0).unwrap_err();
        assert_eq!(e.code, ErrorCode::SessionExpired);
    }

    #[test]
    fn panic_in_command_is_caught_as_e6003() {
        let r: ApiResponse<()> = run(|| -> Result<(), CoreError> { panic!("boom") });
        let v = serde_json::to_value(r).unwrap();
        assert_eq!(v["ok"], false);
        assert_eq!(v["code"], "E6003");
    }

    #[test]
    fn poisoned_lock_maps_to_e6003_not_panic() {
        let m = Mutex::new(open_in_memory_migrated().unwrap());
        let _ = catch_unwind(AssertUnwindSafe(|| {
            let _g = m.lock().unwrap();
            panic!("poison");
        }));
        assert_eq!(lock_db(&m).unwrap_err().code, ErrorCode::WindowFailed);
    }
}
