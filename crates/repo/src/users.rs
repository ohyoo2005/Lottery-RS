//! 用户与角色管理（设计文档 §10.2-K：user_* / role_*）。
//!
//! 安全约束：
//! - 内置角色（`is_system=1`）不可改权限、不可删除；
//! - 授予权限时，操作人自己必须拥有该权限（防止提权），内置 admin 拥有全部；
//! - 不能停用/降级自己，系统必须始终至少保留一个启用的超级管理员（避免把自己锁在门外）；
//! - 重置密码由系统生成随机初始密码，仅返回一次，目标账号下次登录强制改密；
//! - 审计不记录密码。

use crate::common::{audit_tx, begin, dberr, Actor, R};
use lottery_core::password::{generate_initial_password, hash_password};
use lottery_core::permission::{has_permission, is_valid_permission};
use lottery_core::{CoreError, ErrorCode};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::json;

fn conflict(msg: &str) -> CoreError {
    CoreError::with_msg(ErrorCode::StateConflict, msg)
}

fn invalid(msg: &str) -> CoreError {
    CoreError::with_msg(ErrorCode::InvalidParam, msg)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UserView {
    pub id: i64,
    pub username: String,
    pub display_name: String,
    pub role_code: String,
    pub role_name: String,
    pub status: i64,
    pub must_change_pwd: bool,
    pub last_login_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleView {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub permissions: Vec<String>,
    pub remark: String,
    pub is_system: bool,
    pub user_count: i64,
}

pub fn user_list(conn: &Connection) -> R<Vec<UserView>> {
    let mut st = conn
        .prepare(
            "SELECT u.id, u.username, u.display_name, r.code, r.name, u.status, u.must_change_pwd, u.last_login_at
             FROM sys_user u JOIN role r ON r.id=u.role_id ORDER BY u.id",
        )
        .map_err(dberr)?;
    let rows = st
        .query_map([], |r| {
            Ok(UserView {
                id: r.get(0)?,
                username: r.get(1)?,
                display_name: r.get(2)?,
                role_code: r.get(3)?,
                role_name: r.get(4)?,
                status: r.get(5)?,
                must_change_pwd: r.get::<_, i64>(6)? != 0,
                last_login_at: r.get(7)?,
            })
        })
        .map_err(dberr)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(dberr)?;
    Ok(rows)
}

pub fn role_list(conn: &Connection) -> R<Vec<RoleView>> {
    let mut st = conn
        .prepare(
            "SELECT r.id, r.code, r.name, r.permissions, r.remark, r.is_system,
                    (SELECT COUNT(*) FROM sys_user u WHERE u.role_id=r.id)
             FROM role r ORDER BY r.is_system DESC, r.id",
        )
        .map_err(dberr)?;
    let rows = st
        .query_map([], |r| {
            let perms: String = r.get(3)?;
            Ok(RoleView {
                id: r.get(0)?,
                code: r.get(1)?,
                name: r.get(2)?,
                permissions: serde_json::from_str(&perms).unwrap_or_default(),
                remark: r.get(4)?,
                is_system: r.get::<_, i64>(5)? != 0,
                user_count: r.get(6)?,
            })
        })
        .map_err(dberr)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(dberr)?;
    Ok(rows)
}

/// 至少保留一个启用的 admin：`exclude_user` 为即将被停用/降级的账号。
fn ensure_other_admin(tx: &Connection, exclude_user: i64) -> R<()> {
    let n: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM sys_user u JOIN role r ON r.id=u.role_id
             WHERE r.code='admin' AND u.status=1 AND u.id<>?1",
            params![exclude_user],
            |r| r.get(0),
        )
        .map_err(dberr)?;
    if n == 0 {
        return Err(conflict(
            "系统必须至少保留一个启用的超级管理员，请先指定另一位管理员后再操作。",
        ));
    }
    Ok(())
}

fn role_id(tx: &Connection, code: &str) -> R<(i64, String)> {
    tx.query_row(
        "SELECT id, permissions FROM role WHERE code=?1",
        params![code],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()
    .map_err(dberr)?
    .ok_or_else(|| CoreError::with_msg(ErrorCode::NotFound, "角色不存在，请刷新列表后重试。"))
}

/// 操作人必须拥有目标角色的全部权限（admin 角色拥有全部）。
fn ensure_can_grant(actor_perms: &[String], role_perms_json: &str) -> R<()> {
    let target: Vec<String> = serde_json::from_str(role_perms_json).unwrap_or_default();
    for p in &target {
        if !has_permission(actor_perms, p) {
            return Err(CoreError::with_msg(
                ErrorCode::PermissionDenied,
                "不能授予您自己没有的权限，请联系超级管理员处理。",
            ));
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserCreate {
    pub username: String,
    pub display_name: String,
    pub role_code: String,
}

/// 创建用户：系统生成随机初始密码（返回一次），首次登录强制改密。
pub fn user_create(
    conn: &mut Connection,
    who: Actor<'_>,
    actor_perms: &[String],
    req: &UserCreate,
    now: i64,
) -> R<(i64, String)> {
    let username = req.username.trim();
    if username.chars().count() < 3
        || username.chars().count() > 32
        || !username
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err(invalid("账号为 3–32 位字母、数字或下划线，请修改后重试。"));
    }
    if req.display_name.trim().is_empty()
        || req.display_name.chars().count() > 40
        || lottery_core::roster::has_forbidden_chars(&req.display_name)
    {
        return Err(invalid("请填写 1–40 字的姓名。"));
    }
    let tx = begin(conn)?;
    let (_, perms) = role_id(&tx, &req.role_code)?;
    ensure_can_grant(actor_perms, &perms)?;
    let pwd = generate_initial_password()?;
    let id = crate::auth::create_user_unchecked(
        &tx,
        username,
        req.display_name.trim(),
        &pwd,
        &req.role_code,
        true,
        now,
    )?;
    audit_tx(
        &tx,
        now,
        who,
        "USER_CREATE",
        "user",
        &id.to_string(),
        json!({"username": username, "role": req.role_code}),
    )?;
    tx.commit().map_err(dberr)?;
    Ok((id, pwd))
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserUpdate {
    pub id: i64,
    pub display_name: String,
    pub role_code: String,
    pub status: i64,
}

/// 修改用户（姓名/角色/启停）。停用或角色变更会使其现有会话失效。
pub fn user_update(
    conn: &mut Connection,
    who: Actor<'_>,
    actor_perms: &[String],
    req: &UserUpdate,
    now: i64,
) -> R<()> {
    if !matches!(req.status, 0 | 1) {
        return Err(invalid("状态只能是启用或停用。"));
    }
    if req.display_name.trim().is_empty()
        || req.display_name.chars().count() > 40
        || lottery_core::roster::has_forbidden_chars(&req.display_name)
    {
        return Err(invalid("请填写 1–40 字的姓名。"));
    }
    let tx = begin(conn)?;
    let cur: (String, i64) = tx
        .query_row(
            "SELECT r.code, u.status FROM sys_user u JOIN role r ON r.id=u.role_id WHERE u.id=?1",
            params![req.id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(dberr)?
        .ok_or_else(|| {
            CoreError::with_msg(ErrorCode::NotFound, "用户不存在，请刷新列表后重试。")
        })?;
    let (rid, perms) = role_id(&tx, &req.role_code)?;
    let demoting = cur.0 == "admin" && (req.role_code != "admin" || req.status == 0);
    if req.id == who.id && (req.status == 0 || req.role_code != cur.0) {
        return Err(conflict("不能停用或更改自己的角色，请让另一位管理员操作。"));
    }
    if demoting {
        ensure_other_admin(&tx, req.id)?;
    }
    if req.role_code != cur.0 {
        ensure_can_grant(actor_perms, &perms)?;
    }
    tx.execute(
        "UPDATE sys_user SET display_name=?1, role_id=?2, status=?3, updated_at=?4 WHERE id=?5",
        params![req.display_name.trim(), rid, req.status, now, req.id],
    )
    .map_err(dberr)?;
    if req.status == 0 || req.role_code != cur.0 {
        tx.execute("DELETE FROM session WHERE user_id=?1", params![req.id])
            .map_err(dberr)?;
    }
    audit_tx(
        &tx,
        now,
        who,
        "USER_UPDATE",
        "user",
        &req.id.to_string(),
        json!({"role": req.role_code, "status": req.status}),
    )?;
    tx.commit().map_err(dberr)?;
    Ok(())
}

/// 重置密码：生成新的随机初始密码（返回一次），清除锁定与会话，强制改密。
pub fn user_reset_password(conn: &mut Connection, who: Actor<'_>, id: i64, now: i64) -> R<String> {
    let tx = begin(conn)?;
    let exists: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM sys_user WHERE id=?1",
            params![id],
            |r| r.get(0),
        )
        .map_err(dberr)?;
    if exists == 0 {
        return Err(CoreError::with_msg(
            ErrorCode::NotFound,
            "用户不存在，请刷新列表后重试。",
        ));
    }
    let pwd = generate_initial_password()?;
    tx.execute(
        "UPDATE sys_user SET password_hash=?1, must_change_pwd=1, failed_attempts=0, locked_until=NULL,
         updated_at=?2, pwd_changed_at=?2 WHERE id=?3",
        params![hash_password(&pwd)?, now, id],
    )
    .map_err(dberr)?;
    tx.execute("DELETE FROM session WHERE user_id=?1", params![id])
        .map_err(dberr)?;
    audit_tx(
        &tx,
        now,
        who,
        "USER_RESET_PWD",
        "user",
        &id.to_string(),
        json!({}),
    )?;
    tx.commit().map_err(dberr)?;
    Ok(pwd)
}

/// 删除用户：仅当该账号从未登录且没有任何关联审计时才物理删除，否则请停用（保留审计可追溯）。
pub fn user_delete(conn: &mut Connection, who: Actor<'_>, id: i64, now: i64) -> R<()> {
    if id == who.id {
        return Err(conflict("不能删除自己的账号。"));
    }
    let tx = begin(conn)?;
    let row: Option<(String, String)> = tx
        .query_row(
            "SELECT u.username, r.code FROM sys_user u JOIN role r ON r.id=u.role_id WHERE u.id=?1",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(dberr)?;
    let (name, code) = row.ok_or_else(|| {
        CoreError::with_msg(ErrorCode::NotFound, "用户不存在，请刷新列表后重试。")
    })?;
    if code == "admin" {
        ensure_other_admin(&tx, id)?;
    }
    let used: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM audit_log WHERE user_id=?1",
            params![id],
            |r| r.get(0),
        )
        .map_err(dberr)?;
    if used > 0 {
        return Err(conflict(
            "该账号已有操作记录，为保证审计可追溯不能删除，请改为“停用”。",
        ));
    }
    tx.execute("DELETE FROM session WHERE user_id=?1", params![id])
        .map_err(dberr)?;
    tx.execute("DELETE FROM sys_user WHERE id=?1", params![id])
        .map_err(dberr)?;
    audit_tx(
        &tx,
        now,
        who,
        "USER_DELETE",
        "user",
        &id.to_string(),
        json!({"username": name}),
    )?;
    tx.commit().map_err(dberr)?;
    Ok(())
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleUpsert {
    pub id: Option<i64>,
    pub code: String,
    pub name: String,
    pub permissions: Vec<String>,
    #[serde(default)]
    pub remark: String,
}

/// 新建/修改自定义角色（内置角色不可改）。权限只能是合法码，且不超过操作人自身权限。
pub fn role_upsert(
    conn: &mut Connection,
    who: Actor<'_>,
    actor_perms: &[String],
    req: &RoleUpsert,
    now: i64,
) -> R<i64> {
    let code = req.code.trim();
    if code.is_empty()
        || code.chars().count() > 32
        || !code
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    {
        return Err(invalid("角色编码为 1–32 位小写字母、数字或下划线。"));
    }
    if req.name.trim().is_empty()
        || req.name.chars().count() > 40
        || lottery_core::roster::has_forbidden_chars(&req.name)
    {
        return Err(invalid("请填写 1–40 字的角色名称。"));
    }
    let mut perms: Vec<String> = Vec::new();
    for p in &req.permissions {
        if !is_valid_permission(p) {
            return Err(invalid("包含不存在的权限，请刷新页面后重试。"));
        }
        if !perms.contains(p) {
            perms.push(p.clone());
        }
        if !has_permission(actor_perms, p) {
            return Err(CoreError::with_msg(
                ErrorCode::PermissionDenied,
                "不能授予您自己没有的权限，请联系超级管理员处理。",
            ));
        }
    }
    let tx = begin(conn)?;
    let pjson = serde_json::to_string(&perms).unwrap_or_else(|_| "[]".into());
    let id = match req.id {
        Some(id) => {
            let sys: Option<i64> = tx
                .query_row("SELECT is_system FROM role WHERE id=?1", params![id], |r| {
                    r.get(0)
                })
                .optional()
                .map_err(dberr)?;
            match sys {
                None => {
                    return Err(CoreError::with_msg(
                        ErrorCode::NotFound,
                        "角色不存在，请刷新列表后重试。",
                    ))
                }
                Some(1) => return Err(conflict("内置角色不能修改，请新建自定义角色。")),
                _ => {}
            }
            tx.execute(
                "UPDATE role SET name=?1, permissions=?2, remark=?3 WHERE id=?4",
                params![req.name.trim(), pjson, req.remark, id],
            )
            .map_err(dberr)?;
            // 权限变化后，持有该角色的用户会话需重新登录以生效
            tx.execute(
                "DELETE FROM session WHERE user_id IN (SELECT id FROM sys_user WHERE role_id=?1)",
                params![id],
            )
            .map_err(dberr)?;
            id
        }
        None => {
            let dup: i64 = tx
                .query_row(
                    "SELECT COUNT(*) FROM role WHERE code=?1",
                    params![code],
                    |r| r.get(0),
                )
                .map_err(dberr)?;
            if dup > 0 {
                return Err(conflict("角色编码已存在，请换一个编码。"));
            }
            tx.execute(
                "INSERT INTO role(code, name, permissions, remark, is_system) VALUES (?1,?2,?3,?4,0)",
                params![code, req.name.trim(), pjson, req.remark],
            )
            .map_err(dberr)?;
            tx.last_insert_rowid()
        }
    };
    audit_tx(
        &tx,
        now,
        who,
        "ROLE_UPSERT",
        "role",
        &id.to_string(),
        json!({"code": code, "permissionCount": perms.len()}),
    )?;
    tx.commit().map_err(dberr)?;
    Ok(id)
}

/// 删除自定义角色：仍有用户使用时拒绝。
pub fn role_delete(conn: &mut Connection, who: Actor<'_>, id: i64, now: i64) -> R<()> {
    let tx = begin(conn)?;
    let row: Option<(i64, String)> = tx
        .query_row(
            "SELECT is_system, code FROM role WHERE id=?1",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(dberr)?;
    let (sys, code) = row.ok_or_else(|| {
        CoreError::with_msg(ErrorCode::NotFound, "角色不存在，请刷新列表后重试。")
    })?;
    if sys == 1 {
        return Err(conflict("内置角色不能删除。"));
    }
    let n: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM sys_user WHERE role_id=?1",
            params![id],
            |r| r.get(0),
        )
        .map_err(dberr)?;
    if n > 0 {
        return Err(conflict("仍有用户使用该角色，请先为他们更换角色后再删除。"));
    }
    tx.execute("DELETE FROM role WHERE id=?1", params![id])
        .map_err(dberr)?;
    audit_tx(
        &tx,
        now,
        who,
        "ROLE_DELETE",
        "role",
        &id.to_string(),
        json!({"code": code}),
    )?;
    tx.commit().map_err(dberr)?;
    Ok(())
}

#[cfg(test)]
mod tests;
