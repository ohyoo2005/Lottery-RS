//! M3 轮次/抽奖命令的 Tauri 转发层 + 事件广播 + 大屏窗口（只转发，不含业务逻辑）。
//!
//! 广播（§10.3）：状态类命令成功后发 `draw://state`；开奖成功后发 `draw://winners`。
//! 载荷只含 DTO（红线 T4），不含种子与手机号。

use lottery_ipc::round_cmds as r;
use lottery_ipc::{ApiResponse, AppState};
use lottery_repo::round::{
    DisplayState, DrawOutcome, EventView, FreezeResult, RoundView, UpsertReq, VerifyReport,
    WinnerView,
};
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};

use super::now_ms;

/// 命令成功后广播轮次状态（失败只忽略：广播不影响业务结果）。
fn emit_state(app: &AppHandle, state: &AppState, token: &str, id: i64) {
    if let Ok(v) = serde_json::to_value(r::round_get(state, token, id, now_ms())) {
        if v["ok"] == true {
            let _ = app.emit("draw://state", v["data"].clone());
        }
    }
}

macro_rules! simple {
    ($name:ident, $call:ident) => {
        #[tauri::command]
        pub fn $name(
            app: AppHandle,
            state: State<'_, AppState>,
            token: String,
            id: i64,
        ) -> ApiResponse<()> {
            let res = r::$call(&state, &token, id, now_ms());
            if res.is_ok() {
                emit_state(&app, &state, &token, id);
            }
            res
        }
    };
}

simple!(round_delete, round_delete);
simple!(round_unfreeze, round_unfreeze);
simple!(round_start, round_start);
simple!(round_finish, round_finish);

#[tauri::command]
pub fn history_activities(
    state: State<'_, AppState>,
    token: String,
) -> ApiResponse<Vec<r::ActivityRef>> {
    r::history_activities(&state, &token, now_ms())
}

#[tauri::command]
pub fn round_list(
    state: State<'_, AppState>,
    token: String,
    activity_id: i64,
) -> ApiResponse<Vec<RoundView>> {
    r::round_list(&state, &token, activity_id, now_ms())
}

#[tauri::command]
pub fn round_get(state: State<'_, AppState>, token: String, id: i64) -> ApiResponse<RoundView> {
    r::round_get(&state, &token, id, now_ms())
}

#[tauri::command]
pub fn round_upsert(
    app: AppHandle,
    state: State<'_, AppState>,
    token: String,
    req: UpsertReq,
) -> ApiResponse<i64> {
    let res = r::round_upsert(&state, &token, req, now_ms());
    if let Ok(v) = serde_json::to_value(&res) {
        if let Some(id) = v["data"].as_i64() {
            emit_state(&app, &state, &token, id);
        }
    }
    res
}

#[tauri::command]
pub fn round_freeze(
    app: AppHandle,
    state: State<'_, AppState>,
    token: String,
    id: i64,
) -> ApiResponse<FreezeResult> {
    let res = r::round_freeze(&state, &token, id, now_ms());
    if res.is_ok() {
        emit_state(&app, &state, &token, id);
    }
    res
}

#[tauri::command]
pub fn round_draw(
    app: AppHandle,
    state: State<'_, AppState>,
    token: String,
    id: i64,
) -> ApiResponse<DrawOutcome> {
    let res = r::round_draw(&state, &token, id, now_ms());
    if let Ok(v) = serde_json::to_value(&res) {
        if v["ok"] == true {
            // 事务已提交，才广播动画数据（红线 F2：结果先定，动画后演）
            let _ = app.emit("draw://winners", json!({"roundId": id, "winners": v["data"]["winners"], "final": v["data"]["quotaFull"]}));
            emit_state(&app, &state, &token, id);
        }
    }
    res
}

#[tauri::command]
pub fn round_void(
    app: AppHandle,
    state: State<'_, AppState>,
    token: String,
    id: i64,
    reason: String,
) -> ApiResponse<()> {
    let res = r::round_void(&state, &token, id, reason, now_ms());
    if res.is_ok() {
        emit_state(&app, &state, &token, id);
    }
    res
}

#[tauri::command]
pub fn round_redraw(
    app: AppHandle,
    state: State<'_, AppState>,
    token: String,
    base_round_id: i64,
    reason: String,
    batch_size: i64,
) -> ApiResponse<i64> {
    let res = r::round_redraw(&state, &token, base_round_id, reason, batch_size, now_ms());
    if let Ok(v) = serde_json::to_value(&res) {
        if let Some(id) = v["data"].as_i64() {
            emit_state(&app, &state, &token, id);
        }
    }
    res
}

#[tauri::command]
pub fn round_winners(
    state: State<'_, AppState>,
    token: String,
    id: i64,
) -> ApiResponse<Vec<WinnerView>> {
    r::round_winners(&state, &token, id, now_ms())
}

#[tauri::command]
pub fn round_unfinished(state: State<'_, AppState>, token: String) -> ApiResponse<Vec<RoundView>> {
    r::round_unfinished(&state, &token, now_ms())
}

#[tauri::command]
pub fn display_state_get(
    state: State<'_, AppState>,
    token: String,
    activity_id: i64,
) -> ApiResponse<DisplayState> {
    r::display_state_get(&state, &token, activity_id, now_ms())
}

#[tauri::command]
pub fn draw_event_list(
    state: State<'_, AppState>,
    token: String,
    round_id: i64,
) -> ApiResponse<Vec<EventView>> {
    r::draw_event_list(&state, &token, round_id, now_ms())
}

#[tauri::command]
pub fn fairness_verify(
    state: State<'_, AppState>,
    token: String,
    round_id: i64,
) -> ApiResponse<VerifyReport> {
    r::fairness_verify(&state, &token, round_id, now_ms())
}

/// 打开/聚焦大屏或预览窗口（§10.2-F）。失败返回 E6003，前端据此切“单窗口模式”（D8）。
/// 大屏窗口不持有令牌：数据由管理端窗口经 `display://cfg` 事件推送。
/// 大屏优先放到第二块屏幕，并以无标题栏全屏打开（窗口内按 Esc / F11 切换）。
/// 必须是 async：Windows 上在同步命令里创建窗口会死锁。
#[tauri::command]
pub async fn window_open(
    app: AppHandle,
    token: String,
    kind: String,
    activity_id: i64,
) -> ApiResponse<()> {
    let denied = r::require_control(&app.state::<AppState>(), &token, now_ms());
    if !denied.is_ok() {
        return denied;
    }
    let (label, title) = match kind.as_str() {
        "display" => ("display", "Lottery-RS 大屏"),
        "preview" => ("preview", "Lottery-RS 预览"),
        _ => {
            return ApiResponse::err(&lottery_core::CoreError::with_msg(
                lottery_core::ErrorCode::InvalidParam,
                "窗口类型只能是 大屏 或 预览。",
            ))
        }
    };
    if let Some(w) = app.get_webview_window(label) {
        let _ = w.unminimize();
        let _ = w.set_focus();
        return ApiResponse::ok(());
    }
    let url = WebviewUrl::App(format!("index.html#/{label}?activity={activity_id}").into());
    let built = WebviewWindowBuilder::new(&app, label, url)
        .title(title)
        .inner_size(1280.0, 720.0)
        .build();
    let Ok(w) = built else {
        return ApiResponse::err(&lottery_core::CoreError::new(
            lottery_core::ErrorCode::WindowFailed,
        ));
    };
    if label == "display" {
        // 放到“管理窗口不在的那块屏”，操作员把管理窗口拖到哪块屏都不会被盖住
        let used = app
            .get_webview_window("main")
            .and_then(|m| m.current_monitor().ok().flatten())
            .or_else(|| w.primary_monitor().ok().flatten());
        let second = w.available_monitors().ok().and_then(|all| {
            all.into_iter()
                .find(|m| used.as_ref().map(|p| p.position()) != Some(m.position()))
        });
        if let Some(m) = second {
            let _ = w.set_position(*m.position());
        }
        let _ = w.set_fullscreen(true);
    }
    ApiResponse::ok(())
}

/// 确认有效：事务提交后再做轮后自动备份（§11.5）；备份失败只广播 `system://degraded`，不影响已确认的结果（D10）。
#[tauri::command]
pub fn round_confirm(
    app: AppHandle,
    state: State<'_, AppState>,
    token: String,
    id: i64,
) -> ApiResponse<()> {
    let res = r::round_confirm(&state, &token, id, now_ms());
    if res.is_ok() {
        emit_state(&app, &state, &token, id);
        if let Err(e) = lottery_ipc::ops_cmds::auto_backup_after_round(&state, now_ms()) {
            state.push_alert(&e.msg);
            let _ = app.emit(
                "system://degraded",
                json!({"level": "error", "kind": "backup_failed", "msg": e.msg}),
            );
        }
    }
    res
}
