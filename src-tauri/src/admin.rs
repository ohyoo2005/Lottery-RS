//! 用户与角色管理命令转发（只转发，不含业务逻辑）。

use lottery_ipc::admin_cmds as a;
use lottery_ipc::admin_cmds::CredDto;
use lottery_ipc::{ApiResponse, AppState};
use lottery_repo::users::{RoleUpsert, RoleView, UserCreate, UserUpdate, UserView};
use tauri::State;

use super::now_ms;

#[tauri::command]
pub fn user_list(state: State<'_, AppState>, token: String) -> ApiResponse<Vec<UserView>> {
    a::user_list(&state, &token, now_ms())
}

#[tauri::command]
pub fn role_list(state: State<'_, AppState>, token: String) -> ApiResponse<Vec<RoleView>> {
    a::role_list(&state, &token, now_ms())
}

#[tauri::command]
pub fn user_create(
    state: State<'_, AppState>,
    token: String,
    req: UserCreate,
) -> ApiResponse<CredDto> {
    a::user_create(&state, &token, req, now_ms())
}

#[tauri::command]
pub fn user_update(state: State<'_, AppState>, token: String, req: UserUpdate) -> ApiResponse<()> {
    a::user_update(&state, &token, req, now_ms())
}

#[tauri::command]
pub fn user_reset_password(
    state: State<'_, AppState>,
    token: String,
    id: i64,
) -> ApiResponse<CredDto> {
    a::user_reset_password(&state, &token, id, now_ms())
}

#[tauri::command]
pub fn user_delete(state: State<'_, AppState>, token: String, id: i64) -> ApiResponse<()> {
    a::user_delete(&state, &token, id, now_ms())
}

#[tauri::command]
pub fn role_upsert(state: State<'_, AppState>, token: String, req: RoleUpsert) -> ApiResponse<i64> {
    a::role_upsert(&state, &token, req, now_ms())
}

#[tauri::command]
pub fn role_delete(state: State<'_, AppState>, token: String, id: i64) -> ApiResponse<()> {
    a::role_delete(&state, &token, id, now_ms())
}
