//! 旧系统（v1.4.1）数据迁移（设计文档 §21）。
//!
//! 流程：解析 JSON → 单事务导入（含手机号解密后以新主密钥重加密，明文不落盘）→ 生成校验报告；
//! `commit=false` 为预检（事务回滚，只出报告），`commit=true` 才真正落库并记审计 `MIGRATION_RUN`。
//! 任何错误整体回滚，绝不半库迁移。备份 JSON 的确切字段名依据设计文档推断，处理时尽量宽容（PV-49）。

use crate::common::{audit_tx, begin, dberr, Actor, R};
use data_encoding::BASE64;
use lottery_core::crypto::{
    decrypt_phone, encrypt_phone, legacy_derive_key, mask_phone, MasterKey,
};
use lottery_core::draw::ROUND_FINISHED;
use lottery_core::{CoreError, ErrorCode};
use rusqlite::{params, Connection};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;

const DEFAULT_ACTIVITY: &str = "旧系统迁移活动";

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TableCount {
    pub table: String,
    pub old: usize,
    pub new: usize,
    pub skipped: usize,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct MigrationReport {
    /// 是否已落库（预检为 false）
    pub committed: bool,
    pub counts: Vec<TableCount>,
    /// 手机号无法解密的工号清单（D4）
    pub key_mismatch: Vec<String>,
    pub warnings: Vec<String>,
    /// 探测到的备份内容（表名与行数）
    pub detected: Vec<String>,
    /// 前 20 行抽样（手机号掩码）
    pub samples: Vec<Value>,
}

fn s(v: &Value, keys: &[&str]) -> String {
    keys.iter()
        .find_map(|k| v.get(*k))
        .map(|x| match x {
            Value::String(t) => t.trim().to_string(),
            Value::Null => String::new(),
            o => o.to_string(),
        })
        .unwrap_or_default()
}

fn n(v: &Value, keys: &[&str], d: i64) -> i64 {
    keys.iter()
        .find_map(|k| v.get(*k))
        .and_then(|x| {
            x.as_i64()
                .or_else(|| x.as_str().and_then(|t| t.parse().ok()))
        })
        .unwrap_or(d)
}

fn b(v: &Value, keys: &[&str]) -> bool {
    keys.iter()
        .find_map(|k| v.get(*k))
        .map(|x| x.as_bool().unwrap_or_else(|| x.as_i64().unwrap_or(0) != 0))
        .unwrap_or(false)
}

/// 取表数据：支持 `{tables:{name:[..]}}` 与顶层 `{name:[..]}` 两种布局。
fn table<'a>(root: &'a Value, name: &str) -> &'a [Value] {
    root.get("tables")
        .and_then(|t| t.get(name))
        .or_else(|| root.get(name))
        .and_then(|x| x.as_array())
        .map(|a| a.as_slice())
        .unwrap_or(&[])
}

fn bad(msg: &str) -> CoreError {
    CoreError::with_msg(ErrorCode::BackupCorrupt, msg)
}

/// 迁移可调参数：真实备份的盐/迭代次数与设计推断不一致时，无需改代码即可在界面里覆盖（PV-49）。
#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LegacyOpts {
    /// 手机号密钥派生盐（base64）；缺省取备份内 `meta.salt` / `salt`。
    pub salt_b64: Option<String>,
    /// PBKDF2 迭代次数，缺省 100000。
    pub iterations: Option<u32>,
}

/// 迁移入口。`key` 为新系统主密钥（有手机号数据时必需）。
#[allow(clippy::too_many_arguments)]
pub fn migrate_from_v1(
    conn: &mut Connection,
    who: Actor<'_>,
    key: Option<&MasterKey>,
    json_bytes: &[u8],
    passphrase: Option<&str>,
    opts: &LegacyOpts,
    commit: bool,
    now: i64,
) -> R<MigrationReport> {
    let root: Value = serde_json::from_slice(json_bytes)
        .map_err(|_| bad("无法识别备份文件格式，请确认选择的是旧系统导出的 JSON 备份后重试。"))?;
    if !root.is_object() {
        return Err(bad("备份文件内容不是有效的旧系统备份，请重新导出后重试。"));
    }
    let parts = table(&root, "participants");
    let prizes = table(&root, "prizes");
    let records = table(&root, "records");
    if parts.is_empty() && prizes.is_empty() && records.is_empty() {
        return Err(bad("备份中没有人员、奖项或中奖记录，请确认文件是否完整。"));
    }
    let salt = opts
        .salt_b64
        .as_deref()
        .or_else(|| {
            root.get("meta")
                .and_then(|m| m.get("salt"))
                .or_else(|| root.get("salt"))
                .and_then(|x| x.as_str())
        })
        .and_then(|t| BASE64.decode(t.trim().as_bytes()).ok());
    let iterations = opts.iterations.unwrap_or(100_000);

    let mut rep = MigrationReport::default();
    // 探测报告：列出备份里实际存在的表及行数、未被识别的表，真实备份与预期不符时一眼可见
    const KNOWN: &[&str] = &[
        "participants",
        "prizes",
        "records",
        "activities",
        "users",
        "roles",
        "settings",
        "logs",
        "dicts",
        "sensitiveWords",
        "helpArticles",
    ];
    let container = root
        .get("tables")
        .and_then(|t| t.as_object())
        .or_else(|| root.as_object());
    if let Some(m) = container {
        for (k, v) in m {
            if let Some(a) = v.as_array() {
                let tag = if KNOWN.contains(&k.as_str()) {
                    ""
                } else {
                    "（未识别，已忽略）"
                };
                rep.detected.push(format!("{k}：{} 行{tag}", a.len()));
            }
        }
    }
    if parts
        .iter()
        .any(|p| !s(p, &["phone", "phoneEnc"]).is_empty())
        && salt.is_none()
    {
        rep.warnings.push("备份中有加密手机号，但没有找到盐（meta.salt）。请在“高级”里手动填写盐，否则手机号将留空。".into());
    }
    // PBKDF2 只派生一次：逐人派生会让几千人的迁移耗时数分钟
    let old_key = match (passphrase, salt.as_deref()) {
        (Some(pw), Some(sl)) => Some(legacy_derive_key(pw, sl, iterations)),
        _ => None,
    };
    let tx = begin(conn)?;

    // ── 奖项 → 奖项库 + 默认活动绑定
    let act_id: i64 = {
        tx.execute(
            "INSERT INTO activity(name, description, draw_mode, status, created_by, created_at, updated_at)
             VALUES (?1, '由旧系统 v1.4.1 迁移生成', 1, 0, ?2, ?3, ?3)",
            params![DEFAULT_ACTIVITY, who.username, now],
        )
        .map_err(dberr)?;
        tx.last_insert_rowid()
    };
    let mut prize_map: HashMap<String, (i64, i64)> = HashMap::new(); // 旧 id/名称 → (prize_id, ap_id)
    let mut pc = TableCount {
        table: "prizes".into(),
        old: prizes.len(),
        ..Default::default()
    };
    for (i, p) in prizes.iter().enumerate() {
        let name = s(p, &["name"]);
        if name.is_empty() {
            pc.skipped += 1;
            rep.warnings
                .push(format!("奖项第 {} 行缺少名称，已跳过。", i + 1));
            continue;
        }
        let qty = n(p, &["count", "total"], 0)
            .max(n(p, &["remaining"], 0))
            .max(0);
        tx.execute(
            "INSERT INTO prize(name, level, remark, is_enabled, created_at, updated_at) VALUES (?1,?2,'旧系统迁移',1,?3,?3)",
            params![name, n(p, &["level", "order"], i as i64 + 1), now],
        )
        .map_err(dberr)?;
        let pid = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO activity_prize(activity_id, prize_id, total_qty, sort_order) VALUES (?1,?2,?3,?4)",
            params![act_id, pid, qty, i as i64],
        )
        .map_err(dberr)?;
        let apid = tx.last_insert_rowid();
        prize_map.insert(name.clone(), (pid, apid));
        let old_id = s(p, &["id"]);
        if !old_id.is_empty() {
            prize_map.insert(format!("#{old_id}"), (pid, apid));
        }
        pc.new += 1;
    }
    rep.counts.push(pc);

    // ── 人员
    let mut by_staff: HashMap<String, i64> = HashMap::new();
    let mut by_old_id: HashMap<String, i64> = HashMap::new();
    let mut pcnt = TableCount {
        table: "participants".into(),
        old: parts.len(),
        ..Default::default()
    };
    let mut rule_cnt = 0usize;
    for (i, p) in parts.iter().enumerate() {
        let staff = s(p, &["employeeId", "staffNo", "staff_no"]);
        let name = s(p, &["name"]);
        if staff.is_empty() || name.is_empty() {
            pcnt.skipped += 1;
            rep.warnings
                .push(format!("人员第 {} 行缺少工号或姓名，已跳过。", i + 1));
            continue;
        }
        let exist: Option<i64> = tx
            .query_row(
                "SELECT id FROM participant WHERE staff_no=?1",
                params![staff],
                |r| r.get(0),
            )
            .ok();
        if let Some(id) = exist {
            by_staff.insert(staff.clone(), id);
            pcnt.skipped += 1;
            rep.warnings.push(format!(
                "工号 {staff} 已存在于新系统，保留新系统数据，未覆盖。"
            ));
            continue;
        }
        // 手机号：旧盐派生密钥解密 → 新主密钥重加密（明文只在本函数栈内短暂存在）
        let cipher = s(p, &["phone", "phoneEnc"]);
        let (enc, mask): (Option<Vec<u8>>, Option<String>) = if cipher.is_empty() {
            (None, None)
        } else {
            let plain = old_key.and_then(|k| {
                let blob = BASE64.decode(cipher.as_bytes()).ok()?;
                decrypt_phone(&k, &blob).ok()
            });
            match (plain, key) {
                (Some(ph), Some(k)) => (Some(encrypt_phone(k, &ph)?), Some(mask_phone(&ph))),
                _ => {
                    rep.key_mismatch.push(staff.clone());
                    (None, None)
                }
            }
        };
        let ptype = i64::from(matches!(
            s(p, &["participantType", "ptype"]).as_str(),
            "external" | "1"
        ));
        let tags = p
            .get("tags")
            .and_then(|t| t.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str())
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .unwrap_or_default();
        tx.execute(
            "INSERT INTO participant(staff_no, name, department, ptype, phone_enc, phone_mask, weight, tags, status, sort_order, created_at, updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?11)",
            params![
                staff,
                name,
                s(p, &["department"]),
                ptype,
                enc,
                mask,
                n(p, &["weight"], 1).clamp(1, 10),
                serde_json::to_string(&tags.split(',').filter(|t| !t.is_empty()).collect::<Vec<_>>())
                    .unwrap_or_else(|_| "[]".into()),
                i64::from(b(p, &["isBanned", "banned"])),
                n(p, &["sortOrder"], i as i64),
                now
            ],
        )
        .map_err(dberr)?;
        let pid = tx.last_insert_rowid();
        by_staff.insert(staff.clone(), pid);
        let old_id = s(p, &["id"]);
        if !old_id.is_empty() {
            by_old_id.insert(old_id, pid);
        }
        tx.execute(
            "INSERT OR IGNORE INTO activity_member(activity_id, participant_id, added_at) VALUES (?1,?2,?3)",
            params![act_id, pid, now],
        )
        .map_err(dberr)?;
        // 内定 / 禁奖规则
        let mut rules: Vec<(String, i64)> = Vec::new();
        let fixed = s(p, &["fixedPrizeId"]);
        if !fixed.is_empty() && fixed != "0" {
            rules.push((fixed, 1));
        }
        if let Some(a) = p.get("excludedPrizeIds").and_then(|x| x.as_array()) {
            for x in a {
                rules.push((
                    x.as_str()
                        .map(str::to_string)
                        .unwrap_or_else(|| x.to_string()),
                    2,
                ));
            }
        }
        for (old, rt) in rules {
            match prize_map
                .get(&format!("#{old}"))
                .or_else(|| prize_map.get(&old))
            {
                Some((pz, _)) => {
                    tx.execute(
                        "INSERT OR IGNORE INTO staff_prize_rule(activity_id, prize_id, participant_id, rule_type, reason, created_by, created_at)
                         VALUES (?1,?2,?3,?4,'旧系统内定迁移',?5,?6)",
                        params![act_id, pz, pid, rt, who.username, now],
                    )
                    .map_err(dberr)?;
                    rule_cnt += 1;
                }
                None => rep.warnings.push(format!(
                    "工号 {staff} 的规则指向不存在的奖项 {old}，已忽略。"
                )),
            }
        }
        pcnt.new += 1;
        if rep.samples.len() < 20 {
            rep.samples
                .push(json!({ "staffNo": staff, "name": name, "phone": mask }));
        }
    }
    rep.counts.push(pcnt);
    rep.counts.push(TableCount {
        table: "staff_prize_rule".into(),
        old: rule_cnt,
        new: rule_cnt,
        skipped: 0,
    });

    // ── 中奖记录：按奖项合成一个已确认轮次承载（种子无法映射，不可复算）
    let mut rcnt = TableCount {
        table: "records".into(),
        old: records.len(),
        ..Default::default()
    };
    let mut rounds: HashMap<i64, (i64, i64)> = HashMap::new(); // ap_id → (round_id, next_seq)
    for (i, r) in records.iter().enumerate() {
        let staff = s(r, &["employeeId", "staffNo"]);
        let pname = s(r, &["prizeName"]);
        let key_old = format!("#{}", s(r, &["prizeId"]));
        let Some(&(pz, ap)) = prize_map.get(&key_old).or_else(|| prize_map.get(&pname)) else {
            rcnt.skipped += 1;
            rep.warnings
                .push(format!("中奖记录第 {} 行找不到对应奖项，已跳过。", i + 1));
            continue;
        };
        let pid = by_staff
            .get(&staff)
            .copied()
            .or_else(|| by_old_id.get(&s(r, &["participantId"])).copied());
        let Some(pid) = pid else {
            rcnt.skipped += 1;
            rep.warnings
                .push(format!("中奖记录第 {} 行找不到对应人员，已跳过。", i + 1));
            continue;
        };
        let (rid, seq) = match rounds.get(&ap).copied() {
            Some(x) => x,
            None => {
                tx.execute(
                    "INSERT INTO draw_round(activity_id, ap_id, name, kind, status, repeat_policy, batch_size, drawn_count,
                       algo_ver, created_by, created_at, finished_at)
                     VALUES (?1,?2,'旧系统历史记录',0,?3,2,1,0,'legacy-v1.4.1',?4,?5,?5)",
                    params![act_id, ap, ROUND_FINISHED, who.username, now],
                )
                .map_err(dberr)?;
                (tx.last_insert_rowid(), 1)
            }
        };
        let void = n(r, &["sysStatus"], 0) == 1;
        let claimed = b(r, &["claimed"]);
        let status = if void { 3 } else { i64::from(claimed) };
        let mut code = s(r, &["claimCode"]);
        let dup: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM win_record WHERE claim_code=?1",
                params![code],
                |x| x.get(0),
            )
            .map_err(dberr)?;
        if code.is_empty() || dup > 0 {
            code = format!("MIG{:07}", rid * 10_000 + seq);
        }
        let pinfo: (String, String, String, i64) = tx
            .query_row(
                "SELECT staff_no, name, department, ptype FROM participant WHERE id=?1",
                params![pid],
                |x| Ok((x.get(0)?, x.get(1)?, x.get(2)?, x.get(3)?)),
            )
            .map_err(dberr)?;
        let level: i64 = tx
            .query_row("SELECT level FROM prize WHERE id=?1", params![pz], |x| {
                x.get(0)
            })
            .map_err(dberr)?;
        let draw_time = n(r, &["drawTime", "createdAt"], now);
        tx.execute(
            "INSERT INTO win_record(round_id, activity_id, ap_id, participant_id, prize_name, prize_level, staff_no, name, department,
               ptype, seq, draw_time, drawn_by, claim_status, claim_code, claimed_at, claim_operator, is_fixed, created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,0,?18)",
            params![
                rid, act_id, ap, pid,
                if pname.is_empty() { prizes_name(&tx, pz)? } else { pname },
                level, pinfo.0, pinfo.1, pinfo.2, pinfo.3, seq, draw_time,
                { let o = s(r, &["operator"]); if o.is_empty() { "旧系统".to_string() } else { o } },
                status, code,
                if claimed { Some(n(r, &["claimedAt"], draw_time)) } else { None },
                { let o = s(r, &["claim_operator", "claimOperator"]); if o.is_empty() { None } else { Some(o) } },
                now
            ],
        )
        .map_err(dberr)?;
        if !void {
            tx.execute(
                "UPDATE draw_round SET drawn_count=drawn_count+1 WHERE id=?1",
                params![rid],
            )
            .map_err(dberr)?;
        }
        rounds.insert(ap, (rid, seq + 1));
        rcnt.new += 1;
    }
    rep.counts.push(rcnt);

    // 校验：新旧行数对比（已跳过的有告警），任何一类“新+跳过≠旧”视为失败整体回滚
    for c in &rep.counts {
        if c.table != "staff_prize_rule" && c.new + c.skipped != c.old {
            return Err(CoreError::with_msg(
                ErrorCode::RestoreFailed,
                format!("{} 行数核对不一致，已整体回滚，请联系维护人员。", c.table),
            ));
        }
    }
    if commit {
        audit_tx(
            &tx,
            now,
            who,
            "MIGRATION_RUN",
            "system",
            "v1.4.1",
            json!({ "counts": rep.counts.iter().map(|c| json!({"t": c.table, "old": c.old, "new": c.new, "skipped": c.skipped})).collect::<Vec<_>>(),
                    "keyMismatch": rep.key_mismatch.len() }),
        )?;
        tx.commit().map_err(dberr)?;
        rep.committed = true;
    } else {
        tx.rollback().map_err(dberr)?;
    }
    Ok(rep)
}

fn prizes_name(tx: &rusqlite::Transaction<'_>, pz: i64) -> R<String> {
    tx.query_row("SELECT name FROM prize WHERE id=?1", params![pz], |x| {
        x.get(0)
    })
    .map_err(dberr)
}

#[cfg(test)]
mod tests;
