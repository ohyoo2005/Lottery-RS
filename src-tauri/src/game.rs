//! “抽奖品”与中奖榜单命令的 Tauri 转发层（只转发，不含业务逻辑）。

use lottery_ipc::round_cmds as r;
use lottery_ipc::{ApiResponse, AppState};
use lottery_repo::game::{Candidate, GameTurn, GameView, OpenReq};
use lottery_repo::round::HonorGroup;
use tauri::{AppHandle, Emitter, State};

use super::now_ms;

/// 盘面有变化时通知大屏与预览重新取数（载荷为空，数据走查询命令）。
fn changed(app: &AppHandle) {
    let _ = app.emit("draw://state", serde_json::Value::Null);
}

#[tauri::command]
pub fn game_open(
    app: AppHandle,
    state: State<'_, AppState>,
    token: String,
    req: OpenReq,
) -> ApiResponse<i64> {
    let res = r::game_open(&state, &token, req, now_ms());
    if res.is_ok() {
        changed(&app);
    }
    res
}

#[tauri::command]
pub fn game_latest(
    state: State<'_, AppState>,
    token: String,
    activity_id: i64,
) -> ApiResponse<Option<GameView>> {
    r::game_latest(&state, &token, activity_id, now_ms())
}

#[tauri::command]
pub fn game_candidates(
    state: State<'_, AppState>,
    token: String,
    id: i64,
    keyword: String,
) -> ApiResponse<Vec<Candidate>> {
    r::game_candidates(&state, &token, id, &keyword, now_ms())
}

#[tauri::command]
pub fn game_turn(
    app: AppHandle,
    state: State<'_, AppState>,
    token: String,
    id: i64,
    participant_id: i64,
) -> ApiResponse<GameTurn> {
    let res = r::game_turn(&state, &token, id, participant_id, now_ms());
    if res.is_ok() {
        changed(&app);
    }
    res
}

#[tauri::command]
pub fn game_close(
    app: AppHandle,
    state: State<'_, AppState>,
    token: String,
    id: i64,
) -> ApiResponse<()> {
    let res = r::game_close(&state, &token, id, now_ms());
    if res.is_ok() {
        changed(&app);
        if let Err(e) = lottery_ipc::ops_cmds::auto_backup_after_round(&state, now_ms()) {
            state.push_alert(&e.msg);
            let _ = app.emit(
                "system://degraded",
                serde_json::json!({"level": "error", "kind": "backup_failed", "msg": e.msg}),
            );
        }
    }
    res
}

#[tauri::command]
pub fn game_void(
    app: AppHandle,
    state: State<'_, AppState>,
    token: String,
    id: i64,
    reason: String,
) -> ApiResponse<()> {
    let res = r::game_void(&state, &token, id, reason, now_ms());
    if res.is_ok() {
        changed(&app);
    }
    res
}

#[tauri::command]
pub fn honor_roll(
    state: State<'_, AppState>,
    token: String,
    activity_id: i64,
) -> ApiResponse<Vec<HonorGroup>> {
    r::honor_roll(&state, &token, activity_id, now_ms())
}
