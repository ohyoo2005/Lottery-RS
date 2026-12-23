//! M5 命令转发（隐私合规 / 数据浏览 / 迁移 / 关于）。只转发，不含业务逻辑。

use lottery_ipc::m5_cmds as m;
use lottery_ipc::{ApiResponse, AppState};
use lottery_repo::common::Page;
use lottery_repo::dbview::TableStat;
use lottery_repo::legacy::MigrationReport;
use serde_json::Value;
use tauri::State;

use super::now_ms;

#[tauri::command]
pub fn privacy_status(state: State<'_, AppState>, token: String) -> ApiResponse<Option<i64>> {
    m::privacy_status(&state, &token, now_ms())
}

#[tauri::command]
pub fn privacy_accept(state: State<'_, AppState>, token: String) -> ApiResponse<i64> {
    m::privacy_accept(&state, &token, now_ms())
}

#[tauri::command]
pub fn pii_anonymize(
    state: State<'_, AppState>,
    token: String,
    ids: Vec<i64>,
) -> ApiResponse<usize> {
    m::pii_anonymize(&state, &token, ids, now_ms())
}

#[tauri::command]
pub fn pii_retention_preview(
    state: State<'_, AppState>,
    token: String,
    activity_id: i64,
) -> ApiResponse<usize> {
    m::pii_retention_preview(&state, &token, activity_id, now_ms())
}

#[tauri::command]
pub fn pii_retention_purge(
    state: State<'_, AppState>,
    token: String,
    activity_id: i64,
    days: i64,
    confirm: String,
) -> ApiResponse<usize> {
    m::pii_retention_purge(&state, &token, activity_id, days, confirm, now_ms())
}

#[tauri::command]
pub fn ops_db_stats(state: State<'_, AppState>, token: String) -> ApiResponse<Vec<TableStat>> {
    m::ops_db_stats(&state, &token, now_ms())
}

#[tauri::command]
pub fn ops_data_browse(
    state: State<'_, AppState>,
    token: String,
    table: String,
    page: i64,
    size: i64,
) -> ApiResponse<Page<Vec<Value>>> {
    m::ops_data_browse(&state, &token, table, page, size, now_ms())
}

#[tauri::command]
pub fn migrate_from_v1(
    state: State<'_, AppState>,
    token: String,
    data_base64: String,
    passphrase: Option<String>,
    opts: Option<lottery_repo::legacy::LegacyOpts>,
    commit: bool,
) -> ApiResponse<MigrationReport> {
    m::migrate_from_v1(
        &state,
        &token,
        data_base64,
        passphrase,
        opts.unwrap_or_default(),
        commit,
        now_ms(),
    )
}

#[tauri::command]
pub fn app_about() -> ApiResponse<m::AboutDto> {
    m::app_about(std::env::current_exe().ok().as_deref())
}
