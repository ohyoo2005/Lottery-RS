//! 大屏素材与音效设置命令。
//!
//! `stage_assets_get` 不要求令牌：大屏窗口不持有令牌，且这里只有图片、音频和显示开关，不含任何个人信息。

use crate::envelope::ApiResponse;
use crate::guard::{authorize, lock_db, run, Access};
use crate::AppState;
use data_encoding::BASE64;
use lottery_core::{CoreError, ErrorCode};
use lottery_repo::common::Actor;
use lottery_repo::{media, setting};
use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetDto {
    pub kind: String,
    pub mime: String,
    pub data_base64: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StageAssets {
    pub assets: Vec<AssetDto>,
    pub sfx_enabled: bool,
    pub sfx_theme: String,
    pub music_enabled: bool,
    pub volume: i64,
    pub spin_secs: i64,
    pub show_department: bool,
    pub show_remaining: bool,
    pub show_round_info: bool,
}

pub fn stage_assets_get(s: &AppState) -> ApiResponse<StageAssets> {
    run(|| {
        let conn = lock_db(&s.db)?;
        let get = |k: &str| setting::get_one(&conn, k);
        let flag = |k: &str| get(k).map(|v| v == Value::Bool(true));
        let int = |k: &str, d: i64| get(k).map(|v| v.as_i64().unwrap_or(d));
        Ok(StageAssets {
            assets: media::all(&conn)?
                .into_iter()
                .map(|a| AssetDto {
                    kind: a.kind,
                    mime: a.mime,
                    data_base64: BASE64.encode(&a.data),
                })
                .collect(),
            sfx_enabled: flag("display.sfx_enabled")?,
            sfx_theme: get("display.sfx_theme")?
                .as_str()
                .unwrap_or("classic")
                .to_string(),
            music_enabled: flag("display.music_enabled")?,
            volume: int("display.music_volume", 60)?,
            spin_secs: int("draw.spin_min_secs", 4)?,
            show_department: flag("display.show_department")?,
            show_remaining: flag("display.show_prize_remaining")?,
            show_round_info: flag("display.show_round_info")?,
        })
    })
}

/// 现场开关：大屏上是否显示轮次信息行、名额计数。只改这两项显示开关，抽奖操作员即可使用。
pub fn stage_view_set(
    s: &AppState,
    token: &str,
    show_round_info: bool,
    show_remaining: bool,
    now: i64,
) -> ApiResponse<()> {
    run(|| {
        let mut conn = lock_db(&s.db)?;
        let ctx = authorize(&conn, token, Access::Perm("lottery:draw"), now)?;
        let who = Actor {
            id: ctx.user.id,
            username: &ctx.user.username,
        };
        for (key, on) in [
            ("display.show_round_info", show_round_info),
            ("display.show_prize_remaining", show_remaining),
        ] {
            if setting::get_one(&conn, key)? != Value::Bool(on) {
                setting::set(&mut conn, who, key, &Value::Bool(on), now)?;
            }
        }
        Ok(())
    })
}

pub fn media_set(
    s: &AppState,
    token: &str,
    kind: &str,
    data_base64: &str,
    now: i64,
) -> ApiResponse<()> {
    run(|| {
        // 先限长再解码，避免超大输入占用内存
        if data_base64.len() > media::MAX_AUDIO_BYTES / 3 * 4 + 8 {
            return Err(CoreError::with_msg(
                ErrorCode::InvalidParam,
                "文件过大，请压缩后重试（背景图 ≤ 2MB，音频 ≤ 3MB）。",
            ));
        }
        let bytes = BASE64.decode(data_base64.as_bytes()).map_err(|_| {
            CoreError::with_msg(
                ErrorCode::InvalidParam,
                "文件内容无法读取，请重新选择文件。",
            )
        })?;
        let mut conn = lock_db(&s.db)?;
        let ctx = authorize(&conn, token, Access::Perm("setting:edit"), now)?;
        media::set(
            &mut conn,
            Actor {
                id: ctx.user.id,
                username: &ctx.user.username,
            },
            kind,
            &bytes,
            now,
        )
    })
}

pub fn media_remove(s: &AppState, token: &str, kind: &str, now: i64) -> ApiResponse<()> {
    run(|| {
        let mut conn = lock_db(&s.db)?;
        let ctx = authorize(&conn, token, Access::Perm("setting:edit"), now)?;
        media::remove(
            &mut conn,
            Actor {
                id: ctx.user.id,
                username: &ctx.user.username,
            },
            kind,
            now,
        )
    })
}
