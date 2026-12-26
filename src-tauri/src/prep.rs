//! M2 筹备类命令的 Tauri 转发层（自动按 `lottery_ipc::prep_cmds` 的签名生成；只转发，不含业务逻辑）。
//! 约定：`token` 由前端内存持有并随每次调用传入；`now` 由壳层注入，前端不可伪造时间。

use lottery_ipc::prep_cmds as p;
use lottery_ipc::prep_cmds::{FileDto, ImageDto, ImportDto};
use lottery_ipc::{ApiResponse, AppState};
use lottery_repo::activity::{
    ActivityDetail, ActivityReq, ActivityView, BindReq, PoolMember, StatusChange,
};
use lottery_repo::common::Page;
use lottery_repo::participant::{Filter, ImportOptions, ParticipantView, UpsertReq};
use lottery_repo::prize::{PrizeReq, PrizeView};
use lottery_repo::rule::{RuleView, SetReq};
use lottery_repo::support::{DictItem, HelpArticle, SensitiveWord, SwImportReport};
use serde_json::{Map, Value};
use tauri::State;

use super::now_ms;

#[tauri::command]
pub fn participant_page(
    state: State<'_, AppState>,
    token: String,
    filter: Filter,
    page: i64,
    size: i64,
) -> ApiResponse<Page<ParticipantView>> {
    p::participant_page(&state, &token, filter, page, size, now_ms())
}

#[tauri::command]
pub fn participant_upsert(
    state: State<'_, AppState>,
    token: String,
    req: UpsertReq,
) -> ApiResponse<i64> {
    p::participant_upsert(&state, &token, req, now_ms())
}

#[tauri::command]
pub fn participant_soft_delete(
    state: State<'_, AppState>,
    token: String,
    ids: Vec<i64>,
) -> ApiResponse<usize> {
    p::participant_soft_delete(&state, &token, ids, now_ms())
}

#[tauri::command]
pub fn participant_restore(
    state: State<'_, AppState>,
    token: String,
    ids: Vec<i64>,
) -> ApiResponse<usize> {
    p::participant_restore(&state, &token, ids, now_ms())
}

#[tauri::command]
pub fn participant_purge(
    state: State<'_, AppState>,
    token: String,
    ids: Vec<i64>,
    confirm_text: String,
    reason: String,
) -> ApiResponse<usize> {
    p::participant_purge(&state, &token, ids, confirm_text, reason, now_ms())
}

#[tauri::command]
pub fn participant_import(
    state: State<'_, AppState>,
    token: String,
    data_base64: String,
    options: ImportOptions,
) -> ApiResponse<ImportDto> {
    p::participant_import(&state, &token, data_base64, options, now_ms())
}

#[tauri::command]
pub fn participant_export(
    state: State<'_, AppState>,
    token: String,
    filter: Filter,
    mask_phone: bool,
    plain_phone: bool,
) -> ApiResponse<FileDto> {
    p::participant_export(&state, &token, filter, mask_phone, plain_phone, now_ms())
}

#[tauri::command]
pub fn participant_template(state: State<'_, AppState>, token: String) -> ApiResponse<FileDto> {
    p::participant_template(&state, &token, now_ms())
}

#[tauri::command]
pub fn participant_photo_set(
    state: State<'_, AppState>,
    token: String,
    id: i64,
    data_base64: String,
) -> ApiResponse<()> {
    p::participant_photo_set(&state, &token, id, data_base64, now_ms())
}

#[tauri::command]
pub fn participant_photo_get(
    state: State<'_, AppState>,
    token: String,
    id: i64,
) -> ApiResponse<Option<ImageDto>> {
    p::participant_photo_get(&state, &token, id, now_ms())
}

#[tauri::command]
pub fn participant_sort(
    state: State<'_, AppState>,
    token: String,
    ids: Vec<i64>,
) -> ApiResponse<()> {
    p::participant_sort(&state, &token, ids, now_ms())
}

#[tauri::command]
pub fn prize_page(
    state: State<'_, AppState>,
    token: String,
    keyword: Option<String>,
    enabled: Option<bool>,
    page: i64,
    size: i64,
) -> ApiResponse<Page<PrizeView>> {
    p::prize_page(&state, &token, keyword, enabled, page, size, now_ms())
}

#[tauri::command]
pub fn prize_upsert(state: State<'_, AppState>, token: String, req: PrizeReq) -> ApiResponse<i64> {
    p::prize_upsert(&state, &token, req, now_ms())
}

#[tauri::command]
pub fn prize_delete(state: State<'_, AppState>, token: String, id: i64) -> ApiResponse<()> {
    p::prize_delete(&state, &token, id, now_ms())
}

#[tauri::command]
pub fn prize_icon_set(
    state: State<'_, AppState>,
    token: String,
    id: i64,
    data_base64: String,
) -> ApiResponse<()> {
    p::prize_icon_set(&state, &token, id, data_base64, now_ms())
}

#[tauri::command]
pub fn prize_icon_get(
    state: State<'_, AppState>,
    token: String,
    id: i64,
) -> ApiResponse<Option<ImageDto>> {
    p::prize_icon_get(&state, &token, id, now_ms())
}

#[tauri::command]
pub fn activity_page(
    state: State<'_, AppState>,
    token: String,
    status: Option<i64>,
    keyword: Option<String>,
    page: i64,
    size: i64,
) -> ApiResponse<Page<ActivityView>> {
    p::activity_page(&state, &token, status, keyword, page, size, now_ms())
}

#[tauri::command]
pub fn activity_get(
    state: State<'_, AppState>,
    token: String,
    id: i64,
) -> ApiResponse<ActivityDetail> {
    p::activity_get(&state, &token, id, now_ms())
}

#[tauri::command]
pub fn activity_upsert(
    state: State<'_, AppState>,
    token: String,
    req: ActivityReq,
) -> ApiResponse<i64> {
    p::activity_upsert(&state, &token, req, now_ms())
}

#[tauri::command]
pub fn activity_delete(
    state: State<'_, AppState>,
    token: String,
    id: i64,
    confirm_text: String,
) -> ApiResponse<()> {
    p::activity_delete(&state, &token, id, confirm_text, now_ms())
}

#[tauri::command]
pub fn activity_set_status(
    state: State<'_, AppState>,
    token: String,
    id: i64,
    action: String,
) -> ApiResponse<StatusChange> {
    p::activity_set_status(&state, &token, id, action, now_ms())
}

#[tauri::command]
pub fn activity_prize_bind(
    state: State<'_, AppState>,
    token: String,
    req: BindReq,
) -> ApiResponse<i64> {
    p::activity_prize_bind(&state, &token, req, now_ms())
}

#[tauri::command]
pub fn activity_prize_update(
    state: State<'_, AppState>,
    token: String,
    ap_id: i64,
    total_qty: i64,
) -> ApiResponse<()> {
    p::activity_prize_update(&state, &token, ap_id, total_qty, now_ms())
}

#[tauri::command]
pub fn activity_prize_unbind(
    state: State<'_, AppState>,
    token: String,
    ap_id: i64,
) -> ApiResponse<()> {
    p::activity_prize_unbind(&state, &token, ap_id, now_ms())
}

#[tauri::command]
pub fn activity_prize_sort(
    state: State<'_, AppState>,
    token: String,
    activity_id: i64,
    ap_ids: Vec<i64>,
) -> ApiResponse<()> {
    p::activity_prize_sort(&state, &token, activity_id, ap_ids, now_ms())
}

#[tauri::command]
pub fn activity_pool_add(
    state: State<'_, AppState>,
    token: String,
    activity_id: i64,
    participant_ids: Option<Vec<i64>>,
) -> ApiResponse<usize> {
    p::activity_pool_add(&state, &token, activity_id, participant_ids, now_ms())
}

#[tauri::command]
pub fn activity_pool_add_type(
    state: State<'_, AppState>,
    token: String,
    activity_id: i64,
    ptype: i64,
) -> ApiResponse<usize> {
    p::activity_pool_add_type(&state, &token, activity_id, ptype, now_ms())
}

#[tauri::command]
pub fn activity_pool_remove(
    state: State<'_, AppState>,
    token: String,
    activity_id: i64,
    participant_ids: Vec<i64>,
) -> ApiResponse<usize> {
    p::activity_pool_remove(&state, &token, activity_id, participant_ids, now_ms())
}

#[tauri::command]
pub fn activity_pool_page(
    state: State<'_, AppState>,
    token: String,
    activity_id: i64,
    keyword: Option<String>,
    page: i64,
    size: i64,
) -> ApiResponse<Page<PoolMember>> {
    p::activity_pool_page(&state, &token, activity_id, keyword, page, size, now_ms())
}

#[tauri::command]
pub fn activity_pool_copy(
    state: State<'_, AppState>,
    token: String,
    from_activity_id: i64,
    to_activity_id: i64,
) -> ApiResponse<usize> {
    p::activity_pool_copy(&state, &token, from_activity_id, to_activity_id, now_ms())
}

#[tauri::command]
pub fn activity_style_get(
    state: State<'_, AppState>,
    token: String,
    id: i64,
) -> ApiResponse<Value> {
    p::activity_style_get(&state, &token, id, now_ms())
}

#[tauri::command]
pub fn activity_style_set(
    state: State<'_, AppState>,
    token: String,
    id: i64,
    style: Value,
) -> ApiResponse<()> {
    p::activity_style_set(&state, &token, id, style, now_ms())
}

#[tauri::command]
pub fn prize_rule_set(
    state: State<'_, AppState>,
    token: String,
    req: SetReq,
) -> ApiResponse<Vec<i64>> {
    p::prize_rule_set(&state, &token, req, now_ms())
}

#[tauri::command]
pub fn prize_rule_remove(
    state: State<'_, AppState>,
    token: String,
    rule_type: i64,
    ids: Vec<i64>,
    reason: String,
) -> ApiResponse<usize> {
    p::prize_rule_remove(&state, &token, rule_type, ids, reason, now_ms())
}

#[tauri::command]
pub fn prize_rule_list(
    state: State<'_, AppState>,
    token: String,
    activity_id: Option<i64>,
    rule_type: Option<i64>,
) -> ApiResponse<Vec<RuleView>> {
    p::prize_rule_list(&state, &token, activity_id, rule_type, now_ms())
}

#[tauri::command]
pub fn setting_get(
    state: State<'_, AppState>,
    token: String,
    scope: Option<String>,
) -> ApiResponse<Map<String, Value>> {
    p::setting_get(&state, &token, scope, now_ms())
}

#[tauri::command]
pub fn setting_set(
    state: State<'_, AppState>,
    token: String,
    key: String,
    value: Value,
) -> ApiResponse<Value> {
    p::setting_set(&state, &token, key, value, now_ms())
}

#[tauri::command]
pub fn dict_list(
    state: State<'_, AppState>,
    token: String,
    dtype: Option<String>,
) -> ApiResponse<Vec<DictItem>> {
    p::dict_list(&state, &token, dtype, now_ms())
}

#[tauri::command]
pub fn dict_upsert(state: State<'_, AppState>, token: String, item: DictItem) -> ApiResponse<i64> {
    p::dict_upsert(&state, &token, item, now_ms())
}

#[tauri::command]
pub fn dict_delete(state: State<'_, AppState>, token: String, id: i64) -> ApiResponse<()> {
    p::dict_delete(&state, &token, id, now_ms())
}

#[tauri::command]
pub fn sw_page(
    state: State<'_, AppState>,
    token: String,
    keyword: Option<String>,
    category: Option<i64>,
    page: i64,
    size: i64,
) -> ApiResponse<Page<SensitiveWord>> {
    p::sw_page(&state, &token, keyword, category, page, size, now_ms())
}

#[tauri::command]
pub fn sw_upsert(
    state: State<'_, AppState>,
    token: String,
    item: SensitiveWord,
) -> ApiResponse<i64> {
    p::sw_upsert(&state, &token, item, now_ms())
}

#[tauri::command]
pub fn sw_delete(state: State<'_, AppState>, token: String, id: i64) -> ApiResponse<()> {
    p::sw_delete(&state, &token, id, now_ms())
}

#[tauri::command]
pub fn sw_import(
    state: State<'_, AppState>,
    token: String,
    text: String,
    category: i64,
) -> ApiResponse<SwImportReport> {
    p::sw_import(&state, &token, text, category, now_ms())
}

#[tauri::command]
pub fn help_page(
    state: State<'_, AppState>,
    token: String,
    category: Option<String>,
    keyword: Option<String>,
) -> ApiResponse<Vec<HelpArticle>> {
    p::help_page(&state, &token, category, keyword, now_ms())
}

#[tauri::command]
pub fn help_upsert(
    state: State<'_, AppState>,
    token: String,
    article: HelpArticle,
) -> ApiResponse<i64> {
    p::help_upsert(&state, &token, article, now_ms())
}

#[tauri::command]
pub fn help_delete(state: State<'_, AppState>, token: String, id: i64) -> ApiResponse<()> {
    p::help_delete(&state, &token, id, now_ms())
}
