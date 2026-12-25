//! 大屏素材与故障定位命令的 Tauri 转发层（只转发，不含业务逻辑）。

use lottery_ipc::media_cmds::{self as m, StageAssets};
use lottery_ipc::prep_cmds::FileDto;
use lottery_ipc::{diag, ApiResponse, AppState};
use tauri::{AppHandle, Emitter, State};

use super::now_ms;

#[tauri::command]
pub fn stage_assets_get(state: State<'_, AppState>) -> ApiResponse<StageAssets> {
    m::stage_assets_get(&state)
}

#[tauri::command]
pub fn stage_view_set(
    app: AppHandle,
    state: State<'_, AppState>,
    token: String,
    show_round_info: bool,
    show_remaining: bool,
) -> ApiResponse<()> {
    let res = m::stage_view_set(&state, &token, show_round_info, show_remaining, now_ms());
    if res.is_ok() {
        let _ = app.emit("display://assets", ());
    }
    res
}

#[tauri::command]
pub fn media_set(
    app: AppHandle,
    state: State<'_, AppState>,
    token: String,
    kind: String,
    data_base64: String,
) -> ApiResponse<()> {
    let res = m::media_set(&state, &token, &kind, &data_base64, now_ms());
    if res.is_ok() {
        let _ = app.emit("display://assets", ());
    }
    res
}

#[tauri::command]
pub fn media_remove(
    app: AppHandle,
    state: State<'_, AppState>,
    token: String,
    kind: String,
) -> ApiResponse<()> {
    let res = m::media_remove(&state, &token, &kind, now_ms());
    if res.is_ok() {
        let _ = app.emit("display://assets", ());
    }
    res
}

#[tauri::command]
pub fn client_log(
    source: String,
    incident: String,
    cmd: String,
    code: String,
    message: String,
) -> ApiResponse<()> {
    diag::client_log(&source, &incident, &cmd, &code, &message, now_ms())
}

#[tauri::command]
pub fn diag_export(state: State<'_, AppState>, token: String) -> ApiResponse<FileDto> {
    diag::diag_export(&state, &token, now_ms())
}
