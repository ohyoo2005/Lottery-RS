// 发布版隐藏 Windows 控制台窗口
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use lottery_ipc::{app_hello, ApiResponse, HelloDto};

/// M0 连通性命令；业务命令全表见设计文档 §10，随里程碑逐步接入。
#[tauri::command]
fn app_hello_cmd() -> ApiResponse<HelloDto> {
    app_hello()
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![app_hello_cmd])
        .run(tauri::generate_context!())
        // 启动期失败允许直接退出（§11.3：宁可不开业，不可带病营业）
        .unwrap_or_else(|e| {
            eprintln!("Lottery-RS 启动失败：{e}");
            std::process::exit(1);
        });
}
