//! 系统运维：数据重置、健康检查、系统信息、启动自检与损坏自愈（§14 D1/D2/D12，§10.2-J/L）。

use crate::backup::{self, ensure_free, free_space, KIND_PROTECT, MIN_FREE_BYTES};
use crate::common::{audit_tx, begin, dberr, Actor, R};
use crate::open_and_migrate;
use lottery_core::{CoreError, ErrorCode};
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};

// ───────── 数据重置 ─────────

/// 重置范围。`logs` 不支持：审计日志只增（红线 A1，触发器兜底），任何重置都不会清除审计。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResetScope {
    /// 活动、名单池、轮次、中奖记录、策略。保留名单库与奖项库。
    Business,
    /// 业务 + 名单库 + 奖项库。
    All,
}

impl ResetScope {
    pub fn parse(s: &str) -> R<Self> {
        match s {
            "business" => Ok(Self::Business),
            "all" => Ok(Self::All),
            "logs" => Err(CoreError::with_msg(
                ErrorCode::AuditAppendOnly,
                "审计日志只增不改，不能清除。如需清理业务数据，请选择“业务数据”。",
            )),
            _ => Err(CoreError::new(ErrorCode::InvalidParam)),
        }
    }
}

/// 数据重置：`confirm_text` 必须为 `RESET`（E1006），理由必填；**先做保护性备份**（红线 A3）。
#[allow(clippy::too_many_arguments)]
pub fn data_reset(
    conn: &mut Connection,
    who: Actor<'_>,
    backup_dir: &Path,
    scope: ResetScope,
    confirm_text: &str,
    reason: &str,
    min_free: u64,
    now: i64,
) -> R<i64> {
    if confirm_text != "RESET" {
        return Err(CoreError::new(ErrorCode::ConfirmMismatch));
    }
    let reason = reason.trim();
    if reason.is_empty() || reason.chars().count() > 200 {
        return Err(CoreError::with_msg(
            ErrorCode::InvalidParam,
            "请填写重置理由（200 字以内）。",
        ));
    }
    // 抽奖进行中的数据还没有定论，不允许重置
    let busy: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM draw_round WHERE status IN (2,3)",
            [],
            |r| r.get(0),
        )
        .map_err(dberr)?;
    if busy > 0 {
        return Err(CoreError::with_msg(
            ErrorCode::StateConflict,
            format!("还有 {busy} 个轮次处于开奖中或待确认，不能重置。请先在“抽奖控制台”确认或作废这些轮次。"),
        ));
    }
    let protect = backup::create(
        conn,
        who,
        backup_dir,
        KIND_PROTECT,
        None,
        "数据重置前自动备份",
        min_free,
        now,
    )?;
    let tx = begin(conn)?;
    let mut stmts = vec![
        "UPDATE draw_round SET pool_snapshot_id=NULL",
        "DELETE FROM pool_member",
        "DELETE FROM pool_snapshot",
        "DELETE FROM prize_game_turn",
        "DELETE FROM prize_game_item",
        "DELETE FROM prize_game",
        "DELETE FROM win_record",
        "DELETE FROM draw_event",
        "DELETE FROM draw_round",
        "DELETE FROM staff_prize_rule",
        "DELETE FROM activity_member",
        "DELETE FROM activity_prize",
        "DELETE FROM activity",
    ];
    if scope == ResetScope::All {
        stmts.extend(["DELETE FROM participant", "DELETE FROM prize"]);
    }
    for s in stmts {
        tx.execute(s, []).map_err(dberr)?;
    }
    audit_tx(
        &tx,
        now,
        who,
        "DATA_RESET",
        "system",
        "",
        json!({"scope": if scope == ResetScope::All { "all" } else { "business" }, "reason": reason, "protectBackupId": protect}),
    )?;
    tx.commit().map_err(dberr)?;
    Ok(protect)
}

// ───────── 健康检查 / 系统信息 ─────────

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    pub key: &'static str,
    pub label: &'static str,
    /// ok / warn / error
    pub level: &'static str,
    pub detail: String,
}

fn check(
    key: &'static str,
    label: &'static str,
    level: &'static str,
    detail: impl Into<String>,
) -> Check {
    Check {
        key,
        label,
        level,
        detail: detail.into(),
    }
}

const DAY_MS: i64 = 24 * 3600 * 1000;
/// 允许的时钟回拨容差（5 分钟）。
const CLOCK_SLACK_MS: i64 = 5 * 60 * 1000;

/// 健康检查单（红绿灯）。`dir` 为备份目录（用于磁盘检查）；`keyring_degraded` 来自启动信息。
pub fn health(conn: &Connection, dir: &Path, keyring_degraded: bool, now: i64) -> R<Vec<Check>> {
    let mut v = vec![];
    let q: String = conn
        .query_row("PRAGMA quick_check", [], |r| r.get(0))
        .map_err(dberr)?;
    v.push(if q == "ok" {
        check("db", "数据库完整性", "ok", "通过")
    } else {
        check(
            "db",
            "数据库完整性",
            "error",
            "检查未通过，请立即导出数据并联系技术人员",
        )
    });
    let rep = crate::audit::verify_all(conn).map_err(CoreError::from)?;
    v.push(match rep.broken_at {
        None => check(
            "audit",
            "审计链",
            "ok",
            format!("已校验 {} 条，完整", rep.checked),
        ),
        Some(s) => check(
            "audit",
            "审计链",
            "error",
            format!("第 {s} 条处断裂，请保护现场并联系审计人员"),
        ),
    });
    v.push(match backup::latest_at(conn)? {
        None => check("backup", "备份新鲜度", "warn", "尚无备份，请立即创建"),
        Some(t) if now - t > DAY_MS => check(
            "backup",
            "备份新鲜度",
            "warn",
            "最近一次备份超过 24 小时，建议现在备份",
        ),
        Some(_) => check("backup", "备份新鲜度", "ok", "24 小时内有备份"),
    });
    // 备份冗余：配置了镜像目录时，最近一份备份必须同时存在于镜像目录
    let mirror = crate::setting::get_one(conn, "data.backup_mirror_dir")
        .ok()
        .and_then(|x| x.as_str().map(|t| t.trim().to_string()))
        .unwrap_or_default();
    if !mirror.is_empty() {
        let last: Option<String> = conn
            .query_row(
                "SELECT file_path FROM backup_record WHERE status=1 ORDER BY created_at DESC, id DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .ok();
        v.push(
            match last
                .as_deref()
                .and_then(|p| std::path::Path::new(p).file_name().map(|n| n.to_owned()))
            {
                None => check("mirror", "备份冗余", "warn", "已配置镜像目录，但还没有备份"),
                Some(name) if std::path::Path::new(&mirror).join(&name).exists() => {
                    check("mirror", "备份冗余", "ok", "最近备份已同步到镜像目录")
                }
                Some(_) => check(
                    "mirror",
                    "备份冗余",
                    "warn",
                    "最近备份未同步到镜像目录，请检查该目录是否可写（U 盘是否在位）",
                ),
            },
        );
    }
    v.push(match free_space(dir) {
        None => check("disk", "磁盘空间", "warn", "无法读取剩余空间"),
        Some(f) if f < MIN_FREE_BYTES => check(
            "disk",
            "磁盘空间",
            "error",
            format!(
                "剩余 {} MB，低于 500MB，写操作已被阻断，请清理磁盘",
                f / 1024 / 1024
            ),
        ),
        Some(f) => check(
            "disk",
            "磁盘空间",
            "ok",
            format!("剩余 {} MB", f / 1024 / 1024),
        ),
    });
    let last_ts: Option<i64> = conn
        .query_row("SELECT MAX(ts) FROM audit_log", [], |r| r.get(0))
        .map_err(dberr)?;
    v.push(match last_ts {
        Some(t) if now + CLOCK_SLACK_MS < t => check(
            "clock",
            "系统时钟",
            "warn",
            "系统时间早于最近一条审计记录，可能被回拨，请校正时钟后再继续",
        ),
        _ => check("clock", "系统时钟", "ok", "正常"),
    });
    v.push(if keyring_degraded {
        check(
            "key",
            "密钥保护",
            "warn",
            "系统凭据库不可用，已降级为恢复码模式，请尽快修复",
        )
    } else {
        check("key", "密钥保护", "ok", "正常")
    });
    let n = crate::round::unfinished(conn)?.len();
    v.push(if n > 0 {
        check(
            "rounds",
            "未完成轮次",
            "warn",
            format!("有 {n} 个轮次停在“开奖中”，请核对后收束"),
        )
    } else {
        check("rounds", "未完成轮次", "ok", "无")
    });
    Ok(v)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SysInfo {
    pub version: String,
    pub schema_version: i64,
    pub db_bytes: i64,
    pub free_bytes: Option<u64>,
    pub audit_count: i64,
    pub keyring_degraded: bool,
}

pub fn info(conn: &Connection, dir: &Path, keyring_degraded: bool) -> R<SysInfo> {
    let pages: i64 = conn
        .query_row("PRAGMA page_count", [], |r| r.get(0))
        .map_err(dberr)?;
    let size: i64 = conn
        .query_row("PRAGMA page_size", [], |r| r.get(0))
        .map_err(dberr)?;
    Ok(SysInfo {
        version: env!("CARGO_PKG_VERSION").to_string(),
        schema_version: conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .map_err(dberr)?,
        db_bytes: pages * size,
        free_bytes: free_space(dir),
        audit_count: conn
            .query_row("SELECT COUNT(*) FROM audit_log", [], |r| r.get(0))
            .map_err(dberr)?,
        keyring_degraded,
    })
}

/// 写前磁盘守卫（D2）：抽奖/导入等写命令调用。
pub fn write_guard(dir: &Path) -> R<()> {
    ensure_free(dir, MIN_FREE_BYTES)
}

// ───────── 启动自检与损坏自愈（D1）─────────

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoverNote {
    /// 被隔离的损坏文件名。
    pub quarantined: String,
    /// 用来恢复的备份文件名；为空表示没有可用备份，已创建全新空库。
    pub restored_from: String,
    pub backup_created_at: i64,
}

fn plain_backup_ok(p: &Path) -> bool {
    let Ok(c) = Connection::open_with_flags(p, OpenFlags::SQLITE_OPEN_READ_ONLY) else {
        return false;
    };
    let ok: rusqlite::Result<String> = c.query_row("PRAGMA integrity_check", [], |r| r.get(0));
    matches!(ok.as_deref(), Ok("ok"))
        && c.query_row("SELECT COUNT(*) FROM app_meta", [], |r| r.get::<_, i64>(0))
            .is_ok()
}

/// 从文件名 `lottery-k<kind>-<ts>[-n].db` 取时间戳。
fn ts_of(name: &str) -> Option<i64> {
    let rest = name.strip_prefix("lottery-k")?.strip_suffix(".db")?;
    rest.split('-').nth(1)?.parse().ok()
}

fn quarantine(db: &Path, now: i64) -> R<String> {
    let name = db
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("lottery.db")
        .to_string();
    let target = db.with_file_name(format!("{name}.corrupt-{now}"));
    fs::rename(db, &target).map_err(|_| CoreError::new(ErrorCode::IoFailure))?;
    for ext in ["-wal", "-shm"] {
        let side = PathBuf::from(format!("{}{ext}", db.display()));
        if side.exists() {
            let _ = fs::remove_file(side);
        }
    }
    Ok(target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_string())
}

/// 启动打开数据库：完整性检查通过则直接用；损坏则隔离文件并从最近一份校验通过的**未加密**备份恢复。
/// 迁移失败（E6002）一律阻断启动，不做自愈（红线 T5）。无可用备份返回 E5005。
pub fn open_with_recovery(
    db: &Path,
    backup_dir: &Path,
    now: i64,
) -> R<(Connection, Option<RecoverNote>)> {
    if db.exists() {
        match open_and_migrate(db) {
            Ok(conn) => {
                let ok: String = conn
                    .query_row("PRAGMA integrity_check", [], |r| r.get(0))
                    .map_err(dberr)?;
                if ok == "ok" {
                    return Ok((conn, None));
                }
                drop(conn);
            }
            Err(e)
                if matches!(
                    e.code,
                    ErrorCode::MigrationFailed | ErrorCode::BackupVersion
                ) =>
            {
                return Err(e)
            }
            Err(_) => {}
        }
    } else {
        // 库文件不存在：全新安装
        return Ok((open_and_migrate(db)?, None));
    }
    let quarantined = if db.exists() {
        quarantine(db, now)?
    } else {
        String::new()
    };
    let mut cands: Vec<(i64, PathBuf)> = fs::read_dir(backup_dir)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            ts_of(&n).map(|t| (t, e.path()))
        })
        .collect();
    cands.sort_by_key(|c| std::cmp::Reverse(c.0));
    for (ts, p) in cands {
        if !plain_backup_ok(&p) {
            continue;
        }
        if fs::copy(&p, db).is_err() {
            continue;
        }
        if let Ok(conn) = open_and_migrate(db) {
            let note = RecoverNote {
                quarantined: quarantined.clone(),
                restored_from: p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or_default()
                    .to_string(),
                backup_created_at: ts,
            };
            return Ok((conn, Some(note)));
        }
        let _ = fs::remove_file(db);
    }
    // 降级可用（PV-41）：没有任何可用备份时不拒绝启动，而是以全新空库继续营业；
    // 损坏文件已隔离保留（可交专业人员尝试恢复），并通过恢复提示明确告知“当前是新库”。
    let conn = open_and_migrate(db)?;
    Ok((
        conn,
        Some(RecoverNote {
            quarantined,
            restored_from: String::new(),
            backup_created_at: 0,
        }),
    ))
}

#[cfg(test)]
mod tests;
