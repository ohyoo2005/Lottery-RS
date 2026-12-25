//! M3 轮次与抽奖命令（设计文档 §10.2 E/F/H）。只做守卫与转发，业务全在 repo/core。
//!
//! 权限：轮次增删改与大屏状态 `lottery:control`；冻结/开奖/收束/确认/作废/补抽 `lottery:draw`；
//! 事件流回看 `record:view`；`fairness_verify` 登录即可（任何人都应能复核，红线 F1）。

use crate::auth_cmds::AppState;
use crate::envelope::ApiResponse;
use crate::guard::{authorize, lock_db, run, Access};
use lottery_core::{CoreError, ErrorCode};
use lottery_repo::auth::SessionCtx;
use lottery_repo::common::Actor;
use lottery_repo::common::PageReq;
use lottery_repo::game::{self as gm, Candidate, GameTurn, GameView, OpenReq};
use lottery_repo::round::HonorGroup;
use lottery_repo::round::{
    self as rd, DisplayState, DrawOutcome, EventView, FreezeResult, RoundView, UpsertReq,
    VerifyReport, WinnerView,
};
use rusqlite::Connection;
use serde::Serialize;

type R<T> = Result<T, CoreError>;

fn actor(ctx: &SessionCtx) -> Actor<'_> {
    Actor {
        id: ctx.user.id,
        username: &ctx.user.username,
    }
}

fn read<T: Serialize>(
    s: &AppState,
    token: &str,
    access: Access<'_>,
    now: i64,
    f: impl FnOnce(&Connection) -> R<T>,
) -> ApiResponse<T> {
    run(|| {
        let conn = lock_db(&s.db)?;
        authorize(&conn, token, access, now)?;
        f(&conn)
    })
}

fn write<T: Serialize>(
    s: &AppState,
    token: &str,
    perm: &str,
    now: i64,
    f: impl FnOnce(&mut Connection, Actor<'_>) -> R<T>,
) -> ApiResponse<T> {
    run(|| {
        let mut conn = lock_db(&s.db)?;
        let ctx = authorize(&conn, token, Access::Perm(perm), now)?;
        f(&mut conn, actor(&ctx))
    })
}

const CONTROL: &str = "lottery:control";
const DRAW: &str = "lottery:draw";
/// 只读回看：控制台人员或有查看记录权限的账号（审计员）。
const REVIEW: &[&str] = &[CONTROL, "record:view"];

/// 回看页的活动下拉项：只含 id 与名称，不暴露活动配置。
#[derive(Debug, Serialize)]
pub struct ActivityRef {
    pub id: i64,
    pub name: String,
}

pub fn history_activities(s: &AppState, token: &str, now: i64) -> ApiResponse<Vec<ActivityRef>> {
    read(s, token, Access::AnyPerm(REVIEW), now, |c| {
        let size = 100;
        let p = lottery_repo::activity::page(c, None, None, PageReq { page: 1, size })?;
        Ok(p.items
            .into_iter()
            .map(|a| ActivityRef {
                id: a.id,
                name: a.name,
            })
            .collect())
    })
}

pub fn round_list(
    s: &AppState,
    token: &str,
    activity_id: i64,
    now: i64,
) -> ApiResponse<Vec<RoundView>> {
    read(s, token, Access::AnyPerm(REVIEW), now, |c| {
        rd::list(c, activity_id)
    })
}

pub fn round_get(s: &AppState, token: &str, id: i64, now: i64) -> ApiResponse<RoundView> {
    read(s, token, Access::Perm(CONTROL), now, |c| rd::get(c, id))
}

pub fn round_upsert(s: &AppState, token: &str, req: UpsertReq, now: i64) -> ApiResponse<i64> {
    write(s, token, CONTROL, now, |c, a| rd::upsert(c, a, &req, now))
}

pub fn round_delete(s: &AppState, token: &str, id: i64, now: i64) -> ApiResponse<()> {
    write(s, token, CONTROL, now, |c, a| rd::delete(c, a, id, now))
}

/// D2：磁盘剩余不足 500MB 时阻断抽奖类写操作（备份目录未设置时不检查）。
pub fn disk_guard(s: &AppState) -> R<()> {
    let d = s
        .backup_dir
        .lock()
        .map_err(|_| CoreError::new(ErrorCode::WindowFailed))?
        .clone();
    match d {
        Some(d) => lottery_repo::sys::write_guard(&d),
        None => Ok(()),
    }
}

pub fn round_freeze(s: &AppState, token: &str, id: i64, now: i64) -> ApiResponse<FreezeResult> {
    if let Err(e) = disk_guard(s) {
        return ApiResponse::err(&e);
    }
    write(s, token, DRAW, now, |c, a| rd::freeze(c, a, id, now))
}

pub fn round_unfreeze(s: &AppState, token: &str, id: i64, now: i64) -> ApiResponse<()> {
    write(s, token, DRAW, now, |c, a| rd::unfreeze(c, a, id, now))
}

pub fn round_start(s: &AppState, token: &str, id: i64, now: i64) -> ApiResponse<()> {
    write(s, token, DRAW, now, |c, a| rd::start(c, a, id, now))
}

pub fn round_draw(s: &AppState, token: &str, id: i64, now: i64) -> ApiResponse<DrawOutcome> {
    if let Err(e) = disk_guard(s) {
        return ApiResponse::err(&e);
    }
    write(s, token, DRAW, now, |c, a| rd::draw(c, a, id, now))
}

pub fn round_finish(s: &AppState, token: &str, id: i64, now: i64) -> ApiResponse<()> {
    write(s, token, DRAW, now, |c, a| rd::finish(c, a, id, now))
}

pub fn round_confirm(s: &AppState, token: &str, id: i64, now: i64) -> ApiResponse<()> {
    write(s, token, DRAW, now, |c, a| rd::confirm(c, a, id, now))
}

pub fn round_void(s: &AppState, token: &str, id: i64, reason: String, now: i64) -> ApiResponse<()> {
    write(s, token, DRAW, now, |c, a| rd::void(c, a, id, &reason, now))
}

pub fn round_redraw(
    s: &AppState,
    token: &str,
    base_round_id: i64,
    reason: String,
    batch_size: i64,
    now: i64,
) -> ApiResponse<i64> {
    write(s, token, DRAW, now, |c, a| {
        rd::redraw(c, a, base_round_id, &reason, batch_size, now)
    })
}

/// 本轮中奖名单（大屏回看/管理端表格；不含手机号）。
pub fn round_winners(s: &AppState, token: &str, id: i64, now: i64) -> ApiResponse<Vec<WinnerView>> {
    read(s, token, Access::AnyPerm(REVIEW), now, |c| {
        rd::winners(c, id, true)
    })
}

pub fn honor_roll(
    s: &AppState,
    token: &str,
    activity_id: i64,
    now: i64,
) -> ApiResponse<Vec<HonorGroup>> {
    read(s, token, Access::Perm(CONTROL), now, |c| {
        rd::honor_roll(c, activity_id)
    })
}

// ───────── 抽奖品 ─────────

pub fn game_open(s: &AppState, token: &str, req: OpenReq, now: i64) -> ApiResponse<i64> {
    if let Err(e) = disk_guard(s) {
        return ApiResponse::err(&e);
    }
    write(s, token, DRAW, now, |c, a| gm::open(c, a, &req, now))
}

pub fn game_latest(
    s: &AppState,
    token: &str,
    activity_id: i64,
    now: i64,
) -> ApiResponse<Option<GameView>> {
    read(s, token, Access::Perm(CONTROL), now, |c| {
        gm::latest(c, activity_id)
    })
}

pub fn game_candidates(
    s: &AppState,
    token: &str,
    id: i64,
    keyword: &str,
    now: i64,
) -> ApiResponse<Vec<Candidate>> {
    read(s, token, Access::Perm(CONTROL), now, |c| {
        gm::candidates(c, id, keyword, 20)
    })
}

pub fn game_turn(
    s: &AppState,
    token: &str,
    id: i64,
    participant_id: i64,
    now: i64,
) -> ApiResponse<GameTurn> {
    if let Err(e) = disk_guard(s) {
        return ApiResponse::err(&e);
    }
    write(s, token, DRAW, now, |c, a| {
        gm::turn(c, a, id, participant_id, now)
    })
}

pub fn game_close(s: &AppState, token: &str, id: i64, now: i64) -> ApiResponse<()> {
    write(s, token, DRAW, now, |c, a| gm::close(c, a, id, now))
}

pub fn game_void(s: &AppState, token: &str, id: i64, reason: String, now: i64) -> ApiResponse<()> {
    write(s, token, DRAW, now, |c, a| gm::void(c, a, id, &reason, now))
}

/// 大屏与预览共用（红线 U3）：窗口类型只影响展示位置，数据完全相同。
pub fn display_state_get(
    s: &AppState,
    token: &str,
    activity_id: i64,
    now: i64,
) -> ApiResponse<DisplayState> {
    read(s, token, Access::Perm(CONTROL), now, |c| {
        rd::display_state(c, activity_id)
    })
}

pub fn draw_event_list(
    s: &AppState,
    token: &str,
    round_id: i64,
    now: i64,
) -> ApiResponse<Vec<EventView>> {
    read(s, token, Access::Perm("record:view"), now, |c| {
        rd::events(c, round_id)
    })
}

/// 复算验证。因会写一条审计（FAIRNESS_VERIFY），走写路径但只要求登录态。
pub fn fairness_verify(
    s: &AppState,
    token: &str,
    round_id: i64,
    now: i64,
) -> ApiResponse<VerifyReport> {
    run(|| {
        let mut conn = lock_db(&s.db)?;
        let ctx = authorize(&conn, token, Access::Session, now)?;
        if ctx.user.must_change_pwd {
            return Err(CoreError::new(ErrorCode::MustChangePwd));
        }
        rd::verify(&mut conn, actor(&ctx), round_id, now)
    })
}

/// 启动扫描：仍处于“开奖中”的轮次（§11.5 崩溃恢复）。
pub fn round_unfinished(s: &AppState, token: &str, now: i64) -> ApiResponse<Vec<RoundView>> {
    read(s, token, Access::Perm(CONTROL), now, rd::unfinished)
}

/// 校验“大屏控制”权限（打开大屏/预览窗口前由壳层调用）。
pub fn require_control(s: &AppState, token: &str, now: i64) -> ApiResponse<()> {
    read(s, token, Access::Perm(CONTROL), now, |_| Ok(()))
}

#[cfg(test)]
mod tests;
