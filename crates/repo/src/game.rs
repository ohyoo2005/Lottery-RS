//! 抽奖品玩法：上场的人抽“签”，签里有奖项和空签（谢谢参与），不放回。
//!
//! 公平性：开场时用系统熵生成种子，公示“种子 + 签构成”的哈希；全部签一次洗好，第 k 个上场的人拿第 k 张，
//! 事后可按种子复算。中奖记录写入 `win_record`，每个奖项用一个 `kind=2` 的轮次做容器，领奖与台账沿用原流程。
//! 本玩法不支持内定。

use crate::common::{audit_tx, begin, dberr, Actor, R};
use crate::round::{
    open_seed, push_event, remaining, require_active, seal_seed, unique_claim_code,
};
use lottery_core::activity::{RULE_BAN, RULE_FIXED};
use lottery_core::draw::*;
use lottery_core::{CoreError, ErrorCode};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::json;

/// 场次状态沿用轮次取值：进行中 / 已结束 / 已作废。
pub const GAME_OPEN: i64 = ROUND_DRAWING;
/// 空签数量上限。
pub const MAX_BLANKS: i64 = 5000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenReq {
    pub activity_id: i64,
    pub name: String,
    pub ap_ids: Vec<i64>,
    pub blank_count: i64,
    #[serde(default)]
    pub allow_winners: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameItem {
    pub ap_id: i64,
    pub round_id: i64,
    pub prize_name: String,
    pub qty: i64,
    /// 还没被抽走的签数
    pub left: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameTurn {
    pub seq: i64,
    pub participant_id: i64,
    pub staff_no: String,
    pub name: String,
    pub department: String,
    /// `None` 表示空签
    pub ap_id: Option<i64>,
    pub prize_name: Option<String>,
    pub claim_code: Option<String>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameView {
    pub id: i64,
    pub activity_id: i64,
    pub name: String,
    pub status: i64,
    pub blank_count: i64,
    pub blank_left: i64,
    pub tickets_left: i64,
    pub allow_winners: bool,
    pub seed_hash: String,
    pub created_at: i64,
    pub items: Vec<GameItem>,
    pub turns: Vec<GameTurn>,
    /// 结束或作废后才公开
    pub seed_hex: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub id: i64,
    pub staff_no: String,
    pub name: String,
    pub department: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameCheck {
    pub ok: bool,
    pub note: String,
}

fn invalid(msg: &str) -> CoreError {
    CoreError::with_msg(ErrorCode::InvalidParam, msg)
}
fn conflict(msg: &str) -> CoreError {
    CoreError::with_msg(ErrorCode::StateConflict, msg)
}

/// 开场：生成全部签并公示哈希。开场即生效，不设草稿。
pub fn open(conn: &mut Connection, who: Actor<'_>, req: &OpenReq, now: i64) -> R<i64> {
    let name = req.name.trim();
    if name.is_empty() || name.chars().count() > 30 {
        return Err(invalid("请填写场次名称（30 字以内）。"));
    }
    if !(0..=MAX_BLANKS).contains(&req.blank_count) {
        return Err(invalid("空签数量应为 0 到 5000。"));
    }
    let mut aps = req.ap_ids.clone();
    aps.sort_unstable();
    aps.dedup();
    if aps.is_empty() {
        return Err(invalid("请至少选择一个奖项。"));
    }
    let tx = begin(conn)?;
    require_active(&tx, req.activity_id)?;
    let busy: i64 = tx
        .query_row(
            "SELECT (SELECT COUNT(*) FROM prize_game WHERE activity_id=?1 AND status=?2)
                  + (SELECT COUNT(*) FROM draw_round WHERE activity_id=?1 AND kind<>2 AND status IN (?2,?3))",
            params![req.activity_id, GAME_OPEN, ROUND_PENDING],
            |x| x.get(0),
        )
        .map_err(dberr)?;
    if busy > 0 {
        return Err(conflict(
            "还有正在进行或待确认的抽奖，请先完成它，再开始“抽奖品”。",
        ));
    }
    let mut items = Vec::with_capacity(aps.len());
    for ap in &aps {
        let row: Option<(i64, String)> = tx
            .query_row(
                "SELECT ap.prize_id, p.name FROM activity_prize ap JOIN prize p ON p.id=ap.prize_id
                 WHERE ap.id=?1 AND ap.activity_id=?2",
                params![ap, req.activity_id],
                |x| Ok((x.get(0)?, x.get(1)?)),
            )
            .optional()
            .map_err(dberr)?;
        let (prize_id, prize_name) = row.ok_or_else(|| invalid("所选奖项不属于当前活动。"))?;
        let used: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM draw_round WHERE ap_id=?1 AND status<>?2",
                params![ap, ROUND_VOIDED],
                |x| x.get(0),
            )
            .map_err(dberr)?;
        if used > 0 {
            return Err(conflict(&format!(
                "“{prize_name}”已经建过轮次，请只选还没建过轮次的奖项。"
            )));
        }
        let fixed: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM staff_prize_rule WHERE prize_id=?1 AND activity_id=?2 AND rule_type=?3",
                params![prize_id, req.activity_id, RULE_FIXED],
                |x| x.get(0),
            )
            .map_err(dberr)?;
        if fixed > 0 {
            return Err(conflict(&format!(
                "“{prize_name}”设置了指定中奖人，“抽奖品”不支持指定中奖。请删除该规则，或改用抽人轮次。"
            )));
        }
        let qty = remaining(&tx, *ap)?;
        if qty <= 0 {
            return Err(CoreError::with_msg(
                ErrorCode::QuotaFull,
                format!("“{prize_name}”没有剩余名额，请取消勾选。"),
            ));
        }
        items.push((*ap, qty));
    }
    let seed = new_seed()?;
    tx.execute(
        "INSERT INTO prize_game(activity_id, name, status, blank_count, allow_winners, seed, seed_hash, algo_ver,
                                created_by, created_at)
         VALUES (?1,?2,?3,?4,?5,?6,'',?7,?8,?9)",
        params![req.activity_id, name, GAME_OPEN, req.blank_count, req.allow_winners as i64, seal_seed(&seed)?,
                GAME_ALGO_VER, who.username, now],
    )
    .map_err(dberr)?;
    let id = tx.last_insert_rowid();
    let hash = game_hash(&seed, id, &items, req.blank_count);
    tx.execute(
        "UPDATE prize_game SET seed_hash=?1 WHERE id=?2",
        params![hash, id],
    )
    .map_err(dberr)?;
    for (ap, qty) in &items {
        tx.execute(
            "INSERT INTO draw_round(activity_id, ap_id, name, kind, status, repeat_policy, batch_size, algo_ver,
                                    created_by, created_at, started_at)
             VALUES (?1,?2,?3,?4,?5,?6,1,?7,?8,?9,?9)",
            params![req.activity_id, ap, name, KIND_GAME, ROUND_DRAWING, POLICY_ACTIVITY, GAME_ALGO_VER,
                    who.username, now],
        )
        .map_err(dberr)?;
        let round = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO prize_game_item(game_id, ap_id, round_id, qty) VALUES (?1,?2,?3,?4)",
            params![id, ap, round, qty],
        )
        .map_err(dberr)?;
        push_event(
            &tx,
            round,
            now,
            who.username,
            "game_open",
            &json!({"gameId": id, "qty": qty}),
        )?;
    }
    audit_tx(
        &tx,
        now,
        who,
        "GAME_OPEN",
        "game",
        &id.to_string(),
        json!({"prizes": items.len(), "blanks": req.blank_count, "allowWinners": req.allow_winners}),
    )?;
    tx.commit().map_err(dberr)?;
    Ok(id)
}

struct Head {
    activity_id: i64,
    name: String,
    status: i64,
    blanks: i64,
    allow_winners: bool,
    seed: Vec<u8>,
    seed_hash: String,
    created_at: i64,
}

fn head(c: &Connection, id: i64) -> R<Head> {
    c.query_row(
        "SELECT activity_id, name, status, blank_count, allow_winners, seed, seed_hash, created_at
         FROM prize_game WHERE id=?1",
        params![id],
        |x| {
            Ok(Head {
                activity_id: x.get(0)?,
                name: x.get(1)?,
                status: x.get(2)?,
                blanks: x.get(3)?,
                allow_winners: x.get::<_, i64>(4)? == 1,
                seed: x.get(5)?,
                seed_hash: x.get(6)?,
                created_at: x.get(7)?,
            })
        },
    )
    .optional()
    .map_err(dberr)?
    .ok_or_else(|| CoreError::new(ErrorCode::NotFound))
}

fn items(c: &Connection, id: i64) -> R<Vec<GameItem>> {
    let mut st = c
        .prepare(
            "SELECT i.ap_id, i.round_id, p.name, i.qty,
                    i.qty - (SELECT COUNT(*) FROM prize_game_turn t WHERE t.game_id=i.game_id AND t.ap_id=i.ap_id)
             FROM prize_game_item i JOIN activity_prize ap ON ap.id=i.ap_id JOIN prize p ON p.id=ap.prize_id
             WHERE i.game_id=?1 ORDER BY i.ap_id",
        )
        .map_err(dberr)?;
    let rows = st
        .query_map(params![id], |x| {
            Ok(GameItem {
                ap_id: x.get(0)?,
                round_id: x.get(1)?,
                prize_name: x.get(2)?,
                qty: x.get(3)?,
                left: x.get(4)?,
            })
        })
        .map_err(dberr)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(dberr)?;
    Ok(rows)
}

fn turns(c: &Connection, id: i64) -> R<Vec<GameTurn>> {
    let mut st = c
        .prepare(
            "SELECT t.seq, t.participant_id, pa.staff_no, pa.name, pa.department, t.ap_id, w.prize_name,
                    w.claim_code, t.created_at
             FROM prize_game_turn t JOIN participant pa ON pa.id=t.participant_id
             LEFT JOIN win_record w ON w.id=t.win_id WHERE t.game_id=?1 ORDER BY t.seq",
        )
        .map_err(dberr)?;
    let rows = st
        .query_map(params![id], |x| {
            Ok(GameTurn {
                seq: x.get(0)?,
                participant_id: x.get(1)?,
                staff_no: x.get(2)?,
                name: x.get(3)?,
                department: x.get(4)?,
                ap_id: x.get(5)?,
                prize_name: x.get(6)?,
                claim_code: x.get(7)?,
                created_at: x.get(8)?,
            })
        })
        .map_err(dberr)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(dberr)?;
    Ok(rows)
}

pub fn get(c: &Connection, id: i64) -> R<GameView> {
    let h = head(c, id)?;
    let items = items(c, id)?;
    let turns = turns(c, id)?;
    let blank_left = h.blanks - turns.iter().filter(|t| t.ap_id.is_none()).count() as i64;
    let tickets_left = blank_left + items.iter().map(|i| i.left).sum::<i64>();
    let seed_hex = if h.status == GAME_OPEN {
        None
    } else {
        open_seed(h.seed).ok().map(hex::encode)
    };
    Ok(GameView {
        id,
        activity_id: h.activity_id,
        name: h.name,
        status: h.status,
        blank_count: h.blanks,
        blank_left,
        tickets_left,
        allow_winners: h.allow_winners,
        seed_hash: h.seed_hash,
        created_at: h.created_at,
        items,
        turns,
        seed_hex,
    })
}

/// 活动内最近的一场（含已结束、已作废）。
pub fn latest(c: &Connection, activity_id: i64) -> R<Option<GameView>> {
    let id: Option<i64> = c
        .query_row(
            "SELECT id FROM prize_game WHERE activity_id=?1 ORDER BY id DESC LIMIT 1",
            params![activity_id],
            |x| x.get(0),
        )
        .optional()
        .map_err(dberr)?;
    id.map(|i| get(c, i)).transpose()
}

const ELIGIBLE_SQL: &str = "FROM prize_game g
    JOIN activity_member m ON m.activity_id=g.activity_id
    JOIN participant p ON p.id=m.participant_id
    WHERE g.id=?1 AND p.status=0
      AND NOT EXISTS (SELECT 1 FROM prize_game_turn t WHERE t.game_id=g.id AND t.participant_id=p.id)
      AND NOT EXISTS (SELECT 1 FROM staff_prize_rule r
            JOIN activity_prize ap ON ap.prize_id=r.prize_id
            JOIN prize_game_item i ON i.ap_id=ap.id AND i.game_id=g.id
            WHERE r.participant_id=p.id AND r.rule_type=?2 AND (r.activity_id IS NULL OR r.activity_id=g.activity_id))
      AND (g.allow_winners=1 OR NOT EXISTS (SELECT 1 FROM win_record w
            WHERE w.participant_id=p.id AND w.activity_id=g.activity_id AND w.claim_status<>3))";

/// 可以上场的人（按工号、姓名、部门搜索）。
pub fn candidates(c: &Connection, id: i64, keyword: &str, limit: i64) -> R<Vec<Candidate>> {
    let like = format!(
        "%{}%",
        keyword
            .trim()
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_")
    );
    let sql = format!(
        "SELECT p.id, p.staff_no, p.name, p.department {ELIGIBLE_SQL}
           AND (p.staff_no LIKE ?3 ESCAPE '\\' OR p.name LIKE ?3 ESCAPE '\\' OR p.department LIKE ?3 ESCAPE '\\')
         ORDER BY p.staff_no LIMIT ?4"
    );
    let mut st = c.prepare(&sql).map_err(dberr)?;
    let rows = st
        .query_map(params![id, RULE_BAN, like, limit.clamp(1, 50)], |x| {
            Ok(Candidate {
                id: x.get(0)?,
                staff_no: x.get(1)?,
                name: x.get(2)?,
                department: x.get(3)?,
            })
        })
        .map_err(dberr)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(dberr)?;
    Ok(rows)
}

/// 一个人上场抽一次。
pub fn turn(
    conn: &mut Connection,
    who: Actor<'_>,
    id: i64,
    participant_id: i64,
    now: i64,
) -> R<GameTurn> {
    let tx = begin(conn)?;
    let h = head(&tx, id)?;
    if h.status != GAME_OPEN {
        return Err(conflict("本场已经结束，请开始新的场次。"));
    }
    require_active(&tx, h.activity_id)?;
    let eligible_sql = format!("SELECT COUNT(*) {ELIGIBLE_SQL} AND p.id=?3");
    let ok: i64 = tx
        .query_row(&eligible_sql, params![id, RULE_BAN, participant_id], |x| {
            x.get(0)
        })
        .map_err(dberr)?;
    if ok == 0 {
        return Err(CoreError::with_msg(
            ErrorCode::NoEligible,
            "这个人本场不能抽：已经抽过、已中过奖、被禁奖或不在活动名单里。请换一位。",
        ));
    }
    let list = items(&tx, id)?;
    let spec: Vec<(i64, i64)> = list.iter().map(|i| (i.ap_id, i.qty)).collect();
    let seed = open_seed(h.seed)?;
    if game_hash(&seed, id, &spec, h.blanks) != h.seed_hash {
        return Err(CoreError::new(ErrorCode::PoolMismatch));
    }
    let tickets = shuffle_tickets(&seed, id, &spec, h.blanks);
    let done: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM prize_game_turn WHERE game_id=?1",
            params![id],
            |x| x.get(0),
        )
        .map_err(dberr)?;
    let Some(&ticket) = tickets.get(done as usize) else {
        return Err(CoreError::with_msg(
            ErrorCode::QuotaFull,
            "签已经全部抽完，请结束本场。",
        ));
    };
    let item = list.iter().find(|i| i.ap_id == ticket);
    let (mut win_id, mut claim_code) = (None, None);
    if let Some(it) = item {
        if remaining(&tx, it.ap_id)? <= 0 {
            return Err(CoreError::new(ErrorCode::QuotaFull));
        }
        let code = unique_claim_code(&tx)?;
        tx.execute(
            "INSERT INTO win_record(round_id, activity_id, ap_id, participant_id, prize_name, prize_level,
                staff_no, name, department, ptype, seq, draw_time, drawn_by, claim_status, claim_code, is_fixed, created_at)
             SELECT ?1, ?2, ap.id, pa.id, pr.name, pr.level, pa.staff_no, pa.name, pa.department, pa.ptype,
                (SELECT COALESCE(MAX(seq),0)+1 FROM win_record WHERE round_id=?1), ?3, ?4, 0, ?5, 0, ?3
             FROM activity_prize ap JOIN prize pr ON pr.id=ap.prize_id, participant pa
             WHERE ap.id=?6 AND pa.id=?7",
            params![it.round_id, h.activity_id, now, who.username, code, it.ap_id, participant_id],
        )
        .map_err(dberr)?;
        win_id = Some(tx.last_insert_rowid());
        claim_code = Some(code);
    }
    let seq = done + 1;
    tx.execute(
        "INSERT INTO prize_game_turn(game_id, seq, participant_id, ap_id, win_id, drawn_by, created_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7)",
        params![id, seq, participant_id, item.map(|i| i.ap_id), win_id, who.username, now],
    )
    .map_err(dberr)?;
    audit_tx(
        &tx,
        now,
        who,
        "GAME_TURN",
        "game",
        &id.to_string(),
        json!({"seq": seq, "participantId": participant_id, "apId": item.map(|i| i.ap_id)}),
    )?;
    let (staff_no, name, department): (String, String, String) = tx
        .query_row(
            "SELECT staff_no, name, department FROM participant WHERE id=?1",
            params![participant_id],
            |x| Ok((x.get(0)?, x.get(1)?, x.get(2)?)),
        )
        .map_err(dberr)?;
    tx.commit().map_err(dberr)?;
    Ok(GameTurn {
        seq,
        participant_id,
        staff_no,
        name,
        department,
        ap_id: item.map(|i| i.ap_id),
        prize_name: item.map(|i| i.prize_name.clone()),
        claim_code,
        created_at: now,
    })
}

/// 按种子复算整场：签构成未被改动、每个上场者拿到的就是第 k 张、中奖记录一一对应。
pub fn check(c: &Connection, id: i64) -> R<GameCheck> {
    let h = head(c, id)?;
    let list = items(c, id)?;
    let spec: Vec<(i64, i64)> = list.iter().map(|i| (i.ap_id, i.qty)).collect();
    let bad = |note: &str| {
        Ok(GameCheck {
            ok: false,
            note: note.into(),
        })
    };
    let Ok(seed) = open_seed(h.seed) else {
        return bad("种子无法解封");
    };
    if game_hash(&seed, id, &spec, h.blanks) != h.seed_hash {
        return bad("签的构成或种子与开场公示的哈希不符");
    }
    let tickets = shuffle_tickets(&seed, id, &spec, h.blanks);
    for (i, t) in turns(c, id)?.iter().enumerate() {
        let want = tickets.get(i).copied();
        if t.seq != i as i64 + 1 || want != Some(t.ap_id.unwrap_or(0)) {
            return bad("抽取结果与按种子复算的不一致");
        }
    }
    let mismatch: i64 = c
        .query_row(
            "SELECT (SELECT COUNT(*) FROM prize_game_turn t LEFT JOIN win_record w ON w.id=t.win_id
                      WHERE t.game_id=?1 AND t.ap_id IS NOT NULL
                        AND (w.id IS NULL OR w.ap_id<>t.ap_id OR w.participant_id<>t.participant_id))
                  + (SELECT COUNT(*) FROM win_record w JOIN prize_game_item i ON i.round_id=w.round_id
                      WHERE i.game_id=?1 AND NOT EXISTS (SELECT 1 FROM prize_game_turn t WHERE t.win_id=w.id))",
            params![id],
            |x| x.get(0),
        )
        .map_err(dberr)?;
    if mismatch > 0 {
        return bad("中奖记录与抽取记录不一致");
    }
    Ok(GameCheck {
        ok: true,
        note: "一致".into(),
    })
}

/// 结束本场：复算通过后，容器轮次记为已完成（之后即可领奖核销）。
pub fn close(conn: &mut Connection, who: Actor<'_>, id: i64, now: i64) -> R<()> {
    let tx = begin(conn)?;
    if head(&tx, id)?.status != GAME_OPEN {
        return Err(conflict("本场已经结束。"));
    }
    if !check(&tx, id)?.ok {
        return Err(CoreError::new(ErrorCode::PoolMismatch));
    }
    tx.execute(
        "UPDATE prize_game SET status=?1, closed_at=?2 WHERE id=?3",
        params![ROUND_FINISHED, now, id],
    )
    .map_err(dberr)?;
    tx.execute(
        "UPDATE draw_round SET status=?1, finished_at=?2 WHERE id IN (SELECT round_id FROM prize_game_item WHERE game_id=?3)",
        params![ROUND_FINISHED, now, id],
    )
    .map_err(dberr)?;
    audit_tx(
        &tx,
        now,
        who,
        "GAME_CLOSE",
        "game",
        &id.to_string(),
        json!({}),
    )?;
    tx.commit().map_err(dberr)
}

/// 作废进行中的场次：中奖记录作废保留，奖项名额释放，可重新开场。
pub fn void(conn: &mut Connection, who: Actor<'_>, id: i64, reason: &str, now: i64) -> R<()> {
    let reason = reason.trim();
    if reason.is_empty() || reason.chars().count() > 200 {
        return Err(invalid("请填写作废理由（200 字以内），便于日后追溯。"));
    }
    let tx = begin(conn)?;
    if head(&tx, id)?.status != GAME_OPEN {
        return Err(conflict(
            "只有进行中的场次可以整场作废；已结束的请在中奖台账里逐条处理。",
        ));
    }
    tx.execute(
        "UPDATE prize_game SET status=?1, closed_at=?2, void_reason=?3 WHERE id=?4",
        params![ROUND_VOIDED, now, reason, id],
    )
    .map_err(dberr)?;
    tx.execute(
        "UPDATE draw_round SET status=?1, voided_at=?2, void_reason=?3
         WHERE id IN (SELECT round_id FROM prize_game_item WHERE game_id=?4)",
        params![ROUND_VOIDED, now, reason, id],
    )
    .map_err(dberr)?;
    let n = tx
        .execute(
            "UPDATE win_record SET claim_status=3, void_reason=?1
             WHERE round_id IN (SELECT round_id FROM prize_game_item WHERE game_id=?2) AND claim_status<>3",
            params![reason, id],
        )
        .map_err(dberr)?;
    audit_tx(
        &tx,
        now,
        who,
        "GAME_VOID",
        "game",
        &id.to_string(),
        json!({"records": n, "reason": reason}),
    )?;
    tx.commit().map_err(dberr)
}

#[cfg(test)]
mod tests;
