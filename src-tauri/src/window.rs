//! 窗口行为：全屏、最小化、托盘、关闭确认、大屏呈现（只做窗口控制，不含业务逻辑）。
//!
//! 这些命令只影响本应用自己的窗口，不读写任何业务数据，因此不要求令牌。

use lottery_core::{CoreError, ErrorCode};
use lottery_ipc::ApiResponse;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow, Window, WindowEvent};

/// 关闭确认的状态。
#[derive(Default)]
pub struct CloseGuard {
    last_request_ms: AtomicI64,
    tray_ready: AtomicBool,
}

/// 连续两次点 X 的间隔小于此值时直接退出：界面异常、弹不出确认框时仍能关掉软件。
const FORCE_CLOSE_MS: i64 = 2_000;

fn window_error() -> CoreError {
    CoreError::new(ErrorCode::WindowFailed)
}

fn done<E>(r: Result<(), E>) -> ApiResponse<()> {
    match r {
        Ok(()) => ApiResponse::ok(()),
        Err(_) => ApiResponse::err(&window_error()),
    }
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// 创建托盘图标。失败（如 Linux 缺少指示器库）不影响启动，“最小化到托盘”会退化为最小化到任务栏。
pub fn init_tray(app: &AppHandle) {
    let build = || -> tauri::Result<()> {
        let show = MenuItem::with_id(app, "show", "显示主窗口", true, None::<&str>)?;
        let quit = MenuItem::with_id(app, "quit", "退出软件", true, None::<&str>)?;
        let menu = Menu::with_items(app, &[&show, &quit])?;
        let mut tray = TrayIconBuilder::with_id("main-tray")
            .tooltip("Lottery-RS 企业年会抽奖系统")
            .menu(&menu)
            .show_menu_on_left_click(false)
            .on_menu_event(|app, e| match e.id().as_ref() {
                "show" => show_main(app),
                "quit" => app.exit(0),
                _ => {}
            })
            .on_tray_icon_event(|tray, e| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = e
                {
                    show_main(tray.app_handle());
                }
            });
        if let Some(icon) = app.default_window_icon() {
            tray = tray.icon(icon.clone());
        }
        tray.build(app)?;
        Ok(())
    };
    if build().is_ok() {
        app.state::<CloseGuard>()
            .tray_ready
            .store(true, Ordering::Relaxed);
    }
}

/// 主窗口关闭请求先交给界面确认；主窗口销毁时结束整个进程（连同大屏窗口）。
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    if window.label() != "main" {
        return;
    }
    match event {
        WindowEvent::CloseRequested { api, .. } => {
            let now = super::now_ms();
            let prev = window
                .state::<CloseGuard>()
                .last_request_ms
                .swap(now, Ordering::Relaxed);
            if now - prev < FORCE_CLOSE_MS {
                return;
            }
            if window.emit("window://close-requested", ()).is_ok() {
                api.prevent_close();
            }
        }
        WindowEvent::Destroyed => window.app_handle().exit(0),
        _ => {}
    }
}

#[tauri::command]
pub fn window_fullscreen(window: WebviewWindow, on: bool) -> ApiResponse<()> {
    done(window.set_fullscreen(on))
}

#[tauri::command]
pub fn window_is_fullscreen(window: WebviewWindow) -> ApiResponse<bool> {
    ApiResponse::ok(window.is_fullscreen().unwrap_or(false))
}

#[tauri::command]
pub fn window_minimize(window: WebviewWindow) -> ApiResponse<()> {
    done(window.minimize())
}

#[tauri::command]
pub fn window_to_tray(app: AppHandle) -> ApiResponse<()> {
    let Some(w) = app.get_webview_window("main") else {
        return ApiResponse::err(&window_error());
    };
    if app.state::<CloseGuard>().tray_ready.load(Ordering::Relaxed) {
        done(w.hide())
    } else {
        done(w.minimize())
    }
}

#[tauri::command]
pub fn app_exit(app: AppHandle) {
    app.exit(0);
}

/// 当前接入的屏幕数量（镜像显示算一块）。读取失败按 1 处理。
#[tauri::command]
pub fn display_monitors(app: AppHandle) -> ApiResponse<usize> {
    let n = app
        .get_webview_window("main")
        .and_then(|w| w.available_monitors().ok())
        .map_or(1, |m| m.len());
    ApiResponse::ok(n.max(1))
}

/// 大屏窗口已打开时切到无标题栏全屏；返回是否存在大屏窗口。
#[tauri::command]
pub fn display_present(app: AppHandle) -> ApiResponse<bool> {
    let Some(w) = app.get_webview_window("display") else {
        return ApiResponse::ok(false);
    };
    let _ = w.show();
    let _ = w.unminimize();
    ApiResponse::ok(w.set_fullscreen(true).is_ok())
}
