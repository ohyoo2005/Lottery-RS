//! 公平性报告（§10.2-H `fairness_report`，红线 F1/F3）：自包含 HTML，可直接对外公示。
//!
//! 内容：算法说明、逐轮 seed_hash / 名单池指纹 / 池人数、开奖后公开的种子、内定披露、复算指南。
//! 不含手机号。所有动态文本经 HTML 转义。

use crate::common::{audit_tx, begin, dberr, Actor, R};
use lottery_core::activity::RULE_FIXED;
use lottery_core::constants::ALGO_VER;
use lottery_core::draw::{round_status_label, GAME_ALGO_VER, ROUND_PENDING};
use lottery_core::{CoreError, ErrorCode};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::json;
use std::fmt::Write;

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// “抽奖品”场次公示：签的构成、哈希、结束后公开的种子与复算结论。
fn write_games(conn: &Connection, activity_id: i64, h: &mut String) -> R<()> {
    let ids: Vec<i64> = {
        let mut st = conn
            .prepare("SELECT id FROM prize_game WHERE activity_id=?1 ORDER BY id")
            .map_err(dberr)?;
        let v = st
            .query_map(params![activity_id], |r| r.get(0))
            .map_err(dberr)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(dberr)?;
        v
    };
    if ids.is_empty() {
        return Ok(());
    }
    let _ = write!(
        h,
        "<h2>抽奖品场次</h2><p>开场时公示 seed_hash = SHA256(\"game-v1\" ‖ 种子 ‖ 场次编号 ‖ 各奖项签数 ‖ 空签数)。\
         全部签按种子一次洗好（算法版本 <code>{GAME_ALGO_VER}</code>），第 k 个上场的人拿第 k 张，不放回；本玩法不支持指定中奖人。</p>\
         <table><tr><th>场次</th><th>状态</th><th>签的构成</th><th>seed_hash</th><th>种子</th><th>已抽人次</th><th>复算</th></tr>"
    );
    for id in ids {
        let g = crate::game::get(conn, id)?;
        let mut parts: Vec<String> = g
            .items
            .iter()
            .map(|i| format!("{}×{}（奖项编号 {}）", esc(&i.prize_name), i.qty, i.ap_id))
            .collect();
        parts.push(format!("空签×{}", g.blank_count));
        let _ = write!(
            h,
            "<tr><td>{id} · {}</td><td>{}</td><td>{}</td><td><code>{}</code></td><td>{}</td><td>{}</td><td>{}</td></tr>",
            esc(&g.name),
            round_status_label(g.status),
            parts.join("，"),
            g.seed_hash,
            g.seed_hex
                .map(|s| format!("<code>{s}</code>"))
                .unwrap_or_else(|| "本场结束前不公开".into()),
            g.turns.len(),
            esc(&crate::game::check(conn, id)?.note),
        );
    }
    h.push_str("</table>");
    Ok(())
}

pub fn fairness_report(
    conn: &mut Connection,
    who: Actor<'_>,
    activity_id: i64,
    now: i64,
) -> R<Vec<u8>> {
    let name: String = conn
        .query_row(
            "SELECT name FROM activity WHERE id=?1",
            params![activity_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(dberr)?
        .ok_or_else(|| CoreError::new(ErrorCode::NotFound))?;
    let mut h = String::new();
    let _ = write!(
        h,
        "<!doctype html><html lang=\"zh-CN\"><head><meta charset=\"utf-8\"><title>公平性报告 · {n}</title>\
         <style>body{{font:15px/1.7 sans-serif;max-width:900px;margin:24px auto;padding:0 16px}}table{{border-collapse:collapse;width:100%;margin:8px 0}}\
         td,th{{border:1px solid #ccc;padding:4px 8px;text-align:left;word-break:break-all}}code{{background:#f4f4f4;padding:0 4px}}</style></head><body>\
         <h1>公平性报告</h1><p>活动：<b>{n}</b>　生成时间戳（毫秒）：{now}</p>\
         <h2>一、算法说明</h2><ol>\
         <li>开奖前先<b>冻结名单池</b>并固化快照，公示快照指纹 member_hash 与种子承诺 seed_hash。</li>\
         <li>种子由操作系统随机数生成（32 字节），seed_hash = SHA256(\"commit-v1\" ‖ 种子 ‖ 轮次编号)。开奖确认前种子不公开。</li>\
         <li>每次抽取用 SHA256(\"draw-v1\" ‖ 种子 ‖ 轮次编号 ‖ 第几次抽取) 派生 ChaCha20 随机流，对按权重展开的候选名单做 Fisher–Yates 洗牌，依次取不重复的人（算法版本 <code>{a}</code>）。</li>\
         <li>动画只是表演，结果在数据库事务中已经确定。</li></ol>",
        n = esc(&name),
        a = ALGO_VER
    );
    h.push_str("<h2>二、逐轮公示</h2>");
    {
        let mut st = conn
            .prepare(
                "SELECT r.id, r.name, r.kind, r.status, r.seed_hash, s.member_hash, s.total, r.seed, r.algo_ver, p.name
                 FROM draw_round r JOIN activity_prize ap ON ap.id=r.ap_id JOIN prize p ON p.id=ap.prize_id
                 LEFT JOIN pool_snapshot s ON s.id=r.pool_snapshot_id WHERE r.activity_id=?1 AND r.kind<>2 ORDER BY r.id",
            )
            .map_err(dberr)?;
        let rows = st
            .query_map(params![activity_id], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, Option<String>>(4)?,
                    r.get::<_, Option<String>>(5)?,
                    r.get::<_, Option<i64>>(6)?,
                    r.get::<_, Option<Vec<u8>>>(7)?,
                    r.get::<_, String>(8)?,
                    r.get::<_, String>(9)?,
                ))
            })
            .map_err(dberr)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(dberr)?;
        if rows.is_empty() {
            h.push_str("<p>尚无轮次。</p>");
        }
        for (id, rname, kind, status, sh, mh, total, seed, algo, prize) in rows {
            let seed_txt = match (&seed, status >= ROUND_PENDING) {
                (Some(s), true) => hex::encode(s),
                (_, false) => "开奖确认前不公开".to_string(),
                _ => "无".to_string(),
            };
            let _ = write!(
                h,
                "<h3>轮次 #{id} {} {}</h3><table><tr><th>奖项</th><td>{}</td></tr><tr><th>状态</th><td>{}</td></tr>\
                 <tr><th>名单池人数</th><td>{}</td></tr><tr><th>seed_hash（开奖前公示）</th><td>{}</td></tr>\
                 <tr><th>member_hash（名单池指纹）</th><td>{}</td></tr><tr><th>种子（开奖后公开）</th><td>{}</td></tr>\
                 <tr><th>算法版本</th><td>{}</td></tr></table>",
                esc(&rname),
                if kind == 1 { "（补抽）" } else { "" },
                esc(&prize),
                round_status_label(status),
                total.map(|t| t.to_string()).unwrap_or_else(|| "未冻结".into()),
                esc(sh.as_deref().unwrap_or("未冻结")),
                esc(mh.as_deref().unwrap_or("未冻结")),
                esc(&seed_txt),
                esc(&algo),
            );
        }
    }
    write_games(conn, activity_id, &mut h)?;
    h.push_str("<h2>三、内定披露</h2>");
    {
        let mut st = conn
            .prepare(
                "SELECT p.name, p.staff_no, pz.name, x.reason FROM staff_prize_rule x
                 JOIN participant p ON p.id=x.participant_id JOIN prize pz ON pz.id=x.prize_id
                 WHERE x.activity_id=?1 AND x.rule_type=?2 ORDER BY x.id",
            )
            .map_err(dberr)?;
        let rules = st
            .query_map(params![activity_id, RULE_FIXED], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                ))
            })
            .map_err(dberr)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(dberr)?;
        let fixed_wins: i64 = conn
            .query_row("SELECT COUNT(*) FROM win_record WHERE activity_id=?1 AND is_fixed=1 AND claim_status<>3", params![activity_id], |r| r.get(0))
            .map_err(dberr)?;
        let _ = write!(
            h,
            "<p>本活动内定规则 {} 条；有效的内定中奖记录 {} 条（系统内部逐条记录，中奖名单与台账不另作标注，以本节为准）。</p>",
            rules.len(),
            fixed_wins
        );
        if !rules.is_empty() {
            h.push_str("<table><tr><th>姓名</th><th>工号</th><th>奖项</th><th>理由</th></tr>");
            for (n, no, pz, why) in rules {
                let _ = write!(
                    h,
                    "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                    esc(&n),
                    esc(&no),
                    esc(&pz),
                    esc(&why)
                );
            }
            h.push_str("</table>");
        }
    }
    h.push_str(
        "<h2>四、如何验证</h2><ol><li>开奖前记录公示的 seed_hash 与 member_hash。</li>\
         <li>开奖确认后，用公开的种子按上述公式重新计算 seed_hash，应与开奖前公示一致。</li>\
         <li>在系统“抽奖控制台 → 复算验证”中，系统会用种子与名单池快照逐次重放抽取，并与落库的中奖记录比对。</li></ol></body></html>",
    );
    let tx = begin(conn)?;
    audit_tx(
        &tx,
        now,
        who,
        "FAIRNESS_REPORT",
        "activity",
        &activity_id.to_string(),
        json!({"bytes": h.len()}),
    )?;
    tx.commit().map_err(dberr)?;
    Ok(h.into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::round::{self, UpsertReq};
    use crate::testutil::*;
    use crate::{activity, rule};
    use lottery_core::activity::Action;

    #[test]
    fn report_reveals_seed_only_after_confirm_and_escapes() {
        let mut c = db();
        let (a, pz, ap) = activity_with_prize(&mut c, 3);
        let ids: Vec<i64> = (0..6)
            .map(|i| person(&mut c, &format!("E{i}"), "人"))
            .collect();
        // 录入层已拒绝尖括号；这里直接改库，验证报告层自身仍会转义（纵深防御）
        c.execute(
            "UPDATE participant SET name='<b>甲</b>' WHERE id=?1",
            rusqlite::params![ids[0]],
        )
        .unwrap();
        activity::pool_add(&mut c, WHO, a, Some(&ids), 1).unwrap();
        activity::set_status(&mut c, WHO, a, Action::Activate, 2).unwrap();
        rule::set(
            &mut c,
            WHO,
            &rule::SetReq {
                activity_id: Some(a),
                prize_id: pz,
                participant_ids: vec![ids[0]],
                rule_type: 1,
                reason: "老板<指定>".into(),
            },
            3,
        )
        .unwrap();
        let r = round::upsert(
            &mut c,
            WHO,
            &UpsertReq {
                id: None,
                activity_id: a,
                ap_id: ap,
                name: "一轮".into(),
                repeat_policy: 1,
                batch_size: 2,
            },
            4,
        )
        .unwrap();
        let f = round::freeze(&mut c, WHO, r, 5).unwrap();
        round::start(&mut c, WHO, r, 6).unwrap();
        round::draw(&mut c, WHO, r, 7).unwrap();
        let seed: Vec<u8> = c
            .query_row("SELECT seed FROM draw_round WHERE id=?1", [r], |x| x.get(0))
            .unwrap();
        let seed_hex = hex::encode(seed);
        let before = String::from_utf8(fairness_report(&mut c, WHO, a, 10).unwrap()).unwrap();
        assert!(before.contains(&f.seed_hash) && before.contains(&f.member_hash));
        assert!(!before.contains(&seed_hex), "开奖前不得公开种子");
        assert!(before.contains("开奖确认前不公开"));
        round::finish(&mut c, WHO, r, 11).unwrap();
        let after = String::from_utf8(fairness_report(&mut c, WHO, a, 12).unwrap()).unwrap();
        assert!(after.contains(&seed_hex));
        // 内定披露 + 转义
        assert!(
            after.contains("内定规则 1 条")
                && after.contains("&lt;指定&gt;")
                && !after.contains("<b>甲")
        );
        assert_eq!(audit_count(&c, "FAIRNESS_REPORT"), 2);
        assert_eq!(
            fairness_report(&mut c, WHO, 999, 1).unwrap_err().code,
            ErrorCode::NotFound
        );
    }
}
