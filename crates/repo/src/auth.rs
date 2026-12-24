//! 认证与会话（FR-01，设计文档 §10.2-A / §11.2-E2xxx / §12.5）。
//!
//! 所有写操作在 `BEGIN IMMEDIATE` 事务内完成，**审计与业务同事务**（§13.4）。
//! 注意：登录失败也必须落库（失败计数/锁定/审计），因此业务失败时仍然 COMMIT，
//! 只有基础设施错误才回滚。

use crate::audit::{append, NewAudit};
use crate::error::Error;
use lottery_core::constants::SESSION_TTL_MS;
use lottery_core::password::{
    generate_initial_password, hash_password, validate_with, verify_password, Policy,
};
use lottery_core::session::{
    lock_remaining_ms, minutes_ceil, new_session_token, on_login_failure, token_hash,
};
use lottery_core::{CoreError, ErrorCode};
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde_json::json;
use std::sync::OnceLock;

type R<T> = Result<T, CoreError>;

fn dberr(e: rusqlite::Error) -> CoreError {
    Error::from(e).into()
}

/// 用户公开信息（不含任何凭据）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserInfo {
    pub id: i64,
    pub username: String,
    pub display_name: String,
    pub role_code: String,
    pub must_change_pwd: bool,
}

/// 一次已校验会话的上下文，供权限守卫使用。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionCtx {
    pub user: UserInfo,
    pub permissions: Vec<String>,
    pub window_kind: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginOk {
    /// 会话令牌明文：只发给前端内存，库里只有哈希。
    pub token: String,
    pub ctx: SessionCtx,
}

pub struct LoginReq<'a> {
    pub username: &'a str,
    pub password: &'a str,
    pub window_kind: &'a str,
}

/// 防用户名枚举的时间侧信道：用户不存在时也做一次等价的 argon2 校验。
fn dummy_hash() -> &'static str {
    static H: OnceLock<String> = OnceLock::new();
    H.get_or_init(|| hash_password("dummy-Password-1").unwrap_or_default())
}

fn clip(s: &str) -> String {
    s.chars().take(64).collect()
}

fn parse_perms(json: &str) -> Vec<String> {
    // 解析失败按“无权限”处理（fail closed）
    serde_json::from_str(json).unwrap_or_default()
}

struct UserRow {
    id: i64,
    display_name: String,
    password_hash: String,
    status: i64,
    must_change_pwd: bool,
    failed_attempts: u32,
    locked_until: Option<i64>,
    role_code: String,
    permissions: String,
}

fn find_user(tx: &Connection, username: &str) -> R<Option<UserRow>> {
    tx.query_row(
        "SELECT u.id, u.display_name, u.password_hash, u.status, u.must_change_pwd,
                u.failed_attempts, u.locked_until, r.code, r.permissions
         FROM sys_user u JOIN role r ON r.id = u.role_id WHERE u.username = ?1",
        params![username],
        |r| {
            Ok(UserRow {
                id: r.get(0)?,
                display_name: r.get(1)?,
                password_hash: r.get(2)?,
                status: r.get(3)?,
                must_change_pwd: r.get::<_, i64>(4)? != 0,
                failed_attempts: r.get(5)?,
                locked_until: r.get(6)?,
                role_code: r.get(7)?,
                permissions: r.get(8)?,
            })
        },
    )
    .optional()
    .map_err(dberr)
}

fn audit(
    tx: &Connection,
    now: i64,
    user_id: Option<i64>,
    username: &str,
    action: &str,
    detail: serde_json::Value,
) -> R<()> {
    append(
        tx,
        &NewAudit {
            ts: now,
            user_id,
            username,
            action,
            target_kind: "user",
            target_id: &user_id.map(|i| i.to_string()).unwrap_or_default(),
            detail,
        },
    )
    .map(|_| ())
    .map_err(CoreError::from)
}

fn issue_session(tx: &Connection, user_id: i64, window_kind: &str, now: i64) -> R<String> {
    let (token, hash) = new_session_token()?;
    tx.execute(
        "INSERT INTO session(token_hash, user_id, window_kind, created_at, expires_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![hash, user_id, window_kind, now, now + SESSION_TTL_MS],
    )
    .map_err(dberr)?;
    Ok(token)
}

fn ctx_of(u: &UserRow, username: &str, window_kind: &str) -> SessionCtx {
    SessionCtx {
        user: UserInfo {
            id: u.id,
            username: username.to_string(),
            display_name: u.display_name.clone(),
            role_code: u.role_code.clone(),
            must_change_pwd: u.must_change_pwd,
        },
        permissions: parse_perms(&u.permissions),
        window_kind: window_kind.to_string(),
    }
}

/// 登录。业务失败（密码错/锁定/停用）也会提交失败计数与审计，再返回对应错误码。
pub fn login(conn: &mut Connection, req: &LoginReq<'_>, now: i64) -> R<LoginOk> {
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(dberr)?;
    let outcome = login_in_tx(&tx, req, now)?;
    tx.commit().map_err(dberr)?;
    outcome
}

fn login_in_tx(tx: &Transaction<'_>, req: &LoginReq<'_>, now: i64) -> R<R<LoginOk>> {
    let name = clip(req.username);
    let Some(u) = find_user(tx, &name)? else {
        let _ = verify_password(req.password, dummy_hash());
        audit(
            tx,
            now,
            None,
            &name,
            "LOGIN_FAILED",
            json!({"reason": "unknown_user"}),
        )?;
        return Ok(Err(CoreError::new(ErrorCode::BadCredentials)));
    };

    // 锁定中：不校验密码，直接告知剩余时间（避免锁定期间继续被爆破）
    if let Some(left) = lock_remaining_ms(u.locked_until, now) {
        audit(
            tx,
            now,
            Some(u.id),
            &name,
            "LOGIN_FAILED",
            json!({"reason": "locked"}),
        )?;
        return Ok(Err(CoreError::with_msg(
            ErrorCode::AccountLocked,
            format!(
                "账号已被临时锁定，请 {} 分钟后再试，或联系管理员解锁。",
                minutes_ceil(left)
            ),
        )));
    }

    if !verify_password(req.password, &u.password_hash) {
        let (failed, locked_until) = on_login_failure(u.failed_attempts, now);
        tx.execute(
            "UPDATE sys_user SET failed_attempts = ?1, locked_until = ?2, updated_at = ?3 WHERE id = ?4",
            params![failed, locked_until, now, u.id],
        )
        .map_err(dberr)?;
        audit(
            tx,
            now,
            Some(u.id),
            &name,
            "LOGIN_FAILED",
            json!({"reason": "bad_password"}),
        )?;
        if locked_until.is_some() {
            audit(tx, now, Some(u.id), &name, "ACCOUNT_LOCKED", json!({}))?;
            return Ok(Err(CoreError::new(ErrorCode::AccountLocked)));
        }
        return Ok(Err(CoreError::new(ErrorCode::BadCredentials)));
    }

    // 密码正确后才披露“已停用”，避免未认证者探测账号状态
    if u.status == 0 {
        audit(
            tx,
            now,
            Some(u.id),
            &name,
            "LOGIN_FAILED",
            json!({"reason": "disabled"}),
        )?;
        return Ok(Err(CoreError::new(ErrorCode::AccountDisabled)));
    }

    tx.execute(
        "UPDATE sys_user SET failed_attempts = 0, locked_until = NULL, last_login_at = ?1, updated_at = ?1 WHERE id = ?2",
        params![now, u.id],
    )
    .map_err(dberr)?;
    let expired = password_expired(tx, u.id, now);
    if expired {
        tx.execute(
            "UPDATE sys_user SET must_change_pwd = 1 WHERE id = ?1",
            params![u.id],
        )
        .map_err(dberr)?;
    }
    let token = issue_session(tx, u.id, req.window_kind, now)?;
    audit(
        tx,
        now,
        Some(u.id),
        &name,
        "LOGIN",
        json!({"window": req.window_kind, "pwdExpired": expired}),
    )?;
    let mut ctx = ctx_of(&u, &name, req.window_kind);
    if expired {
        ctx.user.must_change_pwd = true;
    }
    Ok(Ok(LoginOk { token, ctx }))
}

/// 校验会话令牌并返回上下文。过期/不存在/用户停用 → E1002。
pub fn validate_session(conn: &Connection, token: &str, now: i64) -> R<SessionCtx> {
    let expired = || CoreError::new(ErrorCode::SessionExpired);
    let row = conn
        .query_row(
            "SELECT s.window_kind, s.expires_at, u.id, u.username, u.display_name, u.status,
                    u.must_change_pwd, r.code, r.permissions
             FROM session s
             JOIN sys_user u ON u.id = s.user_id
             JOIN role r ON r.id = u.role_id
             WHERE s.token_hash = ?1",
            params![token_hash(token)],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    UserInfo {
                        id: r.get(2)?,
                        username: r.get(3)?,
                        display_name: r.get(4)?,
                        role_code: r.get(7)?,
                        must_change_pwd: r.get::<_, i64>(6)? != 0,
                    },
                    r.get::<_, i64>(5)?,
                    r.get::<_, String>(8)?,
                ))
            },
        )
        .optional()
        .map_err(dberr)?
        .ok_or_else(expired)?;
    let (window_kind, expires_at, user, status, perms) = row;
    if expires_at <= now || status == 0 {
        return Err(expired());
    }
    Ok(SessionCtx {
        user,
        permissions: parse_perms(&perms),
        window_kind,
    })
}

/// 登出：删除会话并审计。令牌无效时静默成功（幂等）。
pub fn logout(conn: &mut Connection, token: &str, now: i64) -> R<()> {
    let Ok(ctx) = validate_session(conn, token, now) else {
        return Ok(());
    };
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(dberr)?;
    tx.execute(
        "DELETE FROM session WHERE token_hash = ?1",
        params![token_hash(token)],
    )
    .map_err(dberr)?;
    audit(
        &tx,
        now,
        Some(ctx.user.id),
        &ctx.user.username,
        "LOGOUT",
        json!({}),
    )?;
    tx.commit().map_err(dberr)
}

/// 修改自己的密码：校验旧密码 + 策略 → 更新 → 清除该用户全部旧会话并重建（§E2005）。
pub fn change_password(
    conn: &mut Connection,
    token: &str,
    old: &str,
    new: &str,
    now: i64,
) -> R<LoginOk> {
    let ctx = validate_session(conn, token, now)?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(dberr)?;
    let current_hash: String = tx
        .query_row(
            "SELECT password_hash FROM sys_user WHERE id = ?1",
            params![ctx.user.id],
            |r| r.get(0),
        )
        .map_err(dberr)?;
    // 旧密码错误与登录失败同样计数：防止拿着他人已登录的窗口暴力试密码
    let (failed_before, locked): (u32, Option<i64>) = tx
        .query_row(
            "SELECT failed_attempts, locked_until FROM sys_user WHERE id = ?1",
            params![ctx.user.id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(dberr)?;
    if let Some(left) = lock_remaining_ms(locked, now) {
        return Err(CoreError::with_msg(
            ErrorCode::AccountLocked,
            format!("账号已被临时锁定，请 {} 分钟后再试。", minutes_ceil(left)),
        ));
    }
    if !verify_password(old, &current_hash) {
        let (failed, locked_until) = on_login_failure(failed_before, now);
        tx.execute(
            "UPDATE sys_user SET failed_attempts = ?1, locked_until = ?2, updated_at = ?3 WHERE id = ?4",
            params![failed, locked_until, now, ctx.user.id],
        )
        .map_err(dberr)?;
        if locked_until.is_some() {
            audit(
                &tx,
                now,
                Some(ctx.user.id),
                &ctx.user.username,
                "ACCOUNT_LOCKED",
                json!({}),
            )?;
        }
        tx.commit().map_err(dberr)?;
        return Err(CoreError::new(if locked_until.is_some() {
            ErrorCode::AccountLocked
        } else {
            ErrorCode::BadCredentials
        }));
    }
    validate_policy(&tx, new)?;
    if old == new {
        return Err(CoreError::with_msg(
            ErrorCode::InvalidParam,
            "新密码不能与旧密码相同，请换一个新密码后重新提交。",
        ));
    }
    let new_hash = hash_password(new)?;
    tx.execute(
        "UPDATE sys_user SET password_hash = ?1, must_change_pwd = 0, updated_at = ?2, pwd_changed_at = ?2, failed_attempts = 0, locked_until = NULL WHERE id = ?3",
        params![new_hash, now, ctx.user.id],
    )
    .map_err(dberr)?;
    tx.execute(
        "DELETE FROM session WHERE user_id = ?1",
        params![ctx.user.id],
    )
    .map_err(dberr)?;
    let new_token = issue_session(&tx, ctx.user.id, &ctx.window_kind, now)?;
    audit(
        &tx,
        now,
        Some(ctx.user.id),
        &ctx.user.username,
        "PASSWORD_CHANGE",
        json!({}),
    )?;
    tx.commit().map_err(dberr)?;
    let mut ctx = ctx;
    ctx.user.must_change_pwd = false;
    Ok(LoginOk {
        token: new_token,
        ctx,
    })
}

/// 读取当前密码策略（设置项缺省取默认）。
fn policy(conn: &Connection) -> Policy {
    let get = |k: &str| crate::setting::get_one(conn, k).ok();
    Policy {
        min_len: get("security.pwd_min_length")
            .and_then(|v| v.as_u64())
            .unwrap_or(8) as usize,
        require_upper: get("security.pwd_require_upper")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        require_symbol: get("security.pwd_require_symbol")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
    }
}

fn validate_policy(conn: &Connection, password: &str) -> R<()> {
    validate_with(password, &policy(conn))
}

/// 密码有效期（天，0=不限）已过 → 登录后强制改密。
fn password_expired(conn: &Connection, user_id: i64, now: i64) -> bool {
    let days = crate::setting::get_one(conn, "security.pwd_expire_days")
        .ok()
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    if days <= 0 {
        return false;
    }
    conn.query_row(
        "SELECT COALESCE(pwd_changed_at, created_at) FROM sys_user WHERE id=?1",
        params![user_id],
        |r| r.get::<_, i64>(0),
    )
    .map(|t| now - t > days * 86_400_000)
    .unwrap_or(false)
}

/// 创建用户（内部使用；对外的 user_create 命令在 M2 接入并加权限守卫）。
pub fn create_user(
    tx: &Connection,
    username: &str,
    display_name: &str,
    password: &str,
    role_code: &str,
    must_change_pwd: bool,
    now: i64,
) -> R<i64> {
    validate_policy(tx, password)?;
    create_user_unchecked(
        tx,
        username,
        display_name,
        password,
        role_code,
        must_change_pwd,
        now,
    )
}

/// 同 `create_user`，但不套用可配置密码策略：只用于系统生成的随机初始密码（首登必须改密，改密时才按策略校验）。
pub(crate) fn create_user_unchecked(
    tx: &Connection,
    username: &str,
    display_name: &str,
    password: &str,
    role_code: &str,
    must_change_pwd: bool,
    now: i64,
) -> R<i64> {
    let role_id: i64 = tx
        .query_row(
            "SELECT id FROM role WHERE code = ?1",
            params![role_code],
            |r| r.get(0),
        )
        .optional()
        .map_err(dberr)?
        .ok_or_else(|| CoreError::new(ErrorCode::NotFound))?;
    let hash = hash_password(password)?;
    tx.execute(
        "INSERT INTO sys_user(username, display_name, password_hash, role_id, status,
                              must_change_pwd, created_at, updated_at, pwd_changed_at)
         VALUES (?1, ?2, ?3, ?4, 1, ?5, ?6, ?6, ?6)",
        params![
            username,
            display_name,
            hash,
            role_id,
            must_change_pwd as i64,
            now
        ],
    )
    .map_err(|e| {
        // 用户名唯一冲突属于业务错误而非存储故障
        if matches!(
            e.sqlite_error_code(),
            Some(rusqlite::ErrorCode::ConstraintViolation)
        ) {
            CoreError::with_msg(
                ErrorCode::StateConflict,
                "该用户名已存在，请换一个用户名后重试。",
            )
        } else {
            dberr(e)
        }
    })?;
    Ok(tx.last_insert_rowid())
}

/// 高危操作二次确认：必须给出一个启用中的 `admin` 角色账号的密码。
///
/// 与登录共用失败计数与锁定规则，避免成为不限次数的口令试探入口；失败同样写审计。
pub fn verify_admin_password(
    conn: &mut Connection,
    username: &str,
    password: &str,
    now: i64,
) -> R<()> {
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(dberr)?;
    let outcome = verify_admin_in_tx(&tx, username, password, now)?;
    tx.commit().map_err(dberr)?;
    outcome
}

fn verify_admin_in_tx(tx: &Transaction<'_>, username: &str, password: &str, now: i64) -> R<R<()>> {
    let name = clip(username.trim());
    let reject = || {
        CoreError::with_msg(
            ErrorCode::BadCredentials,
            "管理员账号或密码不正确，请核对后重试；该操作必须由管理员确认。",
        )
    };
    let fail = |uid: Option<i64>, reason: &str| {
        audit(
            tx,
            now,
            uid,
            &name,
            "ADMIN_VERIFY_FAILED",
            json!({"reason": reason}),
        )
    };
    let Some(u) = find_user(tx, &name)? else {
        let _ = verify_password(password, dummy_hash());
        fail(None, "unknown_user")?;
        return Ok(Err(reject()));
    };
    if let Some(left) = lock_remaining_ms(u.locked_until, now) {
        fail(Some(u.id), "locked")?;
        return Ok(Err(CoreError::with_msg(
            ErrorCode::AccountLocked,
            format!(
                "该管理员账号已被临时锁定，请 {} 分钟后再试。",
                minutes_ceil(left)
            ),
        )));
    }
    if !verify_password(password, &u.password_hash) {
        let (failed, locked_until) = on_login_failure(u.failed_attempts, now);
        tx.execute(
            "UPDATE sys_user SET failed_attempts = ?1, locked_until = ?2, updated_at = ?3 WHERE id = ?4",
            params![failed, locked_until, now, u.id],
        )
        .map_err(dberr)?;
        fail(Some(u.id), "bad_password")?;
        if locked_until.is_some() {
            audit(tx, now, Some(u.id), &name, "ACCOUNT_LOCKED", json!({}))?;
            return Ok(Err(CoreError::new(ErrorCode::AccountLocked)));
        }
        return Ok(Err(reject()));
    }
    if u.status == 0 || u.role_code != "admin" {
        fail(Some(u.id), "not_admin")?;
        return Ok(Err(reject()));
    }
    tx.execute(
        "UPDATE sys_user SET failed_attempts = 0, locked_until = NULL WHERE id = ?1",
        params![u.id],
    )
    .map_err(dberr)?;
    Ok(Ok(()))
}

/// 首次运行：若没有任何用户，创建 `admin`（随机初始密码、首登强制改密）。
///
/// 防锁死：若库里**只有** `admin`、从未登录过且仍待强制改密（说明用户没来得及记下初始密码就退出了），
/// 则重新签发一个新的随机初始密码并作废其旧会话。
///
/// 返回初始密码——**调用方只能展示给操作者，不得写日志**。其他情况返回 `None`。
pub fn bootstrap_admin(conn: &mut Connection, now: i64) -> R<Option<String>> {
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(dberr)?;
    let n: i64 = tx
        .query_row("SELECT COUNT(*) FROM sys_user", [], |r| r.get(0))
        .map_err(dberr)?;
    if n == 0 {
        let pwd = generate_initial_password()?;
        let id = create_user(&tx, "admin", "超级管理员", &pwd, "admin", true, now)?;
        audit(
            &tx,
            now,
            Some(id),
            "system",
            "USER_CREATE",
            json!({"username": "admin", "bootstrap": true}),
        )?;
        tx.commit().map_err(dberr)?;
        return Ok(Some(pwd));
    }
    let reissue_id: Option<i64> = tx
        .query_row(
            "SELECT id FROM sys_user WHERE username = 'admin' AND last_login_at IS NULL AND must_change_pwd = 1",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(dberr)?;
    match reissue_id {
        Some(id) if n == 1 => {
            let pwd = generate_initial_password()?;
            tx.execute(
                "UPDATE sys_user SET password_hash = ?1, failed_attempts = 0, locked_until = NULL, updated_at = ?2, pwd_changed_at = ?2 WHERE id = ?3",
                params![hash_password(&pwd)?, now, id],
            )
            .map_err(dberr)?;
            tx.execute("DELETE FROM session WHERE user_id = ?1", params![id])
                .map_err(dberr)?;
            audit(
                &tx,
                now,
                Some(id),
                "system",
                "USER_UPDATE",
                json!({"username": "admin", "bootstrap_reissue": true}),
            )?;
            tx.commit().map_err(dberr)?;
            Ok(Some(pwd))
        }
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::verify_all;
    use crate::open_in_memory_migrated;

    const T0: i64 = 1_000_000;

    fn setup() -> (Connection, String) {
        let mut c = open_in_memory_migrated().unwrap();
        let pwd = bootstrap_admin(&mut c, T0).unwrap().unwrap();
        (c, pwd)
    }

    fn req<'a>(u: &'a str, p: &'a str) -> LoginReq<'a> {
        LoginReq {
            username: u,
            password: p,
            window_kind: "admin",
        }
    }

    fn count(c: &Connection, action: &str) -> i64 {
        c.query_row(
            "SELECT COUNT(*) FROM audit_log WHERE action = ?1",
            [action],
            |r| r.get(0),
        )
        .unwrap()
    }

    #[test]
    fn bootstrap_creates_admin_once_with_forced_password_change() {
        let (mut c, pwd) = setup();
        let ok = login(&mut c, &req("admin", &pwd), T0 + 1).unwrap();
        assert_eq!(
            bootstrap_admin(&mut c, T0 + 2).unwrap(),
            None,
            "登录过的账号不得重复签发/创建"
        );
        assert!(ok.ctx.user.must_change_pwd);
        assert_eq!(ok.ctx.user.role_code, "admin");
        assert_eq!(ok.ctx.permissions.len(), 53);
        // 初始密码不以明文入库/入审计
        let leaked: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM audit_log WHERE detail LIKE ?1",
                [format!("%{pwd}%")],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(leaked, 0);
    }

    #[test]
    fn never_logged_in_admin_gets_new_initial_password_on_restart() {
        let (mut c, old_pwd) = setup();
        let new_pwd = bootstrap_admin(&mut c, T0 + 10)
            .unwrap()
            .expect("应重新签发");
        assert_ne!(new_pwd, old_pwd);
        assert_eq!(
            login(&mut c, &req("admin", &old_pwd), T0 + 11)
                .unwrap_err()
                .code,
            ErrorCode::BadCredentials
        );
        assert!(login(&mut c, &req("admin", &new_pwd), T0 + 12).is_ok());
        let admins: i64 = c
            .query_row("SELECT COUNT(*) FROM sys_user", [], |r| r.get(0))
            .unwrap();
        assert_eq!(admins, 1, "只重置密码，不新增用户");
    }

    #[test]
    fn no_reissue_when_other_users_exist() {
        let (mut c, _) = setup();
        create_user(&c, "op", "操作员", "Passw0rd123", "operator", false, T0).unwrap();
        assert_eq!(bootstrap_admin(&mut c, T0 + 1).unwrap(), None);
    }

    #[test]
    fn login_success_and_session_validation() {
        let (mut c, pwd) = setup();
        let ok = login(&mut c, &req("admin", &pwd), T0).unwrap();
        let ctx = validate_session(&c, &ok.token, T0 + 1000).unwrap();
        assert_eq!(ctx.user.username, "admin");
        // 库里只有哈希
        let stored: String = c
            .query_row("SELECT token_hash FROM session", [], |r| r.get(0))
            .unwrap();
        assert_ne!(stored, ok.token);
        assert_eq!(count(&c, "LOGIN"), 1);
    }

    #[test]
    fn bad_credentials_do_not_reveal_which_part_is_wrong() {
        let (mut c, pwd) = setup();
        let wrong_pwd = login(&mut c, &req("admin", "Wrong-pass1"), T0).unwrap_err();
        let wrong_user = login(&mut c, &req("nobody", &pwd), T0).unwrap_err();
        assert_eq!(wrong_pwd.code, ErrorCode::BadCredentials);
        assert_eq!(wrong_user.code, ErrorCode::BadCredentials);
        assert_eq!(wrong_pwd.msg, wrong_user.msg);
    }

    #[test]
    fn five_failures_lock_for_ten_minutes_then_unlock() {
        let (mut c, pwd) = setup();
        for i in 1..=4 {
            let e = login(&mut c, &req("admin", "Wrong-pass1"), T0 + i).unwrap_err();
            assert_eq!(e.code, ErrorCode::BadCredentials);
        }
        let fifth = login(&mut c, &req("admin", "Wrong-pass1"), T0 + 5).unwrap_err();
        assert_eq!(fifth.code, ErrorCode::AccountLocked);
        assert_eq!(count(&c, "ACCOUNT_LOCKED"), 1);

        // 锁定期间即使密码正确也被拒绝，并提示剩余分钟数
        let during = login(&mut c, &req("admin", &pwd), T0 + 60_000).unwrap_err();
        assert_eq!(during.code, ErrorCode::AccountLocked);
        assert!(
            during.msg.contains("10 分钟") || during.msg.contains("9 分钟"),
            "{}",
            during.msg
        );

        // 10 分钟后可登录，失败计数已清零
        let ok = login(&mut c, &req("admin", &pwd), T0 + 5 + 600_000).unwrap();
        assert_eq!(ok.ctx.user.username, "admin");
        let failed: i64 = c
            .query_row(
                "SELECT failed_attempts FROM sys_user WHERE username='admin'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(failed, 0);
    }

    #[test]
    fn failure_counter_persists_across_calls_even_though_login_errs() {
        // 回归：业务失败也必须 COMMIT，否则计数永远不累加、锁定形同虚设
        let (mut c, _) = setup();
        login(&mut c, &req("admin", "Wrong-pass1"), T0).unwrap_err();
        let failed: i64 = c
            .query_row(
                "SELECT failed_attempts FROM sys_user WHERE username='admin'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(failed, 1);
        assert_eq!(count(&c, "LOGIN_FAILED"), 1);
    }

    #[test]
    fn disabled_account_is_revealed_only_after_correct_password() {
        let (mut c, pwd) = setup();
        c.execute("UPDATE sys_user SET status = 0 WHERE username='admin'", [])
            .unwrap();
        let wrong = login(&mut c, &req("admin", "Wrong-pass1"), T0).unwrap_err();
        assert_eq!(wrong.code, ErrorCode::BadCredentials);
        let right = login(&mut c, &req("admin", &pwd), T0).unwrap_err();
        assert_eq!(right.code, ErrorCode::AccountDisabled);
    }

    #[test]
    fn session_expires_after_ttl_and_unknown_token_is_rejected() {
        let (mut c, pwd) = setup();
        let ok = login(&mut c, &req("admin", &pwd), T0).unwrap();
        assert!(validate_session(&c, &ok.token, T0 + SESSION_TTL_MS - 1).is_ok());
        let e = validate_session(&c, &ok.token, T0 + SESSION_TTL_MS).unwrap_err();
        assert_eq!(e.code, ErrorCode::SessionExpired);
        assert_eq!(
            validate_session(&c, "deadbeef", T0).unwrap_err().code,
            ErrorCode::SessionExpired
        );
    }

    #[test]
    fn disabling_user_kills_existing_sessions() {
        let (mut c, pwd) = setup();
        let ok = login(&mut c, &req("admin", &pwd), T0).unwrap();
        c.execute("UPDATE sys_user SET status = 0", []).unwrap();
        assert_eq!(
            validate_session(&c, &ok.token, T0).unwrap_err().code,
            ErrorCode::SessionExpired
        );
    }

    #[test]
    fn logout_removes_session_is_idempotent_and_audited() {
        let (mut c, pwd) = setup();
        let ok = login(&mut c, &req("admin", &pwd), T0).unwrap();
        logout(&mut c, &ok.token, T0 + 1).unwrap();
        assert!(validate_session(&c, &ok.token, T0 + 2).is_err());
        logout(&mut c, &ok.token, T0 + 3).unwrap();
        assert_eq!(count(&c, "LOGOUT"), 1);
    }

    #[test]
    fn change_password_rebuilds_session_and_clears_forced_flag() {
        let (mut c, pwd) = setup();
        let first = login(&mut c, &req("admin", &pwd), T0).unwrap();
        let other = login(&mut c, &req("admin", &pwd), T0 + 1).unwrap(); // 另一窗口
        let new = change_password(&mut c, &first.token, &pwd, "NewPassw0rd9", T0 + 2).unwrap();
        assert!(!new.ctx.user.must_change_pwd);
        // 旧会话（含另一窗口）全部失效，新令牌可用
        assert!(validate_session(&c, &first.token, T0 + 3).is_err());
        assert!(validate_session(&c, &other.token, T0 + 3).is_err());
        assert!(validate_session(&c, &new.token, T0 + 3).is_ok());
        // 旧密码失效，新密码可登录且不再强制改密
        assert!(login(&mut c, &req("admin", &pwd), T0 + 4).is_err());
        let again = login(&mut c, &req("admin", "NewPassw0rd9"), T0 + 5).unwrap();
        assert!(!again.ctx.user.must_change_pwd);
        assert_eq!(count(&c, "PASSWORD_CHANGE"), 1);
    }

    #[test]
    fn change_password_rejects_wrong_old_weak_new_and_same() {
        let (mut c, pwd) = setup();
        let ok = login(&mut c, &req("admin", &pwd), T0).unwrap();
        assert_eq!(
            change_password(&mut c, &ok.token, "bad-old-1A", "NewPassw0rd9", T0)
                .unwrap_err()
                .code,
            ErrorCode::BadCredentials
        );
        assert_eq!(
            change_password(&mut c, &ok.token, &pwd, "weak", T0)
                .unwrap_err()
                .code,
            ErrorCode::InvalidParam
        );
        assert_eq!(
            change_password(&mut c, &ok.token, &pwd, &pwd, T0)
                .unwrap_err()
                .code,
            ErrorCode::InvalidParam
        );
        // 失败的改密不应使会话失效
        assert!(validate_session(&c, &ok.token, T0).is_ok());
    }

    #[test]
    fn wrong_old_password_counts_toward_lockout() {
        let (mut c, pwd) = setup();
        let ok = login(&mut c, &req("admin", &pwd), T0).unwrap();
        let mut last = ErrorCode::BadCredentials;
        for _ in 0..5 {
            last = change_password(&mut c, &ok.token, "bad-old-1A", "NewPassw0rd9", T0)
                .unwrap_err()
                .code;
        }
        assert_eq!(last, ErrorCode::AccountLocked);
        // 锁定期内即使旧密码正确也不行
        assert_eq!(
            change_password(&mut c, &ok.token, &pwd, "NewPassw0rd9", T0 + 1)
                .unwrap_err()
                .code,
            ErrorCode::AccountLocked
        );
        assert!(verify_all(&c).unwrap().ok());
    }

    #[test]
    fn duplicate_username_is_a_business_error() {
        let (c, _) = setup();
        let e = create_user(&c, "admin", "x", "Passw0rd123", "operator", false, T0).unwrap_err();
        assert_eq!(e.code, ErrorCode::StateConflict);
        let e = create_user(&c, "u2", "x", "Passw0rd123", "no-such-role", false, T0).unwrap_err();
        assert_eq!(e.code, ErrorCode::NotFound);
    }

    #[test]
    fn all_auth_activity_keeps_audit_chain_intact() {
        let (mut c, pwd) = setup();
        login(&mut c, &req("admin", "Wrong-pass1"), T0).unwrap_err();
        let ok = login(&mut c, &req("admin", &pwd), T0 + 1).unwrap();
        change_password(&mut c, &ok.token, &pwd, "NewPassw0rd9", T0 + 2).unwrap();
        let rep = verify_all(&c).unwrap();
        assert!(rep.ok());
        assert!(rep.checked >= 4);
    }
}
