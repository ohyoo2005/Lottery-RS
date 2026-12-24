//! M2 筹备类命令（设计文档 §10.2 B/C/D/K）：名单、奖项、活动、策略、设置、字典、敏感词、帮助。
//!
//! 本层只做：令牌/权限守卫 → 取库锁与主密钥 → 调 repo → 纯 JSON 返回（红线 T4）。
//! 二进制（xlsx/图片）一律 base64 字符串进出。

use crate::auth_cmds::AppState;
use crate::envelope::ApiResponse;
use crate::guard::{authorize, lock_db, permission_denied, run, Access};
use data_encoding::BASE64;
use lottery_core::activity::Action;
use lottery_core::crypto::MasterKey;
use lottery_core::permission::has_permission;
use lottery_core::{CoreError, ErrorCode};
use lottery_repo::activity::{
    self as act, ActivityDetail, ActivityReq, ActivityView, BindReq, PoolMember, StatusChange,
};
use lottery_repo::auth::SessionCtx;
use lottery_repo::common::{Actor, Page, PageReq};
use lottery_repo::participant::{
    self as pt, Filter, ImportOptions, ImportReport, ParticipantView, UpsertReq,
};
use lottery_repo::prize::{self as pz, PrizeReq, PrizeView};
use lottery_repo::rule::{self, RuleView, SetReq};
use lottery_repo::setting;
use lottery_repo::support::{self as sup, DictItem, HelpArticle, SensitiveWord, SwImportReport};
use rusqlite::Connection;
use serde::Serialize;
use serde_json::{Map, Value};

type R<T> = Result<T, CoreError>;

/// 单个上传文件的 base64 长度上限（约 22MB 原文件）。
const MAX_B64: usize = 30 * 1024 * 1024;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileDto {
    pub mime: &'static str,
    pub data_base64: String,
}

const XLSX_MIME: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

fn xlsx(bytes: Vec<u8>) -> FileDto {
    FileDto {
        mime: XLSX_MIME,
        data_base64: BASE64.encode(&bytes),
    }
}

fn decode(b64: &str) -> R<Vec<u8>> {
    if b64.len() > MAX_B64 {
        return Err(CoreError::with_msg(
            ErrorCode::ImportTooLarge,
            "文件过大，请压缩或拆分后重试。",
        ));
    }
    BASE64.decode(b64.trim().as_bytes()).map_err(|_| {
        CoreError::with_msg(
            ErrorCode::InvalidParam,
            "上传的文件内容无法识别，请重新选择文件。",
        )
    })
}

fn actor(ctx: &SessionCtx) -> Actor<'_> {
    Actor {
        id: ctx.user.id,
        username: &ctx.user.username,
    }
}

fn master_key(state: &AppState) -> R<Option<MasterKey>> {
    state
        .master_key
        .lock()
        .map(|g| *g)
        .map_err(|_| CoreError::new(ErrorCode::WindowFailed))
}

fn read<T: Serialize>(
    state: &AppState,
    token: &str,
    access: Access<'_>,
    now: i64,
    f: impl FnOnce(&Connection, &SessionCtx) -> R<T>,
) -> ApiResponse<T> {
    run(|| {
        let conn = lock_db(&state.db)?;
        let ctx = authorize(&conn, token, access, now)?;
        f(&conn, &ctx)
    })
}

fn write<T: Serialize>(
    state: &AppState,
    token: &str,
    access: Access<'_>,
    now: i64,
    f: impl FnOnce(&mut Connection, &SessionCtx, Option<MasterKey>) -> R<T>,
) -> ApiResponse<T> {
    run(|| {
        let key = master_key(state)?;
        let mut conn = lock_db(&state.db)?;
        let ctx = authorize(&conn, token, access, now)?;
        f(&mut conn, &ctx, key)
    })
}

fn need(ctx: &SessionCtx, perm: &str) -> R<()> {
    if has_permission(&ctx.permissions, perm) {
        Ok(())
    } else {
        Err(permission_denied(perm))
    }
}

// ───────────────────────── B. 名单 ─────────────────────────

pub fn participant_page(
    s: &AppState,
    token: &str,
    filter: Filter,
    page: i64,
    size: i64,
    now: i64,
) -> ApiResponse<Page<ParticipantView>> {
    read(s, token, Access::Perm("participant:manage"), now, |c, _| {
        pt::page(c, &filter, PageReq { page, size })
    })
}

pub fn participant_get(
    s: &AppState,
    token: &str,
    id: i64,
    now: i64,
) -> ApiResponse<ParticipantView> {
    read(s, token, Access::Perm("participant:manage"), now, |c, _| {
        pt::get(c, id)
    })
}

pub fn participant_upsert(s: &AppState, token: &str, req: UpsertReq, now: i64) -> ApiResponse<i64> {
    let perm = if req.id.is_none() {
        "participant:create"
    } else {
        "participant:edit"
    };
    write(s, token, Access::Perm(perm), now, |c, ctx, key| {
        pt::upsert(c, actor(ctx), key.as_ref(), &req, now)
    })
}

pub fn participant_soft_delete(
    s: &AppState,
    token: &str,
    ids: Vec<i64>,
    now: i64,
) -> ApiResponse<usize> {
    write(
        s,
        token,
        Access::Perm("participant:delete"),
        now,
        |c, ctx, _| pt::soft_delete(c, actor(ctx), &ids, now),
    )
}

pub fn participant_restore(
    s: &AppState,
    token: &str,
    ids: Vec<i64>,
    now: i64,
) -> ApiResponse<usize> {
    write(
        s,
        token,
        Access::Perm("participant:delete"),
        now,
        |c, ctx, _| pt::restore(c, actor(ctx), &ids, now),
    )
}

pub fn participant_purge(
    s: &AppState,
    token: &str,
    ids: Vec<i64>,
    confirm_text: String,
    reason: String,
    now: i64,
) -> ApiResponse<usize> {
    write(
        s,
        token,
        Access::Perm("participant:delete"),
        now,
        |c, ctx, _| pt::purge(c, actor(ctx), &ids, &confirm_text, &reason, now),
    )
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportDto {
    #[serde(flatten)]
    pub report: ImportReport,
}

pub fn participant_import(
    s: &AppState,
    token: &str,
    data_base64: String,
    options: ImportOptions,
    now: i64,
) -> ApiResponse<ImportDto> {
    // D2（PV-44）：磁盘将满时拒绝大批量写入，避免写到一半失败
    if let Err(e) = crate::round_cmds::disk_guard(s) {
        return ApiResponse::err(&e);
    }
    write(
        s,
        token,
        Access::Perm("participant:import"),
        now,
        |c, ctx, key| {
            let bytes = decode(&data_base64)?;
            pt::import(c, actor(ctx), key.as_ref(), &bytes, &options, now)
                .map(|report| ImportDto { report })
        },
    )
}

pub fn participant_export(
    s: &AppState,
    token: &str,
    filter: Filter,
    mask_phone: bool,
    plain_phone: bool,
    now: i64,
) -> ApiResponse<FileDto> {
    write(
        s,
        token,
        Access::Perm("participant:export"),
        now,
        |c, ctx, key| {
            if plain_phone {
                // 明文导出需要双权限（NFR-10），并在 repo 内强制审计
                need(ctx, "export:plain_phone")?;
            }
            pt::export(
                c,
                actor(ctx),
                key.as_ref(),
                &filter,
                mask_phone,
                plain_phone,
                now,
            )
            .map(xlsx)
        },
    )
}

pub fn participant_template(s: &AppState, token: &str, now: i64) -> ApiResponse<FileDto> {
    read(s, token, Access::Perm("participant:import"), now, |_, _| {
        pt::template().map(xlsx)
    })
}

pub fn participant_photo_set(
    s: &AppState,
    token: &str,
    id: i64,
    data_base64: String,
    now: i64,
) -> ApiResponse<()> {
    write(
        s,
        token,
        Access::Perm("participant:edit"),
        now,
        |c, ctx, _| pt::photo_set(c, actor(ctx), id, &decode(&data_base64)?, now),
    )
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageDto {
    pub mime: &'static str,
    pub data_base64: String,
}

fn image(v: Option<(&'static str, Vec<u8>)>) -> Option<ImageDto> {
    v.map(|(mime, b)| ImageDto {
        mime,
        data_base64: BASE64.encode(&b),
    })
}

pub fn participant_photo_get(
    s: &AppState,
    token: &str,
    id: i64,
    now: i64,
) -> ApiResponse<Option<ImageDto>> {
    read(s, token, Access::Perm("participant:manage"), now, |c, _| {
        pt::photo_get(c, id).map(image)
    })
}

pub fn participant_sort(s: &AppState, token: &str, ids: Vec<i64>, now: i64) -> ApiResponse<()> {
    write(
        s,
        token,
        Access::Perm("participant:edit"),
        now,
        |c, _, _| pt::sort(c, &ids),
    )
}

// ───────────────────────── C. 奖项 ─────────────────────────

pub fn prize_page(
    s: &AppState,
    token: &str,
    keyword: Option<String>,
    enabled: Option<bool>,
    page: i64,
    size: i64,
    now: i64,
) -> ApiResponse<Page<PrizeView>> {
    read(
        s,
        token,
        Access::AnyPerm(&["prize:manage", "activity:edit"]),
        now,
        |c, _| pz::page(c, keyword.as_deref(), enabled, PageReq { page, size }),
    )
}

pub fn prize_upsert(s: &AppState, token: &str, req: PrizeReq, now: i64) -> ApiResponse<i64> {
    let perm = if req.id.is_none() {
        "prize:create"
    } else {
        "prize:edit"
    };
    write(s, token, Access::Perm(perm), now, |c, ctx, _| {
        pz::upsert(c, actor(ctx), &req, now)
    })
}

pub fn prize_delete(s: &AppState, token: &str, id: i64, now: i64) -> ApiResponse<()> {
    write(s, token, Access::Perm("prize:delete"), now, |c, ctx, _| {
        pz::delete(c, actor(ctx), id, now)
    })
}

pub fn prize_icon_set(
    s: &AppState,
    token: &str,
    id: i64,
    data_base64: String,
    now: i64,
) -> ApiResponse<()> {
    write(s, token, Access::Perm("prize:edit"), now, |c, ctx, _| {
        pz::icon_set(c, actor(ctx), id, &decode(&data_base64)?, now)
    })
}

pub fn prize_icon_get(
    s: &AppState,
    token: &str,
    id: i64,
    now: i64,
) -> ApiResponse<Option<ImageDto>> {
    read(s, token, Access::Perm("prize:manage"), now, |c, _| {
        pz::icon_get(c, id).map(image)
    })
}

// ───────────────────────── D. 活动 ─────────────────────────

pub fn activity_page(
    s: &AppState,
    token: &str,
    status: Option<i64>,
    keyword: Option<String>,
    page: i64,
    size: i64,
    now: i64,
) -> ApiResponse<Page<ActivityView>> {
    read(s, token, Access::Perm("lottery:control"), now, |c, _| {
        act::page(c, status, keyword.as_deref(), PageReq { page, size })
    })
}

pub fn activity_get(s: &AppState, token: &str, id: i64, now: i64) -> ApiResponse<ActivityDetail> {
    read(s, token, Access::Perm("lottery:control"), now, |c, _| {
        act::get(c, id)
    })
}

pub fn activity_upsert(s: &AppState, token: &str, req: ActivityReq, now: i64) -> ApiResponse<i64> {
    let perm = if req.id.is_none() {
        "activity:create"
    } else {
        "activity:edit"
    };
    write(s, token, Access::Perm(perm), now, |c, ctx, _| {
        act::upsert(c, actor(ctx), &req, now)
    })
}

pub fn activity_delete(
    s: &AppState,
    token: &str,
    id: i64,
    confirm_text: String,
    now: i64,
) -> ApiResponse<()> {
    write(
        s,
        token,
        Access::Perm("activity:delete"),
        now,
        |c, ctx, _| act::delete(c, actor(ctx), id, &confirm_text, now),
    )
}

pub fn activity_set_status(
    s: &AppState,
    token: &str,
    id: i64,
    action: String,
    now: i64,
) -> ApiResponse<StatusChange> {
    let Some(a) = Action::parse(&action) else {
        return ApiResponse::err(&CoreError::with_msg(
            ErrorCode::InvalidParam,
            "未知的状态操作，请刷新页面后重试。",
        ));
    };
    write(s, token, Access::Perm(a.permission()), now, |c, ctx, _| {
        act::set_status(c, actor(ctx), id, a, now)
    })
}

pub fn activity_prize_bind(s: &AppState, token: &str, req: BindReq, now: i64) -> ApiResponse<i64> {
    write(s, token, Access::Perm("activity:edit"), now, |c, ctx, _| {
        act::prize_bind(c, actor(ctx), &req, now)
    })
}

pub fn activity_prize_update(
    s: &AppState,
    token: &str,
    ap_id: i64,
    total_qty: i64,
    unlock_hint: String,
    now: i64,
) -> ApiResponse<()> {
    write(s, token, Access::Perm("activity:edit"), now, |c, ctx, _| {
        act::prize_update(c, actor(ctx), ap_id, total_qty, &unlock_hint, now)
    })
}

pub fn activity_prize_unbind(s: &AppState, token: &str, ap_id: i64, now: i64) -> ApiResponse<()> {
    write(s, token, Access::Perm("activity:edit"), now, |c, ctx, _| {
        act::prize_unbind(c, actor(ctx), ap_id, now)
    })
}

pub fn activity_prize_sort(
    s: &AppState,
    token: &str,
    activity_id: i64,
    ap_ids: Vec<i64>,
    now: i64,
) -> ApiResponse<()> {
    write(s, token, Access::Perm("activity:edit"), now, |c, _, _| {
        act::prize_sort(c, activity_id, &ap_ids)
    })
}

/// `participant_ids=None` 表示加入名单库内全部未删除人员。
pub fn activity_pool_add(
    s: &AppState,
    token: &str,
    activity_id: i64,
    participant_ids: Option<Vec<i64>>,
    now: i64,
) -> ApiResponse<usize> {
    write(s, token, Access::Perm("activity:edit"), now, |c, ctx, _| {
        act::pool_add(c, actor(ctx), activity_id, participant_ids.as_deref(), now)
    })
}

pub fn activity_pool_remove(
    s: &AppState,
    token: &str,
    activity_id: i64,
    participant_ids: Vec<i64>,
    now: i64,
) -> ApiResponse<usize> {
    write(s, token, Access::Perm("activity:edit"), now, |c, ctx, _| {
        act::pool_remove(c, actor(ctx), activity_id, &participant_ids, now)
    })
}

pub fn activity_pool_page(
    s: &AppState,
    token: &str,
    activity_id: i64,
    keyword: Option<String>,
    page: i64,
    size: i64,
    now: i64,
) -> ApiResponse<Page<PoolMember>> {
    read(s, token, Access::Perm("lottery:control"), now, |c, _| {
        act::pool_page(c, activity_id, keyword.as_deref(), PageReq { page, size })
    })
}

pub fn activity_pool_copy(
    s: &AppState,
    token: &str,
    from_activity_id: i64,
    to_activity_id: i64,
    now: i64,
) -> ApiResponse<usize> {
    write(s, token, Access::Perm("activity:edit"), now, |c, ctx, _| {
        act::pool_copy(c, actor(ctx), from_activity_id, to_activity_id, now)
    })
}

pub fn activity_style_get(s: &AppState, token: &str, id: i64, now: i64) -> ApiResponse<Value> {
    read(s, token, Access::Perm("activity:edit"), now, |c, _| {
        act::style_get(c, id)
    })
}

pub fn activity_style_set(
    s: &AppState,
    token: &str,
    id: i64,
    style: Value,
    now: i64,
) -> ApiResponse<()> {
    write(s, token, Access::Perm("activity:edit"), now, |c, ctx, _| {
        act::style_set(c, actor(ctx), id, &style, now)
    })
}

// ───────────────────────── 策略（内定 / 禁奖） ─────────────────────────

fn rule_perm(rule_type: i64) -> &'static str {
    if rule_type == lottery_core::activity::RULE_FIXED {
        "strategy:fixed"
    } else {
        "strategy:config"
    }
}

pub fn prize_rule_set(s: &AppState, token: &str, req: SetReq, now: i64) -> ApiResponse<Vec<i64>> {
    write(
        s,
        token,
        Access::Perm(rule_perm(req.rule_type)),
        now,
        |c, ctx, _| rule::set(c, actor(ctx), &req, now),
    )
}

pub fn prize_rule_remove(
    s: &AppState,
    token: &str,
    rule_type: i64,
    ids: Vec<i64>,
    reason: String,
    now: i64,
) -> ApiResponse<usize> {
    write(
        s,
        token,
        Access::Perm(rule_perm(rule_type)),
        now,
        |c, ctx, _| rule::remove(c, actor(ctx), rule_type, &ids, &reason, now),
    )
}

/// 列表：指定类型按对应权限；不指定类型时须至少具备其中一种权限，且只返回有权查看的类型。
pub fn prize_rule_list(
    s: &AppState,
    token: &str,
    activity_id: Option<i64>,
    rule_type: Option<i64>,
    now: i64,
) -> ApiResponse<Vec<RuleView>> {
    let access = match rule_type {
        Some(t) => Access::Perm(rule_perm(t)),
        None => Access::Session,
    };
    read(s, token, access, now, |c, ctx| {
        if rule_type.is_none() {
            let (fixed, ban) = (
                has_permission(&ctx.permissions, "strategy:fixed"),
                has_permission(&ctx.permissions, "strategy:config"),
            );
            if ctx.user.must_change_pwd {
                return Err(CoreError::new(ErrorCode::MustChangePwd));
            }
            if !fixed && !ban {
                return Err(permission_denied("strategy:config"));
            }
            let all = rule::list(c, activity_id, None)?;
            return Ok(all
                .into_iter()
                .filter(|r| {
                    if r.rule_type == lottery_core::activity::RULE_FIXED {
                        fixed
                    } else {
                        ban
                    }
                })
                .collect());
        }
        rule::list(c, activity_id, rule_type)
    })
}

// ───────────────────────── K. 设置 / 字典 / 敏感词 / 帮助 ─────────────────────────

pub fn setting_get(
    s: &AppState,
    token: &str,
    scope: Option<String>,
    now: i64,
) -> ApiResponse<Map<String, Value>> {
    read(s, token, Access::Session, now, |c, _| {
        setting::get(c, scope.as_deref())
    })
}

pub fn setting_set(
    s: &AppState,
    token: &str,
    key: String,
    value: Value,
    now: i64,
) -> ApiResponse<Value> {
    write(s, token, Access::Perm("setting:edit"), now, |c, ctx, _| {
        setting::set(c, actor(ctx), &key, &value, now)
    })
}

pub fn dict_list(
    s: &AppState,
    token: &str,
    dtype: Option<String>,
    now: i64,
) -> ApiResponse<Vec<DictItem>> {
    read(s, token, Access::Session, now, |c, _| {
        sup::dict_list(c, dtype.as_deref())
    })
}

pub fn dict_upsert(s: &AppState, token: &str, item: DictItem, now: i64) -> ApiResponse<i64> {
    write(s, token, Access::Perm("dict:edit"), now, |c, ctx, _| {
        sup::dict_upsert(c, actor(ctx), &item, now)
    })
}

pub fn dict_delete(s: &AppState, token: &str, id: i64, now: i64) -> ApiResponse<()> {
    write(s, token, Access::Perm("dict:edit"), now, |c, ctx, _| {
        sup::dict_delete(c, actor(ctx), id, now)
    })
}

pub fn sw_page(
    s: &AppState,
    token: &str,
    keyword: Option<String>,
    category: Option<i64>,
    page: i64,
    size: i64,
    now: i64,
) -> ApiResponse<Page<SensitiveWord>> {
    read(s, token, Access::Perm("sensitive:manage"), now, |c, _| {
        sup::sw_page(c, keyword.as_deref(), category, PageReq { page, size })
    })
}

pub fn sw_upsert(s: &AppState, token: &str, item: SensitiveWord, now: i64) -> ApiResponse<i64> {
    write(
        s,
        token,
        Access::Perm("sensitive:edit"),
        now,
        |c, ctx, _| sup::sw_upsert(c, actor(ctx), &item, now),
    )
}

pub fn sw_delete(s: &AppState, token: &str, id: i64, now: i64) -> ApiResponse<()> {
    write(
        s,
        token,
        Access::Perm("sensitive:edit"),
        now,
        |c, ctx, _| sup::sw_delete(c, actor(ctx), id, now),
    )
}

pub fn sw_import(
    s: &AppState,
    token: &str,
    text: String,
    category: i64,
    now: i64,
) -> ApiResponse<SwImportReport> {
    write(
        s,
        token,
        Access::Perm("sensitive:edit"),
        now,
        |c, ctx, _| sup::sw_import(c, actor(ctx), &text, category, now),
    )
}

pub fn help_page(
    s: &AppState,
    token: &str,
    category: Option<String>,
    keyword: Option<String>,
    now: i64,
) -> ApiResponse<Vec<HelpArticle>> {
    read(s, token, Access::Session, now, |c, _| {
        sup::help_list(c, category.as_deref(), keyword.as_deref())
    })
}

pub fn help_upsert(s: &AppState, token: &str, article: HelpArticle, now: i64) -> ApiResponse<i64> {
    write(s, token, Access::Perm("help:edit"), now, |c, ctx, _| {
        sup::help_upsert(c, actor(ctx), &article, now)
    })
}

pub fn help_delete(s: &AppState, token: &str, id: i64, now: i64) -> ApiResponse<()> {
    write(s, token, Access::Perm("help:edit"), now, |c, ctx, _| {
        sup::help_delete(c, actor(ctx), id, now)
    })
}

#[cfg(test)]
mod tests;
