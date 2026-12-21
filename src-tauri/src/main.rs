// 发布版隐藏 Windows 控制台窗口
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod keystore;
mod prep;
mod round;

use lottery_ipc::auth_cmds::{LoginArgs, LoginDto, MeDto};
use lottery_ipc::boot::BootInfo;
use lottery_ipc::{app_hello, auth_cmds, boot, ApiResponse, AppState, HelloDto};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{Manager, State};

/// 当前 epoch 毫秒。时钟回拨检测（D12）在 M4 接入。
fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

// ---- 命令只做转发：业务逻辑全部在 core / repo（红线：ipc 与壳层禁止业务逻辑）----

#[tauri::command]
fn app_hello_cmd() -> ApiResponse<HelloDto> {
    app_hello()
}

#[tauri::command]
fn app_boot_info(state: State<'_, AppState>) -> ApiResponse<BootInfo> {
    boot::app_boot_info(&state)
}

#[tauri::command]
fn app_ack_first_run(state: State<'_, AppState>) -> ApiResponse<()> {
    boot::app_ack_first_run(&state)
}

#[tauri::command]
fn key_recover(state: State<'_, AppState>, code: String) -> ApiResponse<()> {
    boot::key_recover(&state, &keystore::OsKeyStore, &code)
}

#[tauri::command]
fn auth_login(state: State<'_, AppState>, args: LoginArgs) -> ApiResponse<LoginDto> {
    auth_cmds::auth_login(&state, args, now_ms())
}

#[tauri::command]
fn auth_logout(state: State<'_, AppState>, token: String) -> ApiResponse<()> {
    auth_cmds::auth_logout(&state, &token, now_ms())
}

#[tauri::command]
fn auth_me(state: State<'_, AppState>, token: String) -> ApiResponse<MeDto> {
    auth_cmds::auth_me(&state, &token, now_ms())
}

#[tauri::command]
fn auth_change_password(
    state: State<'_, AppState>,
    token: String,
    old: String,
    new: String,
) -> ApiResponse<LoginDto> {
    auth_cmds::auth_change_password(&state, &token, &old, &new, now_ms())
}

/// 启动期失败允许直接退出（§11.3：宁可不开业，不可带病营业）。
/// TODO(M4 D1)：接原生错误框与“从最近备份自愈”，目前只写 stderr。
fn fatal(msg: &str) -> ! {
    eprintln!("Lottery-RS 启动失败：{msg}");
    std::process::exit(1);
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| fatal("无法确定数据目录，请检查系统用户目录权限。"));
            std::fs::create_dir_all(&dir)
                .unwrap_or_else(|_| fatal("无法创建数据目录，请检查磁盘空间与权限。"));
            // 迁移失败必须阻断启动（红线 T5 / E6002）
            let conn = lottery_repo::open_and_migrate(&dir.join("lottery.db"))
                .unwrap_or_else(|e| fatal(&e.to_string()));
            let state = AppState::new(conn);
            boot::boot(&state, &keystore::OsKeyStore, now_ms())
                .unwrap_or_else(|e| fatal(&e.to_string()));
            app.manage(state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            app_hello_cmd,
            app_boot_info,
            app_ack_first_run,
            key_recover,
            auth_login,
            auth_logout,
            auth_me,
            auth_change_password,
            round::round_list,
            round::round_get,
            round::round_upsert,
            round::round_delete,
            round::round_freeze,
            round::round_unfreeze,
            round::round_start,
            round::round_draw,
            round::round_finish,
            round::round_confirm,
            round::round_void,
            round::round_redraw,
            round::round_winners,
            round::round_unfinished,
            round::display_state_get,
            round::draw_event_list,
            round::fairness_verify,
            round::window_open,
            prep::participant_page,
            prep::participant_get,
            prep::participant_upsert,
            prep::participant_soft_delete,
            prep::participant_restore,
            prep::participant_purge,
            prep::participant_import,
            prep::participant_export,
            prep::participant_template,
            prep::participant_photo_set,
            prep::participant_photo_get,
            prep::participant_sort,
            prep::prize_page,
            prep::prize_upsert,
            prep::prize_delete,
            prep::prize_icon_set,
            prep::prize_icon_get,
            prep::activity_page,
            prep::activity_get,
            prep::activity_upsert,
            prep::activity_delete,
            prep::activity_set_status,
            prep::activity_prize_bind,
            prep::activity_prize_update,
            prep::activity_prize_unbind,
            prep::activity_prize_sort,
            prep::activity_pool_add,
            prep::activity_pool_remove,
            prep::activity_pool_page,
            prep::activity_pool_copy,
            prep::activity_style_get,
            prep::activity_style_set,
            prep::prize_rule_set,
            prep::prize_rule_remove,
            prep::prize_rule_list,
            prep::setting_get,
            prep::setting_set,
            prep::dict_list,
            prep::dict_upsert,
            prep::dict_delete,
            prep::sw_page,
            prep::sw_upsert,
            prep::sw_delete,
            prep::sw_import,
            prep::help_page,
            prep::help_upsert,
            prep::help_delete,
        ])
        .run(tauri::generate_context!())
        .unwrap_or_else(|e| fatal(&e.to_string()));
}
