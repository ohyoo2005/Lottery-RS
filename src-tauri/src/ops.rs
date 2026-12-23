//! M4 治理命令的 Tauri 转发层（只转发，不含业务逻辑）。`now` 由壳层注入。

use lottery_ipc::ops_cmds as o;
use lottery_ipc::prep_cmds::FileDto;
use lottery_ipc::{ApiResponse, AppState};
use lottery_repo::auditq::{AuditFilter, AuditItem, ChainResult};
use lottery_repo::backup::{BackupRecord, RestoreReport, VerifyReport};
use lottery_repo::common::Page;
use lottery_repo::sys::{Check, RecoverNote, SysInfo};
use lottery_repo::win::{ClaimReport, RecordFilter, Stats, WinRecord};
use tauri::State;

use super::now_ms;

#[tauri::command]
pub fn win_search(
    state: State<'_, AppState>,
    token: String,
    query: String,
    exact: bool,
    activity_id: Option<i64>,
) -> ApiResponse<Vec<WinRecord>> {
    o::win_search(&state, &token, query, exact, activity_id, now_ms())
}

#[tauri::command]
pub fn record_page(
    state: State<'_, AppState>,
    token: String,
    filter: RecordFilter,
    page: i64,
    size: i64,
) -> ApiResponse<Page<WinRecord>> {
    o::record_page(&state, &token, filter, page, size, now_ms())
}

#[tauri::command]
pub fn record_stats(
    state: State<'_, AppState>,
    token: String,
    activity_id: Option<i64>,
) -> ApiResponse<Stats> {
    o::record_stats(&state, &token, activity_id, now_ms())
}

#[tauri::command]
pub fn win_claim(
    state: State<'_, AppState>,
    token: String,
    ids: Vec<i64>,
    operator: String,
) -> ApiResponse<ClaimReport> {
    o::win_claim(&state, &token, ids, operator, now_ms())
}

#[tauri::command]
pub fn win_forfeit(
    state: State<'_, AppState>,
    token: String,
    id: i64,
    reason: String,
) -> ApiResponse<()> {
    o::win_forfeit(&state, &token, id, reason, now_ms())
}

#[tauri::command]
pub fn win_void(
    state: State<'_, AppState>,
    token: String,
    id: i64,
    reason: String,
) -> ApiResponse<()> {
    o::win_void(&state, &token, id, reason, now_ms())
}

#[tauri::command]
pub fn win_export_ledger(
    state: State<'_, AppState>,
    token: String,
    activity_id: i64,
    unclaimed_only: bool,
) -> ApiResponse<FileDto> {
    o::win_export_ledger(&state, &token, activity_id, unclaimed_only, now_ms())
}

#[tauri::command]
pub fn fairness_report(
    state: State<'_, AppState>,
    token: String,
    activity_id: i64,
) -> ApiResponse<FileDto> {
    o::fairness_report(&state, &token, activity_id, now_ms())
}

#[tauri::command]
pub fn audit_page(
    state: State<'_, AppState>,
    token: String,
    filter: AuditFilter,
    page: i64,
    size: i64,
) -> ApiResponse<Page<AuditItem>> {
    o::audit_page(&state, &token, filter, page, size, now_ms())
}

#[tauri::command]
pub fn audit_actions(state: State<'_, AppState>, token: String) -> ApiResponse<Vec<String>> {
    o::audit_actions(&state, &token, now_ms())
}

#[tauri::command]
pub fn audit_export(
    state: State<'_, AppState>,
    token: String,
    filter: AuditFilter,
) -> ApiResponse<FileDto> {
    o::audit_export(&state, &token, filter, now_ms())
}

#[tauri::command]
pub fn audit_verify_chain(state: State<'_, AppState>, token: String) -> ApiResponse<ChainResult> {
    o::audit_verify_chain(&state, &token, now_ms())
}

#[tauri::command]
pub fn backup_create(
    state: State<'_, AppState>,
    token: String,
    encrypt: bool,
    passphrase: Option<String>,
    target_dir: Option<String>,
) -> ApiResponse<i64> {
    o::backup_create(&state, &token, encrypt, passphrase, target_dir, now_ms())
}

#[tauri::command]
pub fn backup_list(state: State<'_, AppState>, token: String) -> ApiResponse<Vec<BackupRecord>> {
    o::backup_list(&state, &token, now_ms())
}

#[tauri::command]
pub fn backup_verify(
    state: State<'_, AppState>,
    token: String,
    id: Option<i64>,
    file_path: Option<String>,
    passphrase: Option<String>,
) -> ApiResponse<VerifyReport> {
    o::backup_verify(&state, &token, id, file_path, passphrase, now_ms())
}

#[tauri::command]
pub fn backup_restore(
    state: State<'_, AppState>,
    token: String,
    file_path: String,
    passphrase: Option<String>,
    confirm_text: String,
) -> ApiResponse<RestoreReport> {
    o::backup_restore(
        &state,
        &token,
        file_path,
        passphrase,
        confirm_text,
        now_ms(),
    )
}

#[tauri::command]
pub fn backup_prune(state: State<'_, AppState>, token: String) -> ApiResponse<usize> {
    o::backup_prune(&state, &token, now_ms())
}

#[tauri::command]
pub fn data_reset(
    state: State<'_, AppState>,
    token: String,
    scope: String,
    confirm_text: String,
    reason: String,
    admin: o::AdminProof,
) -> ApiResponse<i64> {
    o::data_reset(&state, &token, scope, confirm_text, reason, admin, now_ms())
}

#[tauri::command]
pub fn sys_info(state: State<'_, AppState>, token: String) -> ApiResponse<SysInfo> {
    o::sys_info(&state, &token, now_ms())
}

#[tauri::command]
pub fn sys_health(state: State<'_, AppState>, token: String) -> ApiResponse<Vec<Check>> {
    o::sys_health(&state, &token, now_ms())
}

#[tauri::command]
pub fn sys_recover_note(
    state: State<'_, AppState>,
    token: String,
) -> ApiResponse<Option<RecoverNote>> {
    o::sys_recover_note(&state, &token, now_ms())
}

#[tauri::command]
pub fn sys_alerts(state: State<'_, AppState>, token: String) -> ApiResponse<Vec<String>> {
    o::sys_alerts(&state, &token, now_ms())
}

#[tauri::command]
pub fn sys_alerts_clear(state: State<'_, AppState>, token: String) -> ApiResponse<()> {
    o::sys_alerts_clear(&state, &token, now_ms())
}
