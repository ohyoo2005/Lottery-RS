// 发布版隐藏 Windows 控制台窗口
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod admin;
mod game;
mod keystore;
mod m5;
mod ops;
mod prep;
mod round;
mod stage;
mod window;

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

/// 启动期失败：写 `startup-error.log`（数据目录，取不到则用临时目录）并弹出原生错误框后退出（PV-12）。
/// 发布版没有控制台，不弹框用户什么都看不到。库损坏已由 D1 自愈/降级处理，能走到这里的是
/// 迁移失败、库版本更新、数据目录不可用等“继续营业会损坏数据”的情况（§11.3）。
fn fatal_dialog(app: &tauri::AppHandle, msg: &str) -> ! {
    use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
    eprintln!("Lottery-RS 启动失败：{msg}");
    let dir = app
        .path()
        .app_data_dir()
        .ok()
        .filter(|d| d.exists())
        .unwrap_or_else(std::env::temp_dir);
    let _ = std::fs::write(
        dir.join("startup-error.log"),
        format!("{}\n{msg}\n", now_ms()),
    );
    app.dialog()
        .message(format!(
            "{msg}\n\n详细信息已写入：{}\n请把该文件和错误码发给维护人员；在问题解决前请勿删除数据目录。",
            dir.join("startup-error.log").display()
        ))
        .title("Lottery-RS 无法启动")
        .kind(MessageDialogKind::Error)
        .blocking_show();
    std::process::exit(1);
}

/// 导出文件：弹出系统“另存为”对话框，用户确认后写盘（PV-22）。返回保存路径；取消返回 None。
/// 必须是 async 命令：阻塞式对话框不能跑在主线程上。
#[tauri::command]
async fn save_file(
    app: tauri::AppHandle,
    file_name: String,
    data_base64: String,
) -> ApiResponse<Option<String>> {
    use tauri_plugin_dialog::DialogExt;
    let Some(p) = app
        .dialog()
        .file()
        .set_file_name(&file_name)
        .blocking_save_file()
    else {
        return ApiResponse::ok(None);
    };
    let Ok(path) = p.into_path() else {
        return ApiResponse::err(&lottery_core::CoreError::new(
            lottery_core::ErrorCode::IoFailure,
        ));
    };
    let shown = path.display().to_string();
    let r = lottery_ipc::m5_cmds::write_export(&shown, &data_base64);
    if r.is_ok() {
        ApiResponse::ok(Some(shown))
    } else {
        ApiResponse::err(&lottery_core::CoreError::with_msg(
            lottery_core::ErrorCode::IoFailure,
            "文件保存失败，请换一个位置（确认有写入权限且磁盘未满）后重试。",
        ))
    }
}

/// 选择目录（备份到 U 盘 / 镜像目录，PV-43）。取消返回 None。
#[tauri::command]
async fn pick_folder(app: tauri::AppHandle) -> ApiResponse<Option<String>> {
    use tauri_plugin_dialog::DialogExt;
    let p = app.dialog().file().blocking_pick_folder();
    ApiResponse::ok(
        p.and_then(|x| x.into_path().ok())
            .map(|d| d.display().to_string()),
    )
}

/// 任何线程的 panic 都记下源码位置（不记消息内容，其中可能含业务数据），方便按版本定位。
fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let at = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_default();
        lottery_ipc::runlog::write(
            "ERROR",
            "panic",
            serde_json::json!({"at": at, "version": env!("CARGO_PKG_VERSION")}),
            now_ms(),
        );
        previous(info);
    }));
}

fn main() {
    install_panic_hook();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(window::CloseGuard::default())
        .on_window_event(window::on_window_event)
        .setup(|app| {
            let handle = app.handle().clone();
            let fatal = move |m: &str| -> ! { fatal_dialog(&handle, m) };
            let dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| fatal("无法确定数据目录，请检查系统用户目录权限。"));
            std::fs::create_dir_all(&dir)
                .unwrap_or_else(|_| fatal("无法创建数据目录，请检查磁盘空间与权限。"));
            // 迁移失败必须阻断启动（红线 T5 / E6002）；库损坏则隔离并从最近备份自愈（D1）
            let backup_dir = dir.join("backups");
            let (conn, note) = lottery_repo::sys::open_with_recovery(
                &dir.join("lottery.db"),
                &backup_dir,
                now_ms(),
            )
            .unwrap_or_else(|e| fatal(&e.to_string()));
            let state = AppState::new(conn);
            if let Ok(mut d) = state.backup_dir.lock() {
                *d = Some(backup_dir);
            }
            if let Ok(mut n) = state.recover_note.lock() {
                *n = note;
            }
            boot::boot(&state, &keystore::OsKeyStore, now_ms())
                .unwrap_or_else(|e| fatal(&e.to_string()));
            // 启动自动备份 / 每日首次运行备份；失败不阻断启动，登录后由健康检查提示（D10）
            if let Err(e) = lottery_ipc::ops_cmds::auto_backup_on_start(&state, now_ms()) {
                eprintln!("自动备份失败：{e}");
                state.push_alert(&e.msg);
            }
            // 运行日志（§13）：只记事件与 id，不记业务内容；审计事件每 5 秒镜像一次
            if let Ok(conn) = state.db.lock() {
                let seq = lottery_repo::audit::last_seq(&conn).unwrap_or(0);
                lottery_ipc::runlog::init(&dir.join("logs"), seq, now_ms());
                lottery_ipc::runlog::write(
                    "INFO",
                    "app_start",
                    serde_json::json!({"version": env!("CARGO_PKG_VERSION")}),
                    now_ms(),
                );
            }
            app.manage(state);
            window::init_tray(app.handle());
            let m = app.handle().clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(std::time::Duration::from_secs(5));
                if let Ok(conn) = m.state::<AppState>().db.lock() {
                    lottery_ipc::runlog::mirror_audit(&conn, now_ms());
                }
            });
            // 每 30 分钟检查一次：超过 24 小时没有备份就自动补一份；失败登记告警并广播（D10）
            let h = app.handle().clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(std::time::Duration::from_secs(30 * 60));
                let st = h.state::<AppState>();
                if let Err(e) = lottery_ipc::ops_cmds::auto_backup_if_stale(&st, now_ms()) {
                    lottery_ipc::runlog::write(
                        "WARN",
                        "backup_failed",
                        serde_json::json!({"code": e.code.code()}),
                        now_ms(),
                    );
                    let _ = tauri::Emitter::emit(
                        &h,
                        "system://degraded",
                        serde_json::json!({"level": "error", "kind": "backup_failed", "msg": e.msg}),
                    );
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            app_hello_cmd,
            save_file,
            pick_folder,
            ops::sys_alerts,
            ops::sys_alerts_clear,
            app_boot_info,
            app_ack_first_run,
            key_recover,
            auth_login,
            auth_logout,
            auth_me,
            auth_change_password,
            ops::win_search,
            ops::record_page,
            ops::record_stats,
            ops::win_claim,
            ops::win_forfeit,
            ops::win_void,
            ops::win_export_ledger,
            ops::fairness_report,
            ops::audit_page,
            ops::audit_actions,
            ops::audit_export,
            ops::audit_verify_chain,
            ops::backup_create,
            ops::backup_list,
            ops::backup_verify,
            ops::backup_restore,
            ops::backup_prune,
            ops::data_reset,
            ops::sys_info,
            ops::sys_health,
            ops::sys_recover_note,
            admin::user_list,
            admin::role_list,
            admin::user_create,
            admin::user_update,
            admin::user_reset_password,
            admin::user_delete,
            admin::role_upsert,
            admin::role_delete,
            m5::privacy_status,
            m5::privacy_accept,
            m5::pii_anonymize,
            m5::pii_retention_preview,
            m5::pii_retention_purge,
            m5::ops_db_stats,
            m5::ops_data_browse,
            m5::migrate_from_v1,
            m5::app_about,
            game::game_open,
            game::game_latest,
            game::game_candidates,
            game::game_turn,
            game::game_close,
            game::game_void,
            game::honor_roll,
            round::history_activities,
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
            window::window_fullscreen,
            window::window_is_fullscreen,
            window::window_minimize,
            window::window_to_tray,
            window::app_exit,
            window::display_present,
            window::display_monitors,
            stage::stage_assets_get,
            stage::stage_view_set,
            stage::media_set,
            stage::media_remove,
            stage::client_log,
            stage::diag_export,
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
        .unwrap_or_else(|e| {
            // 窗口系统本身都起不来：没有 AppHandle 可弹框，只能落盘到临时目录
            let msg = format!("应用框架启动失败：{e}。请确认已安装 WebView2 运行库后重试。");
            eprintln!("{msg}");
            let _ = std::fs::write(std::env::temp_dir().join("lottery-rs-startup-error.log"), &msg);
            std::process::exit(1);
        });
}
