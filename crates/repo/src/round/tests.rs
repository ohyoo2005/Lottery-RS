use super::*;
use crate::testutil::*;
use crate::{activity, rule};
use lottery_core::activity::Action;

/// 造一个已激活、名单池 n 人、奖项 qty 个名额的活动。返回 (activity, prize, ap, people)。
fn setup(c: &mut Connection, qty: i64, n: usize) -> (i64, i64, i64, Vec<i64>) {
    let (a, pz, ap) = activity_with_prize(c, qty);
    let people: Vec<i64> = (0..n)
        .map(|i| person(c, &format!("E{i:03}"), &format!("人{i}")))
        .collect();
    activity::pool_add(c, WHO, a, Some(&people), 200).unwrap();
    activity::set_status(c, WHO, a, Action::Activate, 300).unwrap();
    (a, pz, ap, people)
}

fn mk(c: &mut Connection, a: i64, ap: i64, policy: i64, batch: i64) -> i64 {
    upsert(
        c,
        WHO,
        &UpsertReq {
            id: None,
            activity_id: a,
            ap_id: ap,
            name: "第一轮".into(),
            repeat_policy: policy,
            batch_size: batch,
        },
        400,
    )
    .unwrap()
}

fn to_drawing(c: &mut Connection, r: i64) {
    freeze(c, WHO, r, 500).unwrap();
    start(c, WHO, r, 501).unwrap();
}

#[test]
fn upsert_validates_and_only_draft_editable() {
    let mut c = db();
    let (a, _, ap, _) = setup(&mut c, 3, 10);
    let bad = upsert(
        &mut c,
        WHO,
        &UpsertReq {
            id: None,
            activity_id: a,
            ap_id: ap,
            name: "x".into(),
            repeat_policy: 1,
            batch_size: 4,
        },
        1,
    );
    assert_eq!(bad.unwrap_err().code, ErrorCode::QuotaFull);
    let bad = upsert(
        &mut c,
        WHO,
        &UpsertReq {
            id: None,
            activity_id: a,
            ap_id: ap,
            name: " ".into(),
            repeat_policy: 1,
            batch_size: 1,
        },
        1,
    );
    assert_eq!(bad.unwrap_err().code, ErrorCode::InvalidParam);
    let bad = upsert(
        &mut c,
        WHO,
        &UpsertReq {
            id: None,
            activity_id: a,
            ap_id: ap,
            name: "x".into(),
            repeat_policy: 9,
            batch_size: 1,
        },
        1,
    );
    assert_eq!(bad.unwrap_err().code, ErrorCode::InvalidParam);
    let r = mk(&mut c, a, ap, 1, 2);
    freeze(&mut c, WHO, r, 500).unwrap();
    let e = upsert(
        &mut c,
        WHO,
        &UpsertReq {
            id: Some(r),
            activity_id: a,
            ap_id: ap,
            name: "改".into(),
            repeat_policy: 1,
            batch_size: 1,
        },
        600,
    );
    assert_eq!(e.unwrap_err().code, ErrorCode::IllegalTransition);
    assert_eq!(
        delete(&mut c, WHO, r, 601).unwrap_err().code,
        ErrorCode::IllegalTransition
    );
    assert_eq!(audit_count(&c, "ROUND_UPSERT"), 1);
}

#[test]
fn freeze_requires_active_activity_and_enough_pool() {
    let mut c = db();
    let (a, pz, ap) = activity_with_prize(&mut c, 5);
    let p: Vec<i64> = (0..3)
        .map(|i| person(&mut c, &format!("E{i}"), "人"))
        .collect();
    activity::pool_add(&mut c, WHO, a, Some(&p), 200).unwrap();
    let r = mk(&mut c, a, ap, 1, 4);
    // 活动草稿 → E4006
    assert_eq!(
        freeze(&mut c, WHO, r, 1).unwrap_err().code,
        ErrorCode::ActivityInactive
    );
    activity::set_status(&mut c, WHO, a, Action::Activate, 300).unwrap();
    // 池 3 < 批 4 → E4002
    assert_eq!(
        freeze(&mut c, WHO, r, 1).unwrap_err().code,
        ErrorCode::PoolTooSmall
    );
    // 禁奖规则使池缩小
    rule::set(
        &mut c,
        WHO,
        &rule::SetReq {
            activity_id: Some(a),
            prize_id: pz,
            participant_ids: vec![p[0]],
            rule_type: 2,
            reason: "测试".into(),
        },
        1,
    )
    .unwrap();
    delete(&mut c, WHO, r, 1).unwrap();
    let r2 = mk(&mut c, a, ap, 1, 3);
    assert_eq!(
        freeze(&mut c, WHO, r2, 1).unwrap_err().code,
        ErrorCode::PoolTooSmall
    );
}

#[test]
fn freeze_snapshots_pool_and_publishes_seed_hash_only() {
    let mut c = db();
    let (a, _, ap, people) = setup(&mut c, 3, 10);
    // 禁抽的人不进池
    participant_ban(&mut c, people[9]);
    let r = mk(&mut c, a, ap, 1, 2);
    let f = freeze(&mut c, WHO, r, 500).unwrap();
    assert_eq!(f.pool_total, 9);
    assert_eq!(f.seed_hash.len(), 64);
    let v = get(&c, r).unwrap();
    assert_eq!(
        (v.status, v.pool_total, v.seed_hash.as_deref()),
        (ROUND_FROZEN, Some(9), Some(f.seed_hash.as_str()))
    );
    // 视图里不会出现种子；冻结后验证不泄露种子
    let rep = verify(&mut c, WHO, r, 510).unwrap();
    assert!(!rep.revealed && rep.seed_hex.is_none() && rep.member_hash_ok && rep.ok);
    // 重复冻结 → E4004
    assert_eq!(
        freeze(&mut c, WHO, r, 511).unwrap_err().code,
        ErrorCode::IllegalTransition
    );
}

fn participant_ban(c: &mut Connection, id: i64) {
    c.execute("UPDATE participant SET status=1 WHERE id=?1", [id])
        .unwrap();
}

#[test]
fn unfreeze_discards_snapshot_and_seed() {
    let mut c = db();
    let (a, _, ap, _) = setup(&mut c, 3, 10);
    let r = mk(&mut c, a, ap, 1, 2);
    let f1 = freeze(&mut c, WHO, r, 500).unwrap();
    unfreeze(&mut c, WHO, r, 501).unwrap();
    assert_eq!(
        c.query_row("SELECT COUNT(*) FROM pool_member", [], |x| x
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
    let v = get(&c, r).unwrap();
    assert_eq!(
        (v.status, v.seed_hash.is_none(), v.pool_total),
        (ROUND_DRAFT, true, None)
    );
    // 再冻结得到新的种子
    let f2 = freeze(&mut c, WHO, r, 502).unwrap();
    assert_ne!(f1.seed_hash, f2.seed_hash);
}

#[test]
fn start_requires_frozen() {
    let mut c = db();
    let (a, _, ap, _) = setup(&mut c, 3, 10);
    let r = mk(&mut c, a, ap, 1, 2);
    assert_eq!(
        start(&mut c, WHO, r, 1).unwrap_err().code,
        ErrorCode::IllegalTransition
    );
    assert_eq!(
        draw(&mut c, WHO, r, 1).unwrap_err().code,
        ErrorCode::IllegalTransition
    );
}

#[test]
fn draw_writes_records_events_audit_atomically() {
    let mut c = db();
    let (a, _, ap, _) = setup(&mut c, 5, 20);
    let r = mk(&mut c, a, ap, 1, 3);
    to_drawing(&mut c, r);
    let out = draw(&mut c, WHO, r, 600).unwrap();
    assert_eq!(out.winners.len(), 3);
    assert_eq!(
        (out.drawn_count, out.remaining_qty, out.quota_full),
        (3, 2, false)
    );
    assert_eq!(
        out.winners.iter().map(|w| w.seq).collect::<Vec<_>>(),
        vec![1, 2, 3]
    );
    assert!(out
        .winners
        .iter()
        .all(|w| w.claim_code.len() == 8 && !w.is_fixed));
    assert_eq!(audit_count(&c, "LOTTERY_DRAW"), 1);
    let ev = events(&c, r).unwrap();
    assert_eq!(ev.iter().filter(|e| e.kind == "draw").count(), 1);
    assert_eq!(ev.iter().filter(|e| e.kind == "winners").count(), 1);
    // 第二批只剩 2 名额：自动裁到 2
    let out = draw(&mut c, WHO, r, 601).unwrap();
    assert_eq!(out.winners.len(), 2);
    assert!(out.quota_full);
    assert_eq!(
        draw(&mut c, WHO, r, 602).unwrap_err().code,
        ErrorCode::QuotaFull
    );
    // 审计链完整、审计里没有姓名/工号以外的敏感内容
    assert!(crate::audit::verify_all(&c).unwrap().ok());
}

#[test]
fn activity_unique_policy_excludes_prior_winners() {
    let mut c = db();
    let (a, _, ap, _) = setup(&mut c, 6, 6);
    let r1 = mk(&mut c, a, ap, 1, 3);
    to_drawing(&mut c, r1);
    let w1 = draw(&mut c, WHO, r1, 600).unwrap().winners;
    finish(&mut c, WHO, r1, 601).unwrap();
    confirm(&mut c, WHO, r1, 602).unwrap();
    let other = bind_second_prize(&mut c, a);
    let r2 = mk(&mut c, a, other, 1, 3);
    to_drawing(&mut c, r2);
    let w2 = draw(&mut c, WHO, r2, 603).unwrap().winners;
    let s1: Vec<i64> = w1.iter().map(|w| w.participant_id).collect();
    assert!(w2.iter().all(|w| !s1.contains(&w.participant_id)));
}

#[test]
fn allow_repeat_policy_lets_prior_winners_in_again() {
    let mut c = db();
    let (a, _, ap, _) = setup(&mut c, 6, 3);
    let r1 = mk(&mut c, a, ap, 2, 3);
    to_drawing(&mut c, r1);
    draw(&mut c, WHO, r1, 600).unwrap();
    finish(&mut c, WHO, r1, 601).unwrap();
    confirm(&mut c, WHO, r1, 602).unwrap();
    let other = bind_second_prize(&mut c, a);
    let r2 = mk(&mut c, a, other, 2, 3);
    to_drawing(&mut c, r2);
    assert_eq!(draw(&mut c, WHO, r2, 603).unwrap().winners.len(), 3);
}

#[test]
fn round_unique_policy_conflict_is_e4003_and_empty_is_e4007() {
    let mut c = db();
    let (a, _, ap, people) = setup(&mut c, 6, 4);
    let r = mk(&mut c, a, ap, 0, 3);
    to_drawing(&mut c, r);
    draw(&mut c, WHO, r, 600).unwrap(); // 抽走 3，池剩 1
    assert_eq!(
        draw(&mut c, WHO, r, 601).unwrap_err().code,
        ErrorCode::RepeatPolicy
    );
    // 冻结后其余人被禁抽 → 无可抽
    for p in &people {
        participant_ban(&mut c, *p);
    }
    assert_eq!(
        draw(&mut c, WHO, r, 602).unwrap_err().code,
        ErrorCode::NoEligible
    );
    // 失败不留痕：事件、记录数不变
    assert_eq!(
        events(&c, r)
            .unwrap()
            .iter()
            .filter(|e| e.kind == "draw")
            .count(),
        1
    );
}

#[test]
fn fixed_rule_wins_first_and_is_disclosed() {
    let mut c = db();
    let (a, pz, ap, people) = setup(&mut c, 3, 20);
    rule::set(
        &mut c,
        WHO,
        &rule::SetReq {
            activity_id: Some(a),
            prize_id: pz,
            participant_ids: vec![people[4]],
            rule_type: 1,
            reason: "老板指定".into(),
        },
        1,
    )
    .unwrap();
    let r = mk(&mut c, a, ap, 1, 3);
    to_drawing(&mut c, r);
    let out = draw(&mut c, WHO, r, 600).unwrap();
    let fixed: Vec<_> = out.winners.iter().filter(|w| w.is_fixed).collect();
    assert_eq!(fixed.len(), 1);
    assert_eq!(fixed[0].participant_id, people[4]);
    let ev = events(&c, r).unwrap();
    let d = ev.iter().find(|e| e.kind == "draw").unwrap();
    assert_eq!(d.payload["fixedWinners"][0].as_i64(), Some(people[4]));
}

#[test]
fn strategy_is_locked_after_freeze_but_status_changes_still_exclude() {
    let mut c = db();
    let (a, pz, ap, people) = setup(&mut c, 3, 4);
    let r = mk(&mut c, a, ap, 1, 3);
    to_drawing(&mut c, r);
    // PV-33：冻结后不允许再改内定/禁奖
    let e = rule::set(
        &mut c,
        WHO,
        &rule::SetReq {
            activity_id: Some(a),
            prize_id: pz,
            participant_ids: vec![people[0]],
            rule_type: 2,
            reason: "测试".into(),
        },
        1,
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::StateConflict);
    // 但人员被改为禁抽仍会在抽取时剔除（安全优先）
    c.execute("UPDATE participant SET status=1 WHERE id=?1", [people[0]])
        .unwrap();
    let out = draw(&mut c, WHO, r, 600).unwrap();
    assert!(out.winners.iter().all(|w| w.participant_id != people[0]));
    let ev = events(&c, r).unwrap();
    assert_eq!(
        ev.iter().find(|e| e.kind == "draw").unwrap().payload["excluded"].as_i64(),
        Some(1)
    );
}

#[test]
fn tampered_snapshot_is_detected_e4008() {
    let mut c = db();
    let (a, _, ap, _) = setup(&mut c, 3, 10);
    let r = mk(&mut c, a, ap, 1, 2);
    to_drawing(&mut c, r);
    c.execute(
        "UPDATE pool_member SET weight=9 WHERE id=(SELECT MIN(id) FROM pool_member)",
        [],
    )
    .unwrap();
    assert_eq!(
        draw(&mut c, WHO, r, 600).unwrap_err().code,
        ErrorCode::PoolMismatch
    );
    assert_eq!(
        c.query_row("SELECT COUNT(*) FROM win_record", [], |x| x
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
}

#[test]
fn tampered_seed_is_detected_e4008() {
    let mut c = db();
    let (a, _, ap, _) = setup(&mut c, 3, 10);
    let r = mk(&mut c, a, ap, 1, 2);
    to_drawing(&mut c, r);
    c.execute("UPDATE draw_round SET seed=zeroblob(32) WHERE id=?1", [r])
        .unwrap();
    assert_eq!(
        draw(&mut c, WHO, r, 600).unwrap_err().code,
        ErrorCode::PoolMismatch
    );
}

#[test]
fn inactive_activity_blocks_draw() {
    let mut c = db();
    let (a, _, ap, _) = setup(&mut c, 3, 10);
    let r = mk(&mut c, a, ap, 1, 2);
    to_drawing(&mut c, r);
    activity::set_status(&mut c, WHO, a, Action::Pause, 550).unwrap();
    assert_eq!(
        draw(&mut c, WHO, r, 600).unwrap_err().code,
        ErrorCode::ActivityInactive
    );
}

#[test]
fn finish_confirm_void_state_flow() {
    let mut c = db();
    let (a, _, ap, _) = setup(&mut c, 5, 20);
    let r = mk(&mut c, a, ap, 1, 2);
    to_drawing(&mut c, r);
    assert_eq!(
        finish(&mut c, WHO, r, 1).unwrap_err().code,
        ErrorCode::IllegalTransition
    ); // 一人未抽
    draw(&mut c, WHO, r, 600).unwrap();
    // drawing 态不能作废（修订）
    assert_eq!(
        void(&mut c, WHO, r, "错了", 601).unwrap_err().code,
        ErrorCode::IllegalTransition
    );
    finish(&mut c, WHO, r, 602).unwrap();
    assert_eq!(
        void(&mut c, WHO, r, "  ", 603).unwrap_err().code,
        ErrorCode::InvalidParam
    );
    void(&mut c, WHO, r, "主持人误触", 604).unwrap();
    let v = get(&c, r).unwrap();
    assert_eq!(
        (
            v.status,
            v.void_reason.as_deref(),
            v.remaining_qty,
            v.drawn_count
        ),
        (ROUND_VOIDED, Some("主持人误触"), 5, 0)
    );
    assert!(winners(&c, r, false).unwrap().is_empty());
    assert_eq!(winners(&c, r, true).unwrap().len(), 2);
    // 终态不能再确认
    assert_eq!(
        confirm(&mut c, WHO, r, 605).unwrap_err().code,
        ErrorCode::IllegalTransition
    );
}

#[test]
fn confirm_finishes_and_blocks_void() {
    let mut c = db();
    let (a, _, ap, _) = setup(&mut c, 5, 20);
    let r = mk(&mut c, a, ap, 1, 2);
    to_drawing(&mut c, r);
    draw(&mut c, WHO, r, 600).unwrap();
    finish(&mut c, WHO, r, 601).unwrap();
    confirm(&mut c, WHO, r, 602).unwrap();
    let v = get(&c, r).unwrap();
    assert_eq!(
        (v.status, v.finished_at, v.remaining_qty),
        (ROUND_FINISHED, Some(602), 3)
    );
    assert_eq!(
        void(&mut c, WHO, r, "晚了", 603).unwrap_err().code,
        ErrorCode::IllegalTransition
    );
}

#[test]
fn redraw_requires_finished_and_free_quota_and_links_parent() {
    let mut c = db();
    let (a, _, ap, _) = setup(&mut c, 2, 20);
    let r = mk(&mut c, a, ap, 1, 2);
    to_drawing(&mut c, r);
    draw(&mut c, WHO, r, 600).unwrap();
    finish(&mut c, WHO, r, 601).unwrap();
    assert_eq!(
        redraw(&mut c, WHO, r, "弃奖", 1, 602).unwrap_err().code,
        ErrorCode::IllegalTransition
    );
    confirm(&mut c, WHO, r, 602).unwrap();
    // 名额已满 → E4005
    assert_eq!(
        redraw(&mut c, WHO, r, "弃奖", 1, 603).unwrap_err().code,
        ErrorCode::QuotaFull
    );
    // 一人作废后空出 1 个名额
    c.execute(
        "UPDATE win_record SET claim_status=3, void_reason='x' WHERE round_id=?1 AND seq=1",
        [r],
    )
    .unwrap();
    assert_eq!(
        redraw(&mut c, WHO, r, " ", 1, 604).unwrap_err().code,
        ErrorCode::InvalidParam
    );
    let n = redraw(&mut c, WHO, r, "弃奖补抽", 5, 605).unwrap();
    let v = get(&c, n).unwrap();
    assert_eq!(
        (v.kind, v.parent_round_id, v.batch_size, v.status),
        (1, Some(r), 1, ROUND_DRAFT)
    );
    assert_eq!(
        redraw(&mut c, WHO, 9999, "x", 1, 606).unwrap_err().code,
        ErrorCode::RedrawBroken
    );
}

#[test]
fn verify_replays_all_draws_after_reveal() {
    let mut c = db();
    let (a, pz, ap, people) = setup(&mut c, 8, 30);
    rule::set(
        &mut c,
        WHO,
        &rule::SetReq {
            activity_id: Some(a),
            prize_id: pz,
            participant_ids: vec![people[2]],
            rule_type: 1,
            reason: "内定".into(),
        },
        1,
    )
    .unwrap();
    let r = mk(&mut c, a, ap, 1, 3);
    to_drawing(&mut c, r);
    draw(&mut c, WHO, r, 600).unwrap();
    draw(&mut c, WHO, r, 601).unwrap();
    // 开奖中不公开种子
    let rep = verify(&mut c, WHO, r, 602).unwrap();
    assert!(!rep.revealed && rep.seed_hex.is_none());
    finish(&mut c, WHO, r, 603).unwrap();
    let rep = verify(&mut c, WHO, r, 604).unwrap();
    assert!(rep.revealed && rep.ok && rep.seed_hash_ok == Some(true));
    assert_eq!(rep.draws.len(), 2);
    assert!(rep.draws.iter().all(|d| d.ok));
    assert_eq!(rep.seed_hex.as_ref().map(String::len), Some(64));
    assert_eq!(audit_count(&c, "FAIRNESS_VERIFY"), 2);
}

#[test]
fn verify_detects_tampered_result() {
    let mut c = db();
    let (a, _, ap, people) = setup(&mut c, 8, 30);
    let r = mk(&mut c, a, ap, 1, 3);
    to_drawing(&mut c, r);
    draw(&mut c, WHO, r, 600).unwrap();
    finish(&mut c, WHO, r, 601).unwrap();
    // 篡改中奖记录：把 seq=1 的人换成池里另一个人
    let cur: i64 = c
        .query_row(
            "SELECT participant_id FROM win_record WHERE round_id=?1 AND seq=1",
            [r],
            |x| x.get(0),
        )
        .unwrap();
    let other = people.iter().find(|p| **p != cur).unwrap();
    c.execute(
        "UPDATE win_record SET participant_id=?1 WHERE round_id=?2 AND seq=1",
        rusqlite::params![other, r],
    )
    .unwrap();
    let rep = verify(&mut c, WHO, r, 602).unwrap();
    assert!(!rep.ok);
    assert!(rep.draws.iter().any(|d| !d.ok));
}

#[test]
fn verify_detects_tampered_seed_hash_and_snapshot() {
    let mut c = db();
    let (a, _, ap, _) = setup(&mut c, 8, 30);
    let r = mk(&mut c, a, ap, 1, 3);
    to_drawing(&mut c, r);
    draw(&mut c, WHO, r, 600).unwrap();
    finish(&mut c, WHO, r, 601).unwrap();
    c.execute("UPDATE draw_round SET seed_hash='00' WHERE id=?1", [r])
        .unwrap();
    assert_eq!(
        verify(&mut c, WHO, r, 602).unwrap().seed_hash_ok,
        Some(false)
    );
    c.execute(
        "UPDATE pool_member SET weight=weight+1 WHERE id=(SELECT MIN(id) FROM pool_member)",
        [],
    )
    .unwrap();
    assert!(!verify(&mut c, WHO, r, 603).unwrap().member_hash_ok);
}

#[test]
fn unfinished_scan_lists_drawing_rounds() {
    let mut c = db();
    let (a, _, ap, _) = setup(&mut c, 5, 20);
    let r = mk(&mut c, a, ap, 1, 2);
    assert!(unfinished(&c).unwrap().is_empty());
    to_drawing(&mut c, r);
    draw(&mut c, WHO, r, 600).unwrap();
    let u = unfinished(&c).unwrap();
    assert_eq!((u.len(), u[0].drawn_count), (1, 2));
}

#[test]
fn display_state_prefers_active_round_and_includes_style() {
    let mut c = db();
    let (a, _, ap, _) = setup(&mut c, 5, 20);
    assert!(display_state(&c, a).unwrap().round.is_none());
    let r = mk(&mut c, a, ap, 1, 2);
    to_drawing(&mut c, r);
    draw(&mut c, WHO, r, 600).unwrap();
    let s = display_state(&c, a).unwrap();
    assert_eq!(s.round.as_ref().map(|x| x.id), Some(r));
    assert_eq!(s.winners.len(), 2);
    assert_eq!(s.activity_name, "年会");
    assert!(s.style.is_object());
}

#[test]
fn audit_and_events_never_contain_phone() {
    let mut c = db();
    let (a, _, ap, people) = setup(&mut c, 5, 5);
    c.execute(
        "UPDATE participant SET phone_mask='138****8000' WHERE id=?1",
        [people[0]],
    )
    .unwrap();
    let r = mk(&mut c, a, ap, 1, 5);
    to_drawing(&mut c, r);
    draw(&mut c, WHO, r, 600).unwrap();
    let audit: String = c
        .query_row("SELECT group_concat(detail) FROM audit_log", [], |x| {
            x.get(0)
        })
        .unwrap();
    let ev: String = c
        .query_row("SELECT group_concat(payload) FROM draw_event", [], |x| {
            x.get(0)
        })
        .unwrap();
    for s in [audit, ev] {
        assert!(!s.contains("13800138000") && !s.contains("138****8000"));
    }
    // 大屏状态 DTO 里也没有手机号字段
    let st = serde_json::to_string(&display_state(&c, a).unwrap()).unwrap();
    assert!(!st.contains("phone"));
}

#[test]
fn forfeit_redraw_round_shows_the_free_slot_and_can_draw_it() {
    let mut c = db();
    let (a, _, ap, _) = setup(&mut c, 2, 20);
    let r = mk(&mut c, a, ap, 1, 2);
    to_drawing(&mut c, r);
    draw(&mut c, WHO, r, 600).unwrap();
    finish(&mut c, WHO, r, 601).unwrap();
    confirm(&mut c, WHO, r, 602).unwrap();
    c.execute(
        "UPDATE win_record SET claim_status=2 WHERE round_id=?1 AND seq=1",
        [r],
    )
    .unwrap();
    assert_eq!(crate::activity::get(&c, a).unwrap().prizes[0].redraw_qty, 1);
    let n = redraw(&mut c, WHO, r, "弃奖补抽", 1, 603).unwrap();
    assert_eq!(
        get(&c, n).unwrap().remaining_qty,
        1,
        "界面按它决定能否点抽取"
    );
    assert_eq!(get(&c, r).unwrap().remaining_qty, 0);
    to_drawing(&mut c, n);
    assert_eq!(draw(&mut c, WHO, n, 604).unwrap().winners.len(), 1);
    assert_eq!(get(&c, n).unwrap().remaining_qty, 0);
    assert_eq!(get(&c, r).unwrap().remaining_qty, 0);
    // 奖项进度不出现负数
    let d = crate::activity::get(&c, a).unwrap();
    assert_eq!((d.prizes[0].remaining_qty, d.prizes[0].redraw_qty), (0, 0));
}

#[test]
fn confirm_auto_verifies_and_refuses_tampered_results() {
    let mut c = db();
    let (a, _, ap, people) = setup(&mut c, 2, 20);
    let r = mk(&mut c, a, ap, 1, 2);
    to_drawing(&mut c, r);
    draw(&mut c, WHO, r, 600).unwrap();
    finish(&mut c, WHO, r, 601).unwrap();
    let winner: i64 = c
        .query_row(
            "SELECT participant_id FROM win_record WHERE round_id=?1 AND seq=1",
            [r],
            |x| x.get(0),
        )
        .unwrap();
    let other = people
        .iter()
        .find(|p| {
            let n: i64 = c
                .query_row(
                    "SELECT COUNT(*) FROM win_record WHERE participant_id=?1",
                    [**p],
                    |x| x.get(0),
                )
                .unwrap();
            n == 0
        })
        .copied()
        .unwrap();
    let swap = "UPDATE win_record SET participant_id=?1 WHERE round_id=?2 AND seq=1";
    c.execute(swap, [other, r]).unwrap();
    let e = confirm(&mut c, WHO, r, 602).unwrap_err();
    assert_eq!(e.code, ErrorCode::PoolMismatch);
    assert!(e.msg.contains("诊断包"), "{}", e.msg);
    assert_eq!(get(&c, r).unwrap().status, ROUND_PENDING);
    c.execute(swap, [winner, r]).unwrap();
    confirm(&mut c, WHO, r, 603).unwrap();
}

fn bind_second_prize(c: &mut Connection, a: i64) -> i64 {
    let pz = crate::prize::upsert(
        c,
        WHO,
        &crate::prize::PrizeReq {
            id: None,
            name: "二等奖".into(),
            level: 2,
            remark: "".into(),
            is_enabled: true,
        },
        100,
    )
    .unwrap();
    activity::prize_bind(
        c,
        WHO,
        &activity::BindReq {
            activity_id: a,
            prize_id: pz,
            total_qty: 3,
            unlock_hint: "".into(),
        },
        100,
    )
    .unwrap()
}

fn fix_person(
    c: &mut Connection,
    a: i64,
    pz: i64,
    p: i64,
) -> Result<Vec<i64>, lottery_core::CoreError> {
    rule::set(
        c,
        WHO,
        &rule::SetReq {
            activity_id: Some(a),
            prize_id: pz,
            participant_ids: vec![p],
            rule_type: 1,
            reason: "年度贡献".into(),
        },
        450,
    )
}

#[test]
fn fixed_person_outside_pool_is_rejected_instead_of_silently_skipped() {
    let mut c = db();
    let (a, pz, ap, people) = setup(&mut c, 3, 10);
    let outsider = person(&mut c, "X001", "场外人员");
    let e = fix_person(&mut c, a, pz, outsider).unwrap_err();
    assert_eq!(e.code, ErrorCode::StateConflict);
    assert!(e.msg.contains("名单池"));
    // 设置后又被移出名单池：冻结时必须拦下
    fix_person(&mut c, a, pz, people[2]).unwrap();
    activity::pool_remove(&mut c, WHO, a, &[people[2]], 460).unwrap();
    let r = mk(&mut c, a, ap, 1, 3);
    let e = freeze(&mut c, WHO, r, 500).unwrap_err();
    assert_eq!(e.code, ErrorCode::StateConflict);
    assert!(!e.msg.contains("E002"), "提示不得泄露内定对象");
}

#[test]
fn fixed_person_excluded_by_repeat_policy_blocks_freeze() {
    let mut c = db();
    let (a, pz, ap, people) = setup(&mut c, 3, 3);
    let other = bind_second_prize(&mut c, a);
    let r1 = mk(&mut c, a, other, 1, 3);
    to_drawing(&mut c, r1);
    draw(&mut c, WHO, r1, 600).unwrap(); // 全员都已中过别的奖
    finish(&mut c, WHO, r1, 601).unwrap();
    confirm(&mut c, WHO, r1, 602).unwrap();
    fix_person(&mut c, a, pz, people[0]).unwrap();
    let r = mk(&mut c, a, ap, 1, 1);
    assert_eq!(
        freeze(&mut c, WHO, r, 700).unwrap_err().code,
        ErrorCode::StateConflict
    );
    // 允许重复时可以冻结并如约抽中
    delete(&mut c, WHO, r, 700).unwrap();
    let r = mk(&mut c, a, ap, 2, 1);
    to_drawing(&mut c, r);
    let out = draw(&mut c, WHO, r, 800).unwrap();
    assert_eq!(out.winners[0].participant_id, people[0]);
}

#[test]
fn fixed_person_wins_only_once_per_prize() {
    let mut c = db();
    let (a, pz, ap, people) = setup(&mut c, 3, 30);
    fix_person(&mut c, a, pz, people[7]).unwrap();
    let r = mk(&mut c, a, ap, 2, 1);
    to_drawing(&mut c, r);
    assert_eq!(
        draw(&mut c, WHO, r, 600).unwrap().winners[0].participant_id,
        people[7]
    );
    let second = draw(&mut c, WHO, r, 601).unwrap();
    assert!(!second.winners[0].is_fixed, "同一奖项不应重复指定同一人");
    finish(&mut c, WHO, r, 602).unwrap();
    assert!(verify(&mut c, WHO, r, 603).unwrap().ok);
}

#[test]
fn a_prize_gets_only_one_round_until_it_is_voided_or_deleted() {
    let mut c = db();
    let (a, _, ap, _) = setup(&mut c, 3, 5);
    let r1 = mk(&mut c, a, ap, 1, 1);
    let again = UpsertReq {
        id: None,
        activity_id: a,
        ap_id: ap,
        name: "又一轮".into(),
        repeat_policy: 1,
        batch_size: 1,
    };
    assert_eq!(
        upsert(&mut c, WHO, &again, 1).unwrap_err().code,
        ErrorCode::StateConflict
    );
    // 编辑自己不受限制
    upsert(
        &mut c,
        WHO,
        &UpsertReq {
            id: Some(r1),
            ..again.clone()
        },
        2,
    )
    .unwrap();
    // 作废后该奖项可重新建轮次
    to_drawing(&mut c, r1);
    draw(&mut c, WHO, r1, 3).unwrap();
    finish(&mut c, WHO, r1, 3).unwrap();
    void(&mut c, WHO, r1, "重来", 3).unwrap();
    upsert(&mut c, WHO, &again, 4).unwrap();
}
