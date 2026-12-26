//! 备份与恢复（§15.3、§10.2-J，红线 A3）。
//!
//! - 在线备份：`VACUUM INTO` 生成一致性副本（含 WAL 内容），记录 sha256，可选口令加密（AES-256-GCM + argon2id）；
//! - 恢复前**必先**做“恢复前备份”；恢复用 SQLite 在线备份 API 覆盖当前库，失败则按恢复前备份回滚（E5009）；
//! - 恢复后保留“本机现有备份记录”（备份库里的记录是旧的，不能丢掉新备份的索引）；
//! - 磁盘剩余不足时阻断写（D2）。备份口令不落库、不进日志、不进审计。

use crate::common::{audit_tx, begin, dberr, Actor, R};
use crate::{migrate, MIGRATIONS};
use lottery_core::constants::{BACKUP_KEEP_AUTO, BACKUP_KEEP_MANUAL};
use lottery_core::crypto::{is_encrypted_backup, open_backup, seal_backup};
use lottery_core::{CoreError, ErrorCode};
use rusqlite::{backup::Backup, params, Connection, OpenFlags, OptionalExtension};
use serde::Serialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// 备份类型（backup_record.kind）。
pub const KIND_MANUAL: i64 = 0;
pub const KIND_AUTO_START: i64 = 1;
pub const KIND_AUTO_ROUND: i64 = 2;
pub const KIND_AUTO_DAILY: i64 = 3;
/// 恢复前/重置前的保护性备份（按自动备份保留策略滚动）。
pub const KIND_PROTECT: i64 = 4;

pub const ST_NORMAL: i64 = 1;
/// 已超出保留策略、等待清理。
pub const ST_EXPIRED: i64 = 2;

/// D2：磁盘剩余低于此值（500MB）阻断写。
pub use lottery_core::constants::MIN_FREE_DISK_BYTES as MIN_FREE_BYTES;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupRecord {
    pub id: i64,
    pub created_at: i64,
    pub kind: i64,
    pub file_path: String,
    pub file_size: i64,
    pub sha256: String,
    pub schema_version: i64,
    pub is_encrypted: bool,
    pub rows_summary: serde_json::Value,
    pub status: i64,
    pub remark: String,
    /// 文件当前是否还在磁盘上。
    pub file_exists: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VerifyReport {
    pub sha_ok: Option<bool>,
    pub integrity_ok: bool,
    pub schema_version: i64,
    pub encrypted: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreReport {
    pub schema_version: i64,
    pub protect_backup_id: i64,
    pub rows: serde_json::Value,
}

fn fail(code: ErrorCode, msg: &str) -> CoreError {
    CoreError::with_msg(code, msg)
}

fn io(_: std::io::Error) -> CoreError {
    CoreError::new(ErrorCode::IoFailure)
}

/// 磁盘剩余空间（字节）；无法读取时返回 `None`（不据此阻断）。
pub fn free_space(dir: &Path) -> Option<u64> {
    fs2::available_space(dir).ok()
}

/// D2 守卫：剩余空间低于 `min_free` 返回 E1007。
pub fn ensure_free(dir: &Path, min_free: u64) -> R<()> {
    match free_space(dir) {
        Some(f) if f < min_free => Err(CoreError::new(ErrorCode::DiskFull)),
        _ => Ok(()),
    }
}

fn sha_hex(b: &[u8]) -> String {
    hex::encode(Sha256::digest(b))
}

fn current_schema(conn: &Connection) -> R<i64> {
    conn.query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(dberr)
}

const SUMMARY_TABLES: &[&str] = &[
    "participant",
    "activity",
    "draw_round",
    "win_record",
    "audit_log",
];

fn rows_summary(conn: &Connection) -> R<serde_json::Value> {
    let mut m = serde_json::Map::new();
    for t in SUMMARY_TABLES {
        let n: i64 = conn
            .query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get(0))
            .map_err(dberr)?;
        m.insert((*t).to_string(), json!(n));
    }
    Ok(serde_json::Value::Object(m))
}

fn row_to_record(r: &rusqlite::Row<'_>) -> rusqlite::Result<BackupRecord> {
    let path: String = r.get(3)?;
    let summary: String = r.get(8)?;
    Ok(BackupRecord {
        id: r.get(0)?,
        created_at: r.get(1)?,
        kind: r.get(2)?,
        file_exists: Path::new(&path).is_file(),
        file_path: path,
        file_size: r.get(4)?,
        sha256: r.get(5)?,
        schema_version: r.get(6)?,
        is_encrypted: r.get::<_, i64>(7)? == 1,
        rows_summary: serde_json::from_str(&summary).unwrap_or_default(),
        status: r.get(9)?,
        remark: r.get(10)?,
    })
}

const SEL: &str = "SELECT id, created_at, kind, file_path, file_size, sha256, schema_version, is_encrypted, rows_summary, status, remark FROM backup_record";

pub fn list(conn: &Connection) -> R<Vec<BackupRecord>> {
    let mut st = conn
        .prepare(&format!("{SEL} ORDER BY id DESC"))
        .map_err(dberr)?;
    let v = st
        .query_map([], row_to_record)
        .map_err(dberr)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(dberr)?;
    Ok(v)
}

/// 创建备份。`passphrase=Some` 时加密（扩展名 `.lrsbak`，否则 `.db`）。
/// `min_free` 为磁盘保护阈值（生产用 [`MIN_FREE_BYTES`]）。返回备份记录 id。
#[allow(clippy::too_many_arguments)]
pub fn create(
    conn: &mut Connection,
    who: Actor<'_>,
    dir: &Path,
    kind: i64,
    passphrase: Option<&str>,
    remark: &str,
    min_free: u64,
    now: i64,
) -> R<i64> {
    fs::create_dir_all(dir).map_err(io)?;
    ensure_free(dir, min_free)?;
    // VACUUM INTO 目标不能已存在
    let tmp = dir.join(format!(".tmp-{now}-{}.db", std::process::id()));
    let _ = fs::remove_file(&tmp);
    let tmp_str = tmp
        .to_str()
        .ok_or_else(|| CoreError::new(ErrorCode::IoFailure))?;
    conn.execute("VACUUM INTO ?1", params![tmp_str])
        .map_err(dberr)?;
    let raw = fs::read(&tmp).map_err(io);
    let _ = fs::remove_file(&tmp);
    let raw = raw?;
    let summary = rows_summary(conn)?;
    let schema = current_schema(conn)?;
    let (bytes, ext, enc) = match passphrase {
        Some(p) => (seal_backup(p, &raw)?, "lrsbak", 1),
        None => (raw, "db", 0),
    };
    let mut path = dir.join(format!("lottery-k{kind}-{now}.{ext}"));
    let mut n = 1;
    while path.exists() {
        path = dir.join(format!("lottery-k{kind}-{now}-{n}.{ext}"));
        n += 1;
    }
    fs::write(&path, &bytes).map_err(io)?;
    private_perms(&path);
    let sha = sha_hex(&bytes);
    let mirror = mirror_copy(conn, &path);
    let tx = begin(conn)?;
    tx.execute(
        "INSERT INTO backup_record(created_at, kind, file_path, file_size, sha256, schema_version, is_encrypted, rows_summary, status, remark)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,1,?9)",
        params![now, kind, path.to_string_lossy(), bytes.len() as i64, sha, schema, enc, summary.to_string(), remark],
    )
    .map_err(dberr)?;
    let id = tx.last_insert_rowid();
    audit_tx(
        &tx,
        now,
        who,
        "BACKUP_CREATE",
        "backup",
        &id.to_string(),
        json!({"kind": kind, "encrypted": enc == 1, "size": bytes.len(), "mirror": mirror}),
    )?;
    tx.commit().map_err(dberr)?;
    Ok(id)
}

/// 备份文件仅当前用户可读写（unix 0600；Windows 沿用数据目录 ACL）。保护用户数据与商业秘密。
pub fn private_perms(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    let _ = path;
}

/// 备份冗余：把刚生成的备份再复制一份到镜像目录（设置 `data.backup_mirror_dir`）。
/// 返回 "off"（未启用）/ "ok" / "failed"；镜像失败不影响主备份，健康检查会提示。
fn mirror_copy(conn: &Connection, src: &Path) -> &'static str {
    let dir = crate::setting::get_one(conn, "data.backup_mirror_dir")
        .ok()
        .and_then(|v| v.as_str().map(|s| s.trim().to_string()))
        .unwrap_or_default();
    if dir.is_empty() {
        return "off";
    }
    let Some(name) = src.file_name() else {
        return "failed";
    };
    let d = Path::new(&dir);
    if fs::create_dir_all(d).is_err() || fs::copy(src, d.join(name)).is_err() {
        return "failed";
    }
    private_perms(&d.join(name));
    "ok"
}

/// 自动备份（D10）：最多重试 3 次；全部失败返回最后一次错误，由调用方强提示。
pub fn auto(
    conn: &mut Connection,
    who: Actor<'_>,
    dir: &Path,
    kind: i64,
    min_free: u64,
    now: i64,
) -> R<i64> {
    let mut last = CoreError::new(ErrorCode::IoFailure);
    for i in 0..3 {
        match create(conn, who, dir, kind, None, "自动备份", min_free, now + i) {
            Ok(id) => return Ok(id),
            Err(e) => {
                if e.code == ErrorCode::DiskFull {
                    return Err(e); // 重试无意义
                }
                last = e;
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }
    Err(CoreError::with_msg(
        last.code,
        "自动备份失败，请立即手动导出备份到其他磁盘或 U 盘。",
    ))
}

/// 把备份文件还原成一个临时 SQLite 文件并体检。返回（临时库路径，是否加密，sha 是否一致，schema 版本）。
fn open_verified(
    file: &Path,
    passphrase: Option<&str>,
    expect_sha: Option<&str>,
    scratch: &Path,
) -> R<(PathBuf, VerifyReport)> {
    let corrupt = || {
        fail(
            ErrorCode::BackupCorrupt,
            "备份文件校验失败，请更换备份文件后重试。",
        )
    };
    let bytes = fs::read(file).map_err(|_| corrupt())?;
    let sha_ok = expect_sha.map(|s| s == sha_hex(&bytes));
    if sha_ok == Some(false) {
        return Err(corrupt());
    }
    let encrypted = is_encrypted_backup(&bytes);
    let plain = if encrypted {
        let p = passphrase
            .ok_or_else(|| fail(ErrorCode::BackupCorrupt, "这是加密备份，请输入备份口令。"))?;
        open_backup(p, &bytes)?
    } else {
        bytes
    };
    fs::create_dir_all(scratch).map_err(io)?;
    let tmp = scratch.join(format!(
        ".verify-{}-{}.db",
        std::process::id(),
        &sha_hex(&plain)[..12]
    ));
    fs::write(&tmp, &plain).map_err(io)?;
    let check = (|| -> R<i64> {
        let c = Connection::open_with_flags(&tmp, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|_| corrupt())?;
        let res: String = c
            .query_row("PRAGMA integrity_check", [], |r| r.get(0))
            .map_err(|_| corrupt())?;
        if res != "ok" {
            return Err(corrupt());
        }
        // 必须是本系统的库
        c.query_row("SELECT COUNT(*) FROM app_meta", [], |r| r.get::<_, i64>(0))
            .map_err(|_| corrupt())?;
        c.query_row("PRAGMA user_version", [], |r| r.get(0))
            .map_err(|_| corrupt())
    })();
    match check {
        Ok(v) => Ok((
            tmp,
            VerifyReport {
                sha_ok,
                integrity_ok: true,
                schema_version: v,
                encrypted,
            },
        )),
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// 校验备份（哈希 + 试开库 integrity_check）。`record_id` 给定时同时比对记录里的 sha256。
pub fn verify(
    conn: &Connection,
    dir: &Path,
    record_id: Option<i64>,
    file_path: Option<&str>,
    passphrase: Option<&str>,
) -> R<VerifyReport> {
    let (path, sha) = match (record_id, file_path) {
        (Some(id), _) => {
            let (p, s): (String, String) = conn
                .query_row(
                    "SELECT file_path, sha256 FROM backup_record WHERE id=?1",
                    params![id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .map_err(dberr)?
                .ok_or_else(|| CoreError::new(ErrorCode::NotFound))?;
            (PathBuf::from(p), Some(s))
        }
        (None, Some(p)) => (PathBuf::from(p), None),
        _ => return Err(CoreError::new(ErrorCode::InvalidParam)),
    };
    let (tmp, rep) = open_verified(&path, passphrase, sha.as_deref(), dir)?;
    let _ = fs::remove_file(&tmp);
    Ok(rep)
}

/// 恢复备份（红线 A3：先做恢复前备份）。`confirm_text` 必须为 `RESTORE`（E1006）。
#[allow(clippy::too_many_arguments)]
pub fn restore(
    conn: &mut Connection,
    who: Actor<'_>,
    dir: &Path,
    file_path: &str,
    passphrase: Option<&str>,
    confirm_text: &str,
    min_free: u64,
    now: i64,
) -> R<RestoreReport> {
    if confirm_text != "RESTORE" {
        return Err(CoreError::new(ErrorCode::ConfirmMismatch));
    }
    let src_path = Path::new(file_path);
    // 记录里有对应文件时顺带比对 sha
    let expect: Option<String> = conn
        .query_row(
            "SELECT sha256 FROM backup_record WHERE file_path=?1",
            params![file_path],
            |r| r.get(0),
        )
        .optional()
        .map_err(dberr)?;
    let (tmp, rep) = open_verified(src_path, passphrase, expect.as_deref(), dir)?;
    let result = (|| -> R<RestoreReport> {
        let current_max = MIGRATIONS.last().map(|m| m.version as i64).unwrap_or(0);
        if rep.schema_version > current_max {
            return Err(fail(
                ErrorCode::BackupVersion,
                "备份来自更新版本的程序，当前版本无法恢复。请升级程序后再恢复。",
            ));
        }
        // 1) 恢复前备份（失败则不动现有数据）
        let protect = create(
            conn,
            who,
            dir,
            KIND_PROTECT,
            None,
            "恢复前自动备份",
            min_free,
            now,
        )?;
        let protect_path: String = conn
            .query_row(
                "SELECT file_path FROM backup_record WHERE id=?1",
                params![protect],
                |r| r.get(0),
            )
            .map_err(dberr)?;
        // 2) 保存本机备份索引
        let keep = list(conn)?;
        // 3) 覆盖
        let copied = copy_into(conn, &tmp);
        if copied.is_err() {
            // 回滚到恢复前状态（E5009）
            let _ = copy_into(conn, Path::new(&protect_path));
            reindex(conn, &keep);
            return Err(fail(
                ErrorCode::RestoreFailed,
                "备份恢复中途失败，系统已回滚到恢复前状态，请更换备份后重试。",
            ));
        }
        // 4) 旧版备份升级到当前库结构
        if let Err(e) = migrate(conn, MIGRATIONS) {
            let _ = copy_into(conn, Path::new(&protect_path));
            reindex(conn, &keep);
            let _ = e;
            return Err(fail(
                ErrorCode::RestoreFailed,
                "备份恢复后升级数据库失败，系统已回滚到恢复前状态，请更换备份后重试。",
            ));
        }
        reindex(conn, &keep);
        let rows = rows_summary(conn)?;
        let tx = begin(conn)?;
        audit_tx(
            &tx,
            now,
            who,
            "BACKUP_RESTORE",
            "backup",
            "",
            json!({"schemaVersion": rep.schema_version, "protectBackupId": protect, "rows": rows}),
        )?;
        tx.commit().map_err(dberr)?;
        Ok(RestoreReport {
            schema_version: rep.schema_version,
            protect_backup_id: protect,
            rows,
        })
    })();
    let _ = fs::remove_file(&tmp);
    result
}

fn copy_into(dst: &mut Connection, src_file: &Path) -> Result<(), ()> {
    let src =
        Connection::open_with_flags(src_file, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|_| ())?;
    let b = Backup::new(&src, dst).map_err(|_| ())?;
    b.run_to_completion(256, Duration::from_millis(0), None)
        .map_err(|_| ())
}

/// 把恢复前保存的本机备份索引写回（备份库里的 backup_record 是旧的）。
fn reindex(conn: &Connection, keep: &[BackupRecord]) {
    let _ = conn.execute("DELETE FROM backup_record", []);
    for r in keep.iter().rev() {
        let _ = conn.execute(
            "INSERT INTO backup_record(created_at, kind, file_path, file_size, sha256, schema_version, is_encrypted, rows_summary, status, remark)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            params![r.created_at, r.kind, r.file_path, r.file_size, r.sha256, r.schema_version, r.is_encrypted as i64, r.rows_summary.to_string(), r.status, r.remark],
        );
    }
}

/// 按保留策略清理：手动保留 30 份、自动（含保护性）保留 10 份；超出者标记过期并删除文件与记录。返回清理份数。
pub fn prune(conn: &mut Connection, who: Actor<'_>, now: i64) -> R<usize> {
    let all = list(conn)?;
    let mut manual = 0usize;
    let mut auto = 0usize;
    let mut victims: Vec<&BackupRecord> = vec![];
    for r in all.iter().filter(|r| r.status == ST_NORMAL) {
        let (cnt, keep) = if r.kind == KIND_MANUAL {
            (&mut manual, BACKUP_KEEP_MANUAL)
        } else {
            (&mut auto, BACKUP_KEEP_AUTO)
        };
        *cnt += 1;
        if *cnt > keep {
            victims.push(r);
        }
    }
    let tx = begin(conn)?;
    for r in &victims {
        tx.execute(
            "UPDATE backup_record SET status=?1 WHERE id=?2",
            params![ST_EXPIRED, r.id],
        )
        .map_err(dberr)?;
    }
    // 只清 status=2 的记录与文件
    let expired: Vec<(i64, String)> = {
        let mut st = tx
            .prepare("SELECT id, file_path FROM backup_record WHERE status=?1")
            .map_err(dberr)?;
        let v = st
            .query_map(params![ST_EXPIRED], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(dberr)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(dberr)?;
        v
    };
    for (id, p) in &expired {
        let _ = fs::remove_file(p);
        tx.execute("DELETE FROM backup_record WHERE id=?1", params![id])
            .map_err(dberr)?;
    }
    if !expired.is_empty() {
        audit_tx(
            &tx,
            now,
            who,
            "BACKUP_PRUNE",
            "backup",
            "",
            json!({"count": expired.len()}),
        )?;
    }
    tx.commit().map_err(dberr)?;
    Ok(expired.len())
}

/// 最近一次备份的时间（毫秒）；从未备份为 `None`。
pub fn latest_at(conn: &Connection) -> R<Option<i64>> {
    conn.query_row(
        "SELECT MAX(created_at) FROM backup_record WHERE status=1",
        [],
        |r| r.get(0),
    )
    .map_err(dberr)
}

#[cfg(test)]
mod tests;
