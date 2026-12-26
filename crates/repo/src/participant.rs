//! 名单仓储（设计文档 §10.2-B，FR-03）。
//!
//! 红线：A2 手机号只以 AES-256-GCM 密文 + 预生成掩码落库；日志/审计 detail 不含手机号；
//! T6 全部参数绑定；A1 业务写与审计同事务。

use crate::common::{audit_tx, begin, dberr, Actor, Page, PageReq, R};
use crate::support::enabled_words;
use data_encoding::BASE64;
use lottery_core::constants::MAX_IMPORT_ROWS;
use lottery_core::crypto::{decrypt_phone, encrypt_phone, mask_phone, MasterKey};
use lottery_core::roster::{
    field_error, find_sensitive, like_escape, validate_photo, validate_row, CleanRow, RawRow,
    STATUS_BANNED, STATUS_DELETED, STATUS_NORMAL,
};
use lottery_core::xlsx::{parse_roster, write_table, TEMPLATE_HEADERS};
use lottery_core::{CoreError, ErrorCode};
use rusqlite::types::Value as Sql;
use rusqlite::{params, params_from_iter, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ParticipantView {
    pub id: i64,
    pub staff_no: String,
    pub name: String,
    pub department: String,
    pub ptype: i64,
    /// 仅掩码；明文永不出库（红线 A2）。
    pub phone_mask: Option<String>,
    pub has_photo: bool,
    pub weight: i64,
    pub tags: Vec<String>,
    pub status: i64,
    pub sort_order: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Filter {
    pub keyword: Option<String>,
    pub department: Option<String>,
    pub ptype: Option<i64>,
    /// 缺省：隐藏回收站（status≠2）；传 2 查看回收站。
    pub status: Option<i64>,
}

fn where_clause(f: &Filter) -> (String, Vec<Sql>) {
    let mut w = Vec::<String>::new();
    let mut p = Vec::<Sql>::new();
    match f.status {
        Some(s) => {
            w.push("status = ?".into());
            p.push(Sql::Integer(s));
        }
        None => w.push("status <> 2".into()),
    }
    if let Some(k) = f
        .keyword
        .as_deref()
        .map(str::trim)
        .filter(|k| !k.is_empty())
    {
        let like = format!("%{}%", like_escape(k));
        w.push(
            "(name LIKE ? ESCAPE '\\' OR staff_no LIKE ? ESCAPE '\\' OR department LIKE ? ESCAPE '\\')"
                .into(),
        );
        for _ in 0..3 {
            p.push(Sql::Text(like.clone()));
        }
    }
    if let Some(d) = f.department.as_deref().filter(|d| !d.is_empty()) {
        w.push("department = ?".into());
        p.push(Sql::Text(d.to_string()));
    }
    if let Some(t) = f.ptype {
        w.push("ptype = ?".into());
        p.push(Sql::Integer(t));
    }
    (format!("WHERE {}", w.join(" AND ")), p)
}

const COLS: &str = "id, staff_no, name, department, ptype, phone_mask, photo IS NOT NULL, \
                    weight, tags, status, sort_order, updated_at";

fn row_to_view(r: &rusqlite::Row<'_>) -> rusqlite::Result<ParticipantView> {
    let tags: String = r.get(8)?;
    Ok(ParticipantView {
        id: r.get(0)?,
        staff_no: r.get(1)?,
        name: r.get(2)?,
        department: r.get(3)?,
        ptype: r.get(4)?,
        phone_mask: r.get(5)?,
        has_photo: r.get(6)?,
        weight: r.get(7)?,
        tags: serde_json::from_str(&tags).unwrap_or_default(),
        status: r.get(9)?,
        sort_order: r.get(10)?,
        updated_at: r.get(11)?,
    })
}

pub fn page(conn: &Connection, f: &Filter, pg: PageReq) -> R<Page<ParticipantView>> {
    let (w, mut p) = where_clause(f);
    let total: i64 = conn
        .query_row(
            &format!("SELECT COUNT(*) FROM participant {w}"),
            params_from_iter(p.iter()),
            |r| r.get(0),
        )
        .map_err(dberr)?;
    let (off, size) = pg.offset();
    p.push(Sql::Integer(size));
    p.push(Sql::Integer(off));
    let mut st = conn
        .prepare(&format!(
            "SELECT {COLS} FROM participant {w} ORDER BY sort_order, id LIMIT ? OFFSET ?"
        ))
        .map_err(dberr)?;
    let items = st
        .query_map(params_from_iter(p.iter()), row_to_view)
        .map_err(dberr)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(dberr)?;
    Ok(Page {
        total,
        page: pg.norm().0,
        size,
        items,
    })
}

pub fn get(conn: &Connection, id: i64) -> R<ParticipantView> {
    conn.query_row(
        &format!("SELECT {COLS} FROM participant WHERE id = ?1"),
        params![id],
        row_to_view,
    )
    .optional()
    .map_err(dberr)?
    .ok_or_else(|| CoreError::new(ErrorCode::NotFound))
}

/// 单条保存入参。`phone`：`None` 保持不变；`Some("")` 清空；`Some(号码)` 重新加密写入。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpsertReq {
    pub id: Option<i64>,
    pub staff_no: String,
    pub name: String,
    #[serde(default)]
    pub department: String,
    #[serde(default)]
    pub ptype: i64,
    pub phone: Option<String>,
    #[serde(default = "one")]
    pub weight: i64,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub status: i64,
}

fn one() -> i64 {
    1
}

fn invalid(msg: String) -> CoreError {
    CoreError::with_msg(ErrorCode::InvalidParam, msg)
}

fn sensitive_hit(row: &CleanRow, words: &[String]) -> Option<String> {
    let text = format!("{} {} {}", row.name, row.department, row.tags.join(" "));
    find_sensitive(&text, words).map(str::to_string)
}

enum PhoneChange {
    Keep,
    Clear,
    Set(Vec<u8>, String),
}

fn encrypt(key: Option<&MasterKey>, phone: &str) -> R<(Vec<u8>, String)> {
    let key = key.ok_or_else(|| CoreError::new(ErrorCode::KeyUnavailable))?;
    Ok((encrypt_phone(key, phone)?, mask_phone(phone)))
}

pub fn upsert(
    conn: &mut Connection,
    who: Actor<'_>,
    key: Option<&MasterKey>,
    req: &UpsertReq,
    now: i64,
) -> R<i64> {
    if !matches!(req.status, STATUS_NORMAL | STATUS_BANNED) {
        return Err(field_error("状态", "只能为 正常 或 禁抽"));
    }
    if req.ptype < 0 {
        return Err(field_error("人员类型", "取值不合法"));
    }
    let tags = req.tags.join(",");
    let weight = req.weight.to_string();
    let clean = validate_row(&RawRow {
        staff_no: &req.staff_no,
        name: &req.name,
        department: &req.department,
        phone: req.phone.as_deref().unwrap_or(""),
        weight: &weight,
        tags: &tags,
    })
    .map_err(invalid)?;
    let words = enabled_words(conn)?;
    if let Some(w) = sensitive_hit(&clean, &words) {
        return Err(invalid(format!("内容含敏感词「{w}」，请修改后重新保存。")));
    }
    let phone = match (&req.phone, &clean.phone) {
        (None, _) => PhoneChange::Keep,
        (Some(s), _) if s.trim().is_empty() => PhoneChange::Clear,
        (Some(_), Some(p)) => {
            let (enc, mk) = encrypt(key, p)?;
            PhoneChange::Set(enc, mk)
        }
        _ => PhoneChange::Keep,
    };
    let tags_json = serde_json::to_string(&clean.tags).unwrap_or_else(|_| "[]".into());

    let tx = begin(conn)?;
    // 工号唯一（含回收站）
    let dup: Option<(i64, i64)> = tx
        .query_row(
            "SELECT id, status FROM participant WHERE staff_no = ?1 AND id IS NOT ?2",
            params![clean.staff_no, req.id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(dberr)?;
    if let Some((_, st)) = dup {
        let hint = if st == STATUS_DELETED {
            "该工号对应的人员在回收站中，请先到回收站恢复，或彻底清除后再新增。"
        } else {
            "该工号已存在，请核对工号，或编辑已有人员。"
        };
        return Err(CoreError::with_msg(ErrorCode::DuplicateStaffNo, hint));
    }
    let (id, action) = if let Some(id) = req.id {
        let cur: Option<i64> = tx
            .query_row(
                "SELECT status FROM participant WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()
            .map_err(dberr)?;
        match cur {
            None | Some(STATUS_DELETED) => return Err(CoreError::new(ErrorCode::NotFound)),
            _ => {}
        }
        tx.execute(
            "UPDATE participant SET staff_no=?1, name=?2, department=?3, ptype=?4, weight=?5,
                    tags=?6, status=?7, updated_at=?8 WHERE id=?9",
            params![
                clean.staff_no,
                clean.name,
                clean.department,
                req.ptype,
                clean.weight,
                tags_json,
                req.status,
                now,
                id
            ],
        )
        .map_err(dberr)?;
        (id, "PARTICIPANT_UPDATE")
    } else {
        let next: i64 = tx
            .query_row(
                "SELECT COALESCE(MAX(sort_order), 0) + 1 FROM participant",
                [],
                |r| r.get(0),
            )
            .map_err(dberr)?;
        tx.execute(
            "INSERT INTO participant(staff_no, name, department, ptype, weight, tags, status,
                    sort_order, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?9)",
            params![
                clean.staff_no,
                clean.name,
                clean.department,
                req.ptype,
                clean.weight,
                tags_json,
                req.status,
                next,
                now
            ],
        )
        .map_err(dberr)?;
        (tx.last_insert_rowid(), "PARTICIPANT_CREATE")
    };
    let phone_changed = !matches!(phone, PhoneChange::Keep);
    match phone {
        PhoneChange::Keep => {}
        PhoneChange::Clear => {
            tx.execute(
                "UPDATE participant SET phone_enc=NULL, phone_mask=NULL WHERE id=?1",
                params![id],
            )
            .map_err(dberr)?;
        }
        PhoneChange::Set(enc, mk) => {
            tx.execute(
                "UPDATE participant SET phone_enc=?1, phone_mask=?2 WHERE id=?3",
                params![enc, mk, id],
            )
            .map_err(dberr)?;
        }
    }
    audit_tx(
        &tx,
        now,
        who,
        action,
        "participant",
        &id.to_string(),
        // 审计只增不改：不写姓名/工号，匿名化后才不会在审计里残留个人信息（实体 id 已在 target_id）。
        json!({"phoneChanged": phone_changed, "status": req.status}),
    )?;
    tx.commit().map_err(dberr)?;
    Ok(id)
}

fn check_ids(ids: &[i64]) -> R<()> {
    if ids.is_empty() || ids.len() > MAX_IMPORT_ROWS {
        return Err(invalid("请选择要操作的人员（单次不超过 2 万人）。".into()));
    }
    Ok(())
}

/// 软删除（进回收站）。返回实际删除数。
pub fn soft_delete(conn: &mut Connection, who: Actor<'_>, ids: &[i64], now: i64) -> R<usize> {
    check_ids(ids)?;
    let tx = begin(conn)?;
    let mut n = 0;
    for id in ids {
        n += tx
            .execute(
                "UPDATE participant SET status=2, updated_at=?1 WHERE id=?2 AND status<>2",
                params![now, id],
            )
            .map_err(dberr)?;
    }
    if n > 0 {
        audit_tx(
            &tx,
            now,
            who,
            "PARTICIPANT_DELETE",
            "participant",
            "batch",
            json!({"count": n, "ids": ids.iter().take(50).collect::<Vec<_>>()}),
        )?;
    }
    tx.commit().map_err(dberr)?;
    Ok(n)
}

/// 从回收站恢复（恢复为“正常”）。
pub fn restore(conn: &mut Connection, who: Actor<'_>, ids: &[i64], now: i64) -> R<usize> {
    check_ids(ids)?;
    let tx = begin(conn)?;
    let mut n = 0;
    for id in ids {
        n += tx
            .execute(
                "UPDATE participant SET status=0, updated_at=?1 WHERE id=?2 AND status=2",
                params![now, id],
            )
            .map_err(dberr)?;
    }
    if n > 0 {
        audit_tx(
            &tx,
            now,
            who,
            "PARTICIPANT_RESTORE",
            "participant",
            "batch",
            json!({"count": n}),
        )?;
    }
    tx.commit().map_err(dberr)?;
    Ok(n)
}

/// 物理删除（红线 A3：二次确认 + 理由）。只允许回收站内的人员；
/// 有中奖/快照/策略记录者不可清除（保护审计与公平性证据）。
pub fn purge(
    conn: &mut Connection,
    who: Actor<'_>,
    ids: &[i64],
    confirm_text: &str,
    reason: &str,
    now: i64,
) -> R<usize> {
    check_ids(ids)?;
    if confirm_text != "DELETE" {
        return Err(CoreError::new(ErrorCode::ConfirmMismatch));
    }
    if reason.trim().is_empty() {
        return Err(field_error("删除理由", "必须填写，请补充后重试"));
    }
    let tx = begin(conn)?;
    let mut staff = Vec::new();
    let mut blocked = 0;
    for id in ids {
        let row: Option<(String, i64)> = tx
            .query_row(
                "SELECT staff_no, status FROM participant WHERE id=?1",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(dberr)?;
        let Some((no, st)) = row else { continue };
        if st != STATUS_DELETED {
            return Err(CoreError::with_msg(
                ErrorCode::StateConflict,
                "只能彻底删除回收站中的人员，请先将其移入回收站。",
            ));
        }
        let refs: i64 = tx
            .query_row(
                "SELECT (SELECT COUNT(*) FROM win_record WHERE participant_id=?1)
                      + (SELECT COUNT(*) FROM pool_member WHERE participant_id=?1)
                      + (SELECT COUNT(*) FROM staff_prize_rule WHERE participant_id=?1)
                      + (SELECT COUNT(*) FROM prize_game_turn WHERE participant_id=?1)",
                params![id],
                |r| r.get(0),
            )
            .map_err(dberr)?;
        if refs > 0 {
            blocked += 1;
            continue;
        }
        staff.push((*id, no));
    }
    if blocked > 0 {
        return Err(CoreError::with_msg(
            ErrorCode::StateConflict,
            format!("有 {blocked} 人存在中奖、名单快照或策略记录，不能彻底删除。请保留在回收站。"),
        ));
    }
    for (id, _) in &staff {
        tx.execute(
            "DELETE FROM activity_member WHERE participant_id=?1",
            params![id],
        )
        .map_err(dberr)?;
        tx.execute("DELETE FROM participant WHERE id=?1", params![id])
            .map_err(dberr)?;
    }
    if !staff.is_empty() {
        audit_tx(
            &tx,
            now,
            who,
            "PARTICIPANT_PURGE",
            "participant",
            "batch",
            json!({"count": staff.len(), "reason": reason.trim(),
                   "ids": staff.iter().take(50).map(|(i, _)| i).collect::<Vec<_>>()}),
        )?;
    }
    tx.commit().map_err(dberr)?;
    Ok(staff.len())
}

/// 拖拽排序持久化。`ids` 是拖动后的新顺序（通常只是当前这一页）：
/// 只在这些人原来占的位置之间重排，其余人员的相对位置不变。
pub fn sort(conn: &mut Connection, ids: &[i64]) -> R<()> {
    check_ids(ids)?;
    let tx = begin(conn)?;
    let mut order: Vec<i64> = {
        let mut st = tx
            .prepare("SELECT id FROM participant WHERE status<>2 ORDER BY sort_order, id")
            .map_err(dberr)?;
        let rows = st.query_map([], |r| r.get(0)).map_err(dberr)?;
        rows.collect::<Result<_, _>>().map_err(dberr)?
    };
    let moved: std::collections::HashSet<i64> = ids.iter().copied().collect();
    let present: std::collections::HashSet<i64> = order.iter().copied().collect();
    let mut next = ids.iter().filter(|id| present.contains(id));
    for slot in order.iter_mut().filter(|id| moved.contains(id)) {
        if let Some(id) = next.next() {
            *slot = *id;
        }
    }
    {
        let mut up = tx
            .prepare("UPDATE participant SET sort_order=?1 WHERE id=?2 AND sort_order<>?1")
            .map_err(dberr)?;
        for (i, id) in order.iter().enumerate() {
            up.execute(params![i as i64 + 1, id]).map_err(dberr)?;
        }
    }
    tx.commit().map_err(dberr)
}

pub fn photo_set(conn: &mut Connection, who: Actor<'_>, id: i64, bytes: &[u8], now: i64) -> R<()> {
    validate_photo(bytes)?;
    let tx = begin(conn)?;
    let n = tx
        .execute(
            "UPDATE participant SET photo=?1, updated_at=?2 WHERE id=?3 AND status<>2",
            params![bytes, now, id],
        )
        .map_err(dberr)?;
    if n == 0 {
        return Err(CoreError::new(ErrorCode::NotFound));
    }
    audit_tx(
        &tx,
        now,
        who,
        "PARTICIPANT_UPDATE",
        "participant",
        &id.to_string(),
        json!({"photo": true, "bytes": bytes.len()}),
    )?;
    tx.commit().map_err(dberr)
}

/// 取头像：返回 (MIME, 字节)。
pub fn photo_get(conn: &Connection, id: i64) -> R<Option<(&'static str, Vec<u8>)>> {
    let blob: Option<Option<Vec<u8>>> = conn
        .query_row(
            "SELECT photo FROM participant WHERE id=?1",
            params![id],
            |r| r.get(0),
        )
        .optional()
        .map_err(dberr)?;
    match blob {
        None => Err(CoreError::new(ErrorCode::NotFound)),
        Some(None) => Ok(None),
        Some(Some(b)) => Ok(Some((validate_photo(&b).unwrap_or("image/jpeg"), b))),
    }
}

// ───────────────────────── 导入 / 导出 / 模板 ─────────────────────────

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ImportOptions {
    /// 文件内工号重复：true 保留首行并跳过其余；false 视为错误行。
    pub dedupe: bool,
    /// 库内已有同工号：true 覆盖更新；false 视为错误行（E3003）。
    pub update_on_conflict: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportRowError {
    pub line: usize,
    pub staff_no: String,
    pub name: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub inserted: usize,
    pub updated: usize,
    pub skipped: usize,
    pub error_count: usize,
    /// 仅回传前 200 条明细；完整清单见 `err_file`。
    pub error_rows: Vec<ImportRowError>,
    /// 错误行 xlsx（base64），无错误时为空。
    pub err_file: Option<String>,
}

const ERR_PREVIEW: usize = 200;

pub fn import(
    conn: &mut Connection,
    who: Actor<'_>,
    key: Option<&MasterKey>,
    bytes: &[u8],
    opts: &ImportOptions,
    now: i64,
) -> R<ImportReport> {
    let sheet = parse_roster(bytes)?;
    let words = enabled_words(conn)?;
    let mut errors: Vec<ImportRowError> = Vec::new();
    let mut skipped = 0usize;
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut good: Vec<(usize, CleanRow)> = Vec::with_capacity(sheet.len());
    let mut phone_by_line: HashMap<usize, String> = HashMap::new();

    for r in &sheet {
        let fail = |reason: String| ImportRowError {
            line: r.line,
            staff_no: r.staff_no.clone(),
            name: r.name.clone(),
            reason,
        };
        let clean = match validate_row(&RawRow {
            staff_no: &r.staff_no,
            name: &r.name,
            department: &r.department,
            phone: &r.phone,
            weight: &r.weight,
            tags: &r.tags,
        }) {
            Ok(c) => c,
            Err(e) => {
                errors.push(fail(e));
                continue;
            }
        };
        if let Some(w) = sensitive_hit(&clean, &words) {
            errors.push(fail(format!("含敏感词「{w}」，请修改后重新导入")));
            continue;
        }
        if let Some(first) = seen.get(&clean.staff_no) {
            if opts.dedupe {
                skipped += 1;
            } else {
                errors.push(fail(format!(
                    "工号与第 {first} 行重复，请核对或勾选“文件内去重”"
                )));
            }
            continue;
        }
        seen.insert(clean.staff_no.clone(), r.line);
        if let Some(p) = &clean.phone {
            phone_by_line.insert(r.line, p.clone());
        }
        good.push((r.line, clean));
    }
    if good.iter().any(|(_, c)| c.phone.is_some()) && key.is_none() {
        return Err(CoreError::new(ErrorCode::KeyUnavailable));
    }

    let (mut inserted, mut updated) = (0usize, 0usize);
    let tx = begin(conn)?;
    {
        let mut find = tx
            .prepare_cached("SELECT id, status FROM participant WHERE staff_no=?1")
            .map_err(dberr)?;
        let mut ins = tx
            .prepare_cached(
                "INSERT INTO participant(staff_no, name, department, ptype, phone_enc, phone_mask,
                        weight, tags, status, sort_order, created_at, updated_at)
                 VALUES (?1,?2,?3,0,?4,?5,?6,?7,0,?8,?9,?9)",
            )
            .map_err(dberr)?;
        let mut upd = tx
            .prepare_cached(
                "UPDATE participant SET name=?1, department=?2, weight=?3, tags=?4, updated_at=?5
                 WHERE id=?6",
            )
            .map_err(dberr)?;
        let mut upd_phone = tx
            .prepare_cached("UPDATE participant SET phone_enc=?1, phone_mask=?2 WHERE id=?3")
            .map_err(dberr)?;
        let mut next: i64 = tx
            .query_row(
                "SELECT COALESCE(MAX(sort_order), 0) FROM participant",
                [],
                |r| r.get(0),
            )
            .map_err(dberr)?;
        for (line, c) in &good {
            let existing: Option<(i64, i64)> = find
                .query_row(params![c.staff_no], |r| Ok((r.get(0)?, r.get(1)?)))
                .optional()
                .map_err(dberr)?;
            let tags = serde_json::to_string(&c.tags).unwrap_or_else(|_| "[]".into());
            let enc = match &c.phone {
                Some(p) => Some(encrypt(key, p)?),
                None => None,
            };
            match existing {
                None => {
                    next += 1;
                    let (e, m) = match enc {
                        Some((e, m)) => (Some(e), Some(m)),
                        None => (None, None),
                    };
                    ins.execute(params![
                        c.staff_no,
                        c.name,
                        c.department,
                        e,
                        m,
                        c.weight,
                        tags,
                        next,
                        now
                    ])
                    .map_err(dberr)?;
                    inserted += 1;
                }
                Some((_, STATUS_DELETED)) => errors.push(ImportRowError {
                    line: *line,
                    staff_no: c.staff_no.clone(),
                    name: c.name.clone(),
                    reason: "该工号在回收站中，请先到回收站恢复或彻底清除后再导入".into(),
                }),
                Some((id, _)) if opts.update_on_conflict => {
                    upd.execute(params![c.name, c.department, c.weight, tags, now, id])
                        .map_err(dberr)?;
                    if let Some((e, m)) = enc {
                        upd_phone.execute(params![e, m, id]).map_err(dberr)?;
                    }
                    updated += 1;
                }
                Some(_) => errors.push(ImportRowError {
                    line: *line,
                    staff_no: c.staff_no.clone(),
                    name: c.name.clone(),
                    reason: "工号已存在；如需更新已有人员，请勾选“覆盖更新”后重新导入".into(),
                }),
            }
        }
    }
    audit_tx(
        &tx,
        now,
        who,
        "PARTICIPANT_IMPORT",
        "participant",
        "batch",
        json!({"inserted": inserted, "updated": updated, "skipped": skipped,
               "errors": errors.len(), "fileBytes": bytes.len(),
               "dedupe": opts.dedupe, "updateOnConflict": opts.update_on_conflict}),
    )?;
    tx.commit().map_err(dberr)?;

    errors.sort_by_key(|e| e.line);
    let err_file = if errors.is_empty() {
        None
    } else {
        let rows: Vec<Vec<String>> = errors
            .iter()
            .map(|e| {
                // 错误文件里的手机号只回显掩码（红线 A2）；修正时按“行号”回原文件对照
                let mask = phone_by_line
                    .get(&e.line)
                    .map(|p| mask_phone(p))
                    .unwrap_or_default();
                vec![
                    e.line.to_string(),
                    e.staff_no.clone(),
                    e.name.clone(),
                    mask,
                    e.reason.clone(),
                ]
            })
            .collect();
        Some(BASE64.encode(&write_table(
            "错误行",
            &["原文件行号", "工号", "姓名", "手机号(掩码)", "错误原因"],
            &rows,
            None,
        )?))
    };
    let error_count = errors.len();
    errors.truncate(ERR_PREVIEW);
    Ok(ImportReport {
        inserted,
        updated,
        skipped,
        error_count,
        error_rows: errors,
        err_file,
    })
}

/// 空模板：表头 + 填写说明页（说明页不会被导入解析）。
pub fn template() -> R<Vec<u8>> {
    let notes = [
        "填写说明",
        "1. 工号、姓名为必填；工号全库唯一。",
        "2. 手机号选填，11 位大陆手机号；系统加密保存，界面只显示 138****5678 形式。",
        "3. 权重 1–10 的整数，空则为 1；数值越大中奖机会越高（仅在启用权重策略时生效）。",
        "4. 标签用逗号分隔，最多 10 个，每个不超过 20 字。",
        "5. 单次最多导入 20000 行；请勿修改第一行表头。",
    ]
    .map(String::from);
    write_table("名单", &TEMPLATE_HEADERS, &[], Some(("填写说明", &notes)))
}

/// 导出：默认掩码手机号；`plain=true` 导出明文（调用方须已校验 `export:plain_phone`，并强制审计）。
/// `mask=false && plain=false` 则不含手机号列。
pub fn export(
    conn: &mut Connection,
    who: Actor<'_>,
    key: Option<&MasterKey>,
    f: &Filter,
    mask: bool,
    plain: bool,
    now: i64,
) -> R<Vec<u8>> {
    if plain && key.is_none() {
        return Err(CoreError::new(ErrorCode::KeyUnavailable));
    }
    let (w, p) = where_clause(f);
    let types: HashMap<i64, String> = {
        let mut st = conn
            .prepare("SELECT code, name FROM dict_item WHERE dtype='ptype'")
            .map_err(dberr)?;
        let v = st
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map_err(dberr)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(dberr)?;
        v.into_iter()
            .filter_map(|(c, n)| c.parse::<i64>().ok().map(|c| (c, n)))
            .collect()
    };
    let mut st = conn
        .prepare(&format!(
            "SELECT staff_no, name, department, ptype, phone_enc, phone_mask, weight, tags, status
             FROM participant {w} ORDER BY sort_order, id"
        ))
        .map_err(dberr)?;
    let mut decrypt_failed = 0usize;
    let mut rows = Vec::new();
    let mut q = st.query(params_from_iter(p.iter())).map_err(dberr)?;
    while let Some(r) = q.next().map_err(dberr)? {
        let enc: Option<Vec<u8>> = r.get(4).map_err(dberr)?;
        let maskv: Option<String> = r.get(5).map_err(dberr)?;
        let ptype: i64 = r.get(3).map_err(dberr)?;
        let status: i64 = r.get(8).map_err(dberr)?;
        let tags: String = r.get(7).map_err(dberr)?;
        let tags: Vec<String> = serde_json::from_str(&tags).unwrap_or_default();
        let phone = if plain {
            match (&enc, key) {
                (Some(b), Some(k)) => decrypt_phone(k, b).unwrap_or_else(|_| {
                    decrypt_failed += 1;
                    maskv.clone().unwrap_or_default()
                }),
                _ => String::new(),
            }
        } else if mask {
            maskv.unwrap_or_default()
        } else {
            String::new()
        };
        let mut row = vec![
            r.get::<_, String>(0).map_err(dberr)?,
            r.get::<_, String>(1).map_err(dberr)?,
            r.get::<_, String>(2).map_err(dberr)?,
            types
                .get(&ptype)
                .cloned()
                .unwrap_or_else(|| ptype.to_string()),
        ];
        if plain || mask {
            row.push(phone);
        }
        row.push(r.get::<_, i64>(6).map_err(dberr)?.to_string());
        row.push(tags.join("，"));
        row.push(
            match status {
                STATUS_NORMAL => "正常",
                STATUS_BANNED => "禁抽",
                _ => "已删除",
            }
            .to_string(),
        );
        rows.push(row);
    }
    drop(q);
    drop(st);
    let mut headers = vec!["工号", "姓名", "部门", "类型"];
    if plain || mask {
        headers.push("手机号");
    }
    headers.extend(["权重", "标签", "状态"]);
    let out = write_table("名单", &headers, &rows, None)?;
    let tx = begin(conn)?;
    audit_tx(
        &tx,
        now,
        who,
        if plain {
            "PARTICIPANT_EXPORT_PLAIN"
        } else {
            "PARTICIPANT_EXPORT"
        },
        "participant",
        "export",
        json!({"count": rows.len(), "plainPhone": plain, "maskPhone": mask,
               "decryptFailed": decrypt_failed,
               "filter": {"keyword": f.keyword, "department": f.department,
                          "ptype": f.ptype, "status": f.status}}),
    )?;
    tx.commit().map_err(dberr)?;
    Ok(out)
}

#[cfg(test)]
mod tests;
