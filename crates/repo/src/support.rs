//! 支撑数据仓储：字典 / 敏感词 / 帮助文章（设计文档 §10.2-K）。

use crate::common::{audit_tx, begin, dberr, Actor, Page, PageReq, R};
use lottery_core::roster::{field_error, like_escape};
use lottery_core::sanitize::sanitize_html;
use lottery_core::{CoreError, ErrorCode};
use rusqlite::types::Value as Sql;
use rusqlite::{params, params_from_iter, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::json;

/// 已启用的敏感词（名单保存/导入检测用）。
pub fn enabled_words(conn: &Connection) -> R<Vec<String>> {
    let mut st = conn
        .prepare_cached("SELECT word FROM sensitive_word WHERE is_enabled=1")
        .map_err(dberr)?;
    let v = st
        .query_map([], |r| r.get(0))
        .map_err(dberr)?
        .collect::<rusqlite::Result<Vec<String>>>()
        .map_err(dberr)?;
    Ok(v)
}

fn conflict(msg: &str) -> CoreError {
    CoreError::with_msg(ErrorCode::StateConflict, msg)
}

fn is_unique_violation(e: &rusqlite::Error) -> bool {
    e.sqlite_error_code() == Some(rusqlite::ErrorCode::ConstraintViolation)
}

// ───────────── 字典 ─────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DictItem {
    pub id: Option<i64>,
    pub dtype: String,
    pub code: String,
    pub name: String,
    #[serde(default)]
    pub sort_order: i64,
    #[serde(default = "yes")]
    pub is_enabled: bool,
}

fn yes() -> bool {
    true
}

pub fn dict_list(conn: &Connection, dtype: Option<&str>) -> R<Vec<DictItem>> {
    let mut st = conn
        .prepare(
            "SELECT id, dtype, code, name, sort_order, is_enabled FROM dict_item
             WHERE (?1 IS NULL OR dtype = ?1) ORDER BY dtype, sort_order, id",
        )
        .map_err(dberr)?;
    let v = st
        .query_map(params![dtype], |r| {
            Ok(DictItem {
                id: r.get(0)?,
                dtype: r.get(1)?,
                code: r.get(2)?,
                name: r.get(3)?,
                sort_order: r.get(4)?,
                is_enabled: r.get::<_, i64>(5)? != 0,
            })
        })
        .map_err(dberr)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(dberr)?;
    Ok(v)
}

pub fn dict_upsert(conn: &mut Connection, who: Actor<'_>, d: &DictItem, now: i64) -> R<i64> {
    let (dtype, code, name) = (d.dtype.trim(), d.code.trim(), d.name.trim());
    let ok_type = !dtype.is_empty()
        && dtype.len() <= 32
        && dtype
            .chars()
            .all(|c| c.is_ascii_lowercase() || c == '_' || c.is_ascii_digit());
    if !ok_type {
        return Err(field_error(
            "字典类型",
            "只能用小写字母、数字和下划线（≤32 位）",
        ));
    }
    if code.is_empty() || code.chars().count() > 32 || code.chars().any(|c| c.is_control()) {
        return Err(field_error("编码", "必填且不超过 32 字"));
    }
    if name.is_empty() || name.chars().count() > 50 || name.chars().any(|c| c.is_control()) {
        return Err(field_error("名称", "必填且不超过 50 字"));
    }
    let tx = begin(conn)?;
    let res = match d.id {
        Some(id) => tx
            .execute(
                "UPDATE dict_item SET dtype=?1, code=?2, name=?3, sort_order=?4, is_enabled=?5 WHERE id=?6",
                params![dtype, code, name, d.sort_order, d.is_enabled, id],
            )
            .and_then(|n| if n == 0 { Err(rusqlite::Error::QueryReturnedNoRows) } else { Ok(id) }),
        None => tx
            .execute(
                "INSERT INTO dict_item(dtype, code, name, sort_order, is_enabled) VALUES (?1,?2,?3,?4,?5)",
                params![dtype, code, name, d.sort_order, d.is_enabled],
            )
            .map(|_| tx.last_insert_rowid()),
    };
    let id = match res {
        Ok(id) => id,
        Err(rusqlite::Error::QueryReturnedNoRows) => {
            return Err(CoreError::new(ErrorCode::NotFound))
        }
        Err(e) if is_unique_violation(&e) => {
            return Err(conflict("该类型下已有相同编码，请换一个编码后保存。"))
        }
        Err(e) => return Err(dberr(e)),
    };
    audit_tx(
        &tx,
        now,
        who,
        "DICT_UPDATE",
        "dict_item",
        &id.to_string(),
        json!({"dtype": dtype, "code": code, "name": name, "enabled": d.is_enabled}),
    )?;
    tx.commit().map_err(dberr)?;
    Ok(id)
}

pub fn dict_delete(conn: &mut Connection, who: Actor<'_>, id: i64, now: i64) -> R<()> {
    let tx = begin(conn)?;
    let row: Option<(String, String)> = tx
        .query_row(
            "SELECT dtype, code FROM dict_item WHERE id=?1",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(dberr)?;
    let (dtype, code) = row.ok_or_else(|| CoreError::new(ErrorCode::NotFound))?;
    if dtype == "ptype" {
        if let Ok(c) = code.parse::<i64>() {
            let used: i64 = tx
                .query_row(
                    "SELECT COUNT(*) FROM participant WHERE ptype=?1",
                    params![c],
                    |r| r.get(0),
                )
                .map_err(dberr)?;
            if used > 0 {
                return Err(conflict(&format!(
                    "仍有 {used} 位人员使用该类型，请先修改他们的类型，或改为“停用”。"
                )));
            }
        }
    }
    tx.execute("DELETE FROM dict_item WHERE id=?1", params![id])
        .map_err(dberr)?;
    audit_tx(
        &tx,
        now,
        who,
        "DICT_UPDATE",
        "dict_item",
        &id.to_string(),
        json!({"deleted": true, "dtype": dtype, "code": code}),
    )?;
    tx.commit().map_err(dberr)
}

// ───────────── 敏感词 ─────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SensitiveWord {
    pub id: Option<i64>,
    pub word: String,
    pub category: i64,
    #[serde(default = "yes")]
    pub is_enabled: bool,
}

fn clean_word(w: &str, category: i64) -> R<String> {
    let w = w.trim();
    if w.is_empty() || w.chars().count() > 30 || w.chars().any(|c| c.is_control()) {
        return Err(field_error("敏感词", "必填且不超过 30 字"));
    }
    if !(0..=3).contains(&category) {
        return Err(field_error("分类", "取值应为 0–3"));
    }
    Ok(w.to_string())
}

pub fn sw_page(
    conn: &Connection,
    keyword: Option<&str>,
    category: Option<i64>,
    pg: PageReq,
) -> R<Page<SensitiveWord>> {
    let mut w = vec!["1=1".to_string()];
    let mut p: Vec<Sql> = vec![];
    if let Some(k) = keyword.map(str::trim).filter(|k| !k.is_empty()) {
        w.push("word LIKE ? ESCAPE '\\'".into());
        p.push(Sql::Text(format!("%{}%", like_escape(k))));
    }
    if let Some(c) = category {
        w.push("category = ?".into());
        p.push(Sql::Integer(c));
    }
    let w = w.join(" AND ");
    let total: i64 = conn
        .query_row(
            &format!("SELECT COUNT(*) FROM sensitive_word WHERE {w}"),
            params_from_iter(p.iter()),
            |r| r.get(0),
        )
        .map_err(dberr)?;
    let (off, size) = pg.offset();
    p.push(Sql::Integer(size));
    p.push(Sql::Integer(off));
    let mut st = conn
        .prepare(&format!(
            "SELECT id, word, category, is_enabled FROM sensitive_word WHERE {w} ORDER BY id DESC LIMIT ? OFFSET ?"
        ))
        .map_err(dberr)?;
    let items = st
        .query_map(params_from_iter(p.iter()), |r| {
            Ok(SensitiveWord {
                id: r.get(0)?,
                word: r.get(1)?,
                category: r.get(2)?,
                is_enabled: r.get::<_, i64>(3)? != 0,
            })
        })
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

pub fn sw_upsert(conn: &mut Connection, who: Actor<'_>, s: &SensitiveWord, now: i64) -> R<i64> {
    let word = clean_word(&s.word, s.category)?;
    let tx = begin(conn)?;
    let res = match s.id {
        Some(id) => tx
            .execute(
                "UPDATE sensitive_word SET word=?1, category=?2, is_enabled=?3 WHERE id=?4",
                params![word, s.category, s.is_enabled, id],
            )
            .and_then(|n| {
                if n == 0 {
                    Err(rusqlite::Error::QueryReturnedNoRows)
                } else {
                    Ok(id)
                }
            }),
        None => tx
            .execute(
                "INSERT INTO sensitive_word(word, category, is_enabled) VALUES (?1,?2,?3)",
                params![word, s.category, s.is_enabled],
            )
            .map(|_| tx.last_insert_rowid()),
    };
    let id = match res {
        Ok(id) => id,
        Err(rusqlite::Error::QueryReturnedNoRows) => {
            return Err(CoreError::new(ErrorCode::NotFound))
        }
        Err(e) if is_unique_violation(&e) => {
            return Err(conflict("该敏感词已存在，无需重复添加。"))
        }
        Err(e) => return Err(dberr(e)),
    };
    // 审计不记词本身，避免日志里堆积敏感内容；只记条目 id 与分类
    audit_tx(
        &tx,
        now,
        who,
        "SENSITIVE_UPDATE",
        "sensitive_word",
        &id.to_string(),
        json!({"category": s.category, "enabled": s.is_enabled}),
    )?;
    tx.commit().map_err(dberr)?;
    Ok(id)
}

pub fn sw_delete(conn: &mut Connection, who: Actor<'_>, id: i64, now: i64) -> R<()> {
    let tx = begin(conn)?;
    let n = tx
        .execute("DELETE FROM sensitive_word WHERE id=?1", params![id])
        .map_err(dberr)?;
    if n == 0 {
        return Err(CoreError::new(ErrorCode::NotFound));
    }
    audit_tx(
        &tx,
        now,
        who,
        "SENSITIVE_UPDATE",
        "sensitive_word",
        &id.to_string(),
        json!({"deleted": true}),
    )?;
    tx.commit().map_err(dberr)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SwImportReport {
    pub inserted: usize,
    pub skipped: usize,
    pub invalid: usize,
}

/// 批量导入（每行一个词），已存在的去重跳过。
pub fn sw_import(
    conn: &mut Connection,
    who: Actor<'_>,
    text: &str,
    category: i64,
    now: i64,
) -> R<SwImportReport> {
    if text.len() > 2 * 1024 * 1024 {
        return Err(field_error("导入内容", "过大，请拆分后分批导入"));
    }
    let tx = begin(conn)?;
    let (mut inserted, mut skipped, mut invalid) = (0, 0, 0);
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        match clean_word(line, category) {
            Err(_) => invalid += 1,
            Ok(w) => {
                let n = tx
                    .execute(
                        "INSERT OR IGNORE INTO sensitive_word(word, category, is_enabled) VALUES (?1,?2,1)",
                        params![w, category],
                    )
                    .map_err(dberr)?;
                if n == 1 {
                    inserted += 1
                } else {
                    skipped += 1
                }
            }
        }
    }
    audit_tx(
        &tx,
        now,
        who,
        "SENSITIVE_UPDATE",
        "sensitive_word",
        "import",
        json!({"inserted": inserted, "skipped": skipped, "invalid": invalid, "category": category}),
    )?;
    tx.commit().map_err(dberr)?;
    Ok(SwImportReport {
        inserted,
        skipped,
        invalid,
    })
}

// ───────────── 帮助文章 ─────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HelpArticle {
    pub id: Option<i64>,
    pub category: String,
    pub title: String,
    pub content: String,
    #[serde(default)]
    pub sort_order: i64,
    #[serde(default, skip_deserializing)]
    pub updated_at: i64,
}

pub fn help_list(
    conn: &Connection,
    category: Option<&str>,
    keyword: Option<&str>,
) -> R<Vec<HelpArticle>> {
    let like = keyword
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .map(|k| format!("%{}%", like_escape(k)));
    let mut st = conn
        .prepare(
            "SELECT id, category, title, content, sort_order, updated_at FROM help_article
             WHERE (?1 IS NULL OR category = ?1)
               AND (?2 IS NULL OR title LIKE ?2 ESCAPE '\\' OR content LIKE ?2 ESCAPE '\\')
             ORDER BY sort_order, id",
        )
        .map_err(dberr)?;
    let v = st
        .query_map(params![category, like], |r| {
            Ok(HelpArticle {
                id: r.get(0)?,
                category: r.get(1)?,
                title: r.get(2)?,
                content: r.get(3)?,
                sort_order: r.get(4)?,
                updated_at: r.get(5)?,
            })
        })
        .map_err(dberr)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(dberr)?;
    Ok(v)
}

pub fn help_upsert(conn: &mut Connection, who: Actor<'_>, a: &HelpArticle, now: i64) -> R<i64> {
    let (cat, title) = (a.category.trim(), a.title.trim());
    if cat.is_empty() || cat.chars().count() > 30 {
        return Err(field_error("分类", "必填且不超过 30 字"));
    }
    if title.is_empty() || title.chars().count() > 100 {
        return Err(field_error("标题", "必填且不超过 100 字"));
    }
    if a.content.chars().count() > 50_000 {
        return Err(field_error("正文", "过长（≤5 万字）"));
    }
    // 入库前清洗：存储的永远是安全 HTML（防 XSS）
    let content = sanitize_html(&a.content);
    let tx = begin(conn)?;
    let id = match a.id {
        Some(id) => {
            let n = tx
                .execute(
                    "UPDATE help_article SET category=?1, title=?2, content=?3, sort_order=?4,
                            updated_by=?5, updated_at=?6 WHERE id=?7",
                    params![cat, title, content, a.sort_order, who.username, now, id],
                )
                .map_err(dberr)?;
            if n == 0 {
                return Err(CoreError::new(ErrorCode::NotFound));
            }
            id
        }
        None => {
            tx.execute(
                "INSERT INTO help_article(category, title, content, sort_order, updated_by, updated_at)
                 VALUES (?1,?2,?3,?4,?5,?6)",
                params![cat, title, content, a.sort_order, who.username, now],
            )
            .map_err(dberr)?;
            tx.last_insert_rowid()
        }
    };
    audit_tx(
        &tx,
        now,
        who,
        "HELP_UPDATE",
        "help_article",
        &id.to_string(),
        json!({"title": title}),
    )?;
    tx.commit().map_err(dberr)?;
    Ok(id)
}

pub fn help_delete(conn: &mut Connection, who: Actor<'_>, id: i64, now: i64) -> R<()> {
    let tx = begin(conn)?;
    let n = tx
        .execute("DELETE FROM help_article WHERE id=?1", params![id])
        .map_err(dberr)?;
    if n == 0 {
        return Err(CoreError::new(ErrorCode::NotFound));
    }
    audit_tx(
        &tx,
        now,
        who,
        "HELP_UPDATE",
        "help_article",
        &id.to_string(),
        json!({"deleted": true}),
    )?;
    tx.commit().map_err(dberr)
}

#[cfg(test)]
mod tests;
