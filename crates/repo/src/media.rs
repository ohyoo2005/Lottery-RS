//! 大屏素材仓储：背景图、背景音乐、抽奖音效。
//!
//! 只接受按文件头识别出的图片/音频格式，不信任前端给出的类型与扩展名。

use crate::common::{audit_tx, begin, dberr, Actor, R};
use lottery_core::{CoreError, ErrorCode};
use rusqlite::{params, Connection};
use serde_json::json;

/// 背景图上限（前端会先压缩到 1920px）。
pub const MAX_IMAGE_BYTES: usize = 2 * 1024 * 1024;
/// 单个音频上限。
pub const MAX_AUDIO_BYTES: usize = 3 * 1024 * 1024;

pub const KINDS: &[&str] = &["stage_background", "bgm", "sfx_spin", "sfx_win"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    pub kind: String,
    pub mime: String,
    pub data: Vec<u8>,
}

fn bad(msg: &str) -> CoreError {
    CoreError::with_msg(ErrorCode::InvalidParam, msg)
}

fn check_kind(kind: &str) -> R<()> {
    if KINDS.contains(&kind) {
        Ok(())
    } else {
        Err(bad("素材类型不存在，请刷新页面后重试。"))
    }
}

fn image_mime(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if b.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some("image/png")
    } else {
        None
    }
}

fn audio_mime(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(b"ID3") || (b.len() > 2 && b[0] == 0xFF && b[1] & 0xE0 == 0xE0 && b[1] != 0xFF)
    {
        // JPEG 以 FF D8 开头，D8 的高三位不全为 1，不会误判
        Some("audio/mpeg")
    } else if b.len() > 12 && b.starts_with(b"RIFF") && &b[8..12] == b"WAVE" {
        Some("audio/wav")
    } else if b.starts_with(b"OggS") {
        Some("audio/ogg")
    } else {
        None
    }
}

/// 保存（覆盖）一个素材。
pub fn set(conn: &mut Connection, who: Actor<'_>, kind: &str, data: &[u8], now: i64) -> R<()> {
    check_kind(kind)?;
    let mime = if kind == "stage_background" {
        if data.len() > MAX_IMAGE_BYTES {
            return Err(bad("背景图超过 2MB，请换一张更小的图片后重试。"));
        }
        image_mime(data).ok_or_else(|| bad("背景图只支持 JPG 或 PNG，请更换文件后重试。"))?
    } else {
        if data.len() > MAX_AUDIO_BYTES {
            return Err(bad("音频超过 3MB，请剪短或压缩后重试。"));
        }
        audio_mime(data).ok_or_else(|| bad("音频只支持 MP3、WAV 或 OGG，请更换文件后重试。"))?
    };
    let tx = begin(conn)?;
    tx.execute(
        "INSERT INTO media_asset(kind, mime, data, updated_by, updated_at) VALUES (?1,?2,?3,?4,?5)
         ON CONFLICT(kind) DO UPDATE SET mime=excluded.mime, data=excluded.data,
             updated_by=excluded.updated_by, updated_at=excluded.updated_at",
        params![kind, mime, data, who.username, now],
    )
    .map_err(dberr)?;
    audit_tx(
        &tx,
        now,
        who,
        "MEDIA_UPDATE",
        "media",
        kind,
        json!({"kind": kind, "bytes": data.len()}),
    )?;
    tx.commit().map_err(dberr)
}

/// 删除素材（不存在时静默成功）。
pub fn remove(conn: &mut Connection, who: Actor<'_>, kind: &str, now: i64) -> R<()> {
    check_kind(kind)?;
    let tx = begin(conn)?;
    let n = tx
        .execute("DELETE FROM media_asset WHERE kind=?1", params![kind])
        .map_err(dberr)?;
    if n > 0 {
        audit_tx(
            &tx,
            now,
            who,
            "MEDIA_REMOVE",
            "media",
            kind,
            json!({"kind": kind}),
        )?;
    }
    tx.commit().map_err(dberr)
}

/// 读取全部素材。
pub fn all(conn: &Connection) -> R<Vec<Asset>> {
    let mut st = conn
        .prepare("SELECT kind, mime, data FROM media_asset ORDER BY kind")
        .map_err(dberr)?;
    let rows = st
        .query_map([], |r| {
            Ok(Asset {
                kind: r.get(0)?,
                mime: r.get(1)?,
                data: r.get(2)?,
            })
        })
        .map_err(dberr)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(dberr)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{db, WHO};

    const JPG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 0, 0, 0xFF, 0xD9];

    #[test]
    fn set_replace_remove_round_trip() {
        let mut c = db();
        set(&mut c, WHO, "stage_background", JPG, 1).unwrap();
        set(&mut c, WHO, "bgm", b"ID3\x03\x00audio", 2).unwrap();
        set(&mut c, WHO, "sfx_win", b"RIFF\0\0\0\0WAVEfmt ", 3).unwrap();
        set(&mut c, WHO, "sfx_spin", b"OggS\0\0", 4).unwrap();
        let a = all(&c).unwrap();
        assert_eq!(a.len(), 4);
        assert_eq!(
            a.iter()
                .find(|x| x.kind == "stage_background")
                .unwrap()
                .mime,
            "image/jpeg"
        );
        remove(&mut c, WHO, "bgm", 5).unwrap();
        remove(&mut c, WHO, "bgm", 6).unwrap();
        assert_eq!(all(&c).unwrap().len(), 3);
    }

    #[test]
    fn rejects_wrong_format_size_and_kind() {
        let mut c = db();
        assert!(set(&mut c, WHO, "other", JPG, 1).is_err());
        assert!(set(&mut c, WHO, "stage_background", b"<svg/>", 1).is_err());
        assert!(set(&mut c, WHO, "bgm", JPG, 1).is_err());
        let mut big = JPG.to_vec();
        big.resize(MAX_IMAGE_BYTES + 1, 0);
        assert!(set(&mut c, WHO, "stage_background", &big, 1).is_err());
        let mut a = b"ID3".to_vec();
        a.resize(MAX_AUDIO_BYTES + 1, 0);
        assert!(set(&mut c, WHO, "bgm", &a, 1).is_err());
        assert!(all(&c).unwrap().is_empty());
    }
}
