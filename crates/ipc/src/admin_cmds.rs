//! 用户与角色管理命令（设计文档 §10.2-K）。只做守卫与转发；初始/重置密码只在响应里返回一次。

use crate::auth_cmds::AppState;
use crate::envelope::ApiResponse;
use crate::guard::{authorize, lock_db, run, Access};
use lottery_repo::common::Actor;
use lottery_repo::users::{self, RoleUpsert, RoleView, UserCreate, UserUpdate, UserView};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CredDto {
    pub id: i64,
    /// 一次性初始密码：只显示这一次，请当面交给本人，勿通过聊天工具转发。
    pub initial_password: String,
}

pub fn user_list(s: &AppState, token: &str, now: i64) -> ApiResponse<Vec<UserView>> {
    run(|| {
        let conn = lock_db(&s.db)?;
        authorize(&conn, token, Access::Perm("user:manage"), now)?;
        users::user_list(&conn)
    })
}

pub fn role_list(s: &AppState, token: &str, now: i64) -> ApiResponse<Vec<RoleView>> {
    run(|| {
        let conn = lock_db(&s.db)?;
        authorize(&conn, token, Access::Perm("role:view"), now)?;
        users::role_list(&conn)
    })
}

pub fn user_create(s: &AppState, token: &str, req: UserCreate, now: i64) -> ApiResponse<CredDto> {
    run(|| {
        let mut conn = lock_db(&s.db)?;
        let ctx = authorize(&conn, token, Access::Perm("user:create"), now)?;
        let who = Actor {
            id: ctx.user.id,
            username: &ctx.user.username,
        };
        let (id, pwd) = users::user_create(&mut conn, who, &ctx.permissions, &req, now)?;
        Ok(CredDto {
            id,
            initial_password: pwd,
        })
    })
}

pub fn user_update(s: &AppState, token: &str, req: UserUpdate, now: i64) -> ApiResponse<()> {
    run(|| {
        let mut conn = lock_db(&s.db)?;
        let ctx = authorize(&conn, token, Access::Perm("user:edit"), now)?;
        let who = Actor {
            id: ctx.user.id,
            username: &ctx.user.username,
        };
        users::user_update(&mut conn, who, &ctx.permissions, &req, now)
    })
}

pub fn user_reset_password(s: &AppState, token: &str, id: i64, now: i64) -> ApiResponse<CredDto> {
    run(|| {
        let mut conn = lock_db(&s.db)?;
        let ctx = authorize(&conn, token, Access::Perm("user:reset"), now)?;
        let who = Actor {
            id: ctx.user.id,
            username: &ctx.user.username,
        };
        let pwd = users::user_reset_password(&mut conn, who, id, now)?;
        Ok(CredDto {
            id,
            initial_password: pwd,
        })
    })
}

pub fn user_delete(s: &AppState, token: &str, id: i64, now: i64) -> ApiResponse<()> {
    run(|| {
        let mut conn = lock_db(&s.db)?;
        let ctx = authorize(&conn, token, Access::Perm("user:delete"), now)?;
        let who = Actor {
            id: ctx.user.id,
            username: &ctx.user.username,
        };
        users::user_delete(&mut conn, who, id, now)
    })
}

pub fn role_upsert(s: &AppState, token: &str, req: RoleUpsert, now: i64) -> ApiResponse<i64> {
    run(|| {
        let mut conn = lock_db(&s.db)?;
        let ctx = authorize(&conn, token, Access::Perm("role:manage"), now)?;
        let who = Actor {
            id: ctx.user.id,
            username: &ctx.user.username,
        };
        users::role_upsert(&mut conn, who, &ctx.permissions, &req, now)
    })
}

pub fn role_delete(s: &AppState, token: &str, id: i64, now: i64) -> ApiResponse<()> {
    run(|| {
        let mut conn = lock_db(&s.db)?;
        let ctx = authorize(&conn, token, Access::Perm("role:manage"), now)?;
        let who = Actor {
            id: ctx.user.id,
            username: &ctx.user.username,
        };
        users::role_delete(&mut conn, who, id, now)
    })
}

#[cfg(test)]
mod tests;
