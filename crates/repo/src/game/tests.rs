use super::*;
use crate::testutil::*;
use crate::{activity, round};
use lottery_core::activity::Action;

fn setup(c: &mut Connection, qty: i64, n: usize) -> (i64, i64, i64, Vec<i64>) {
    let (a, pz, ap) = activity_with_prize(c, qty);
    let people: Vec<i64> = (0..n)
        .map(|i| person(c, &format!("E{i:03}"), &format!("人{i}")))
        .collect();
    activity::pool_add(c, WHO, a, Some(&people), 200).unwrap();
    activity::set_status(c, WHO, a, Action::Activate, 300).unwrap();
    (a, pz, ap, people)
}

fn req(a: i64, ap: i64, blanks: i64) -> OpenReq {
    OpenReq {
        activity_id: a,
        name: "幸运大转盘".into(),
        ap_ids: vec![ap],
        blank_count: blanks,
        allow_winners: false,
    }
}

#[test]
fn every_ticket_is_drawn_exactly_once_and_verifies() {
    let mut c = db();
    let (a, _, ap, people) = setup(&mut c, 3, 8);
    let g = open(&mut c, WHO, &req(a, ap, 4), 400).unwrap();
    assert_eq!(get(&c, g).unwrap().tickets_left, 7);
    assert!(get(&c, g).unwrap().seed_hex.is_none(), "进行中不公开种子");
    let mut won = 0;
    for p in &people[..7] {
        let t = turn(&mut c, WHO, g, *p, 500).unwrap();
        assert_eq!(t.prize_name.is_some(), t.claim_code.is_some());
        won += i64::from(t.ap_id.is_some());
    }
    assert_eq!(won, 3, "奖签恰好抽出 3 张");
    assert_eq!(
        turn(&mut c, WHO, g, people[7], 501).unwrap_err().code,
        ErrorCode::QuotaFull
    );
    assert!(check(&c, g).unwrap().ok);
    close(&mut c, WHO, g, 600).unwrap();
    let v = get(&c, g).unwrap();
    assert_eq!((v.status, v.tickets_left), (ROUND_FINISHED, 0));
    assert!(v.seed_hex.is_some());
    assert_eq!(audit_count(&c, "GAME_TURN"), 7);
}

#[test]
fn a_person_draws_only_once_and_ineligible_are_hidden() {
    let mut c = db();
    let (a, _, ap, people) = setup(&mut c, 1, 4);
    let g = open(&mut c, WHO, &req(a, ap, 3), 400).unwrap();
    assert_eq!(candidates(&c, g, "", 50).unwrap().len(), 4);
    turn(&mut c, WHO, g, people[0], 500).unwrap();
    assert_eq!(candidates(&c, g, "", 50).unwrap().len(), 3);
    assert_eq!(candidates(&c, g, "E002", 50).unwrap().len(), 1);
    assert_eq!(candidates(&c, g, "%", 50).unwrap().len(), 0);
    assert_eq!(
        turn(&mut c, WHO, g, people[0], 501).unwrap_err().code,
        ErrorCode::NoEligible
    );
}

#[test]
fn open_rejects_fixed_rules_used_prizes_and_bad_input() {
    let mut c = db();
    let (a, pz, ap, people) = setup(&mut c, 2, 4);
    assert!(open(&mut c, WHO, &req(a, ap, -1), 1).is_err());
    let mut none = req(a, ap, 0);
    none.ap_ids.clear();
    assert!(open(&mut c, WHO, &none, 1).is_err());
    crate::rule::set(
        &mut c,
        WHO,
        &crate::rule::SetReq {
            activity_id: Some(a),
            prize_id: pz,
            participant_ids: vec![people[0]],
            rule_type: RULE_FIXED,
            reason: "指定".into(),
        },
        3,
    )
    .unwrap();
    assert_eq!(
        open(&mut c, WHO, &req(a, ap, 0), 400).unwrap_err().code,
        ErrorCode::StateConflict
    );
}

#[test]
fn one_prize_belongs_to_one_round_or_game_until_voided() {
    let mut c = db();
    let (a, _, ap, people) = setup(&mut c, 2, 4);
    let g = open(&mut c, WHO, &req(a, ap, 0), 400).unwrap();
    let mk = round::UpsertReq {
        id: None,
        activity_id: a,
        ap_id: ap,
        name: "抽人".into(),
        repeat_policy: 1,
        batch_size: 1,
    };
    assert!(round::upsert(&mut c, WHO, &mk, 401).is_err());
    assert!(
        open(&mut c, WHO, &req(a, ap, 0), 402).is_err(),
        "同时只能一场"
    );
    // 容器轮次不接受抽人轮次的操作
    let rid = get(&c, g).unwrap().items[0].round_id;
    assert_eq!(
        round::draw(&mut c, WHO, rid, 403).unwrap_err().code,
        ErrorCode::IllegalTransition
    );
    assert!(round::void(&mut c, WHO, rid, "x", 403).is_err());
    turn(&mut c, WHO, g, people[0], 404).unwrap();
    assert!(void(&mut c, WHO, g, " ", 405).is_err());
    void(&mut c, WHO, g, "现场重来", 405).unwrap();
    let live: i64 = c
        .query_row(
            "SELECT COUNT(*) FROM win_record WHERE claim_status<>3",
            [],
            |x| x.get(0),
        )
        .unwrap();
    assert_eq!(live, 0);
    // 作废后奖项释放
    round::upsert(&mut c, WHO, &mk, 406).unwrap();
}

#[test]
fn tampering_is_detected() {
    let mut c = db();
    let (a, _, ap, people) = setup(&mut c, 2, 4);
    let g = open(&mut c, WHO, &req(a, ap, 2), 400).unwrap();
    turn(&mut c, WHO, g, people[0], 500).unwrap();
    c.execute("UPDATE prize_game SET blank_count=9", [])
        .unwrap();
    assert!(!check(&c, g).unwrap().ok);
    assert_eq!(
        turn(&mut c, WHO, g, people[1], 501).unwrap_err().code,
        ErrorCode::PoolMismatch
    );
    assert!(close(&mut c, WHO, g, 502).is_err());
}

#[test]
fn a_closed_game_prize_can_be_claimed() {
    let mut c = db();
    let (a, _, ap, people) = setup(&mut c, 1, 2);
    let g = open(&mut c, WHO, &req(a, ap, 0), 400).unwrap();
    let t = turn(&mut c, WHO, g, people[0], 500).unwrap();
    assert!(t.claim_code.is_some());
    close(&mut c, WHO, g, 600).unwrap();
    let st: i64 = c
        .query_row("SELECT status FROM draw_round", [], |x| x.get(0))
        .unwrap();
    assert_eq!(st, ROUND_FINISHED);
}

#[test]
fn the_screen_and_honor_roll_follow_the_game() {
    let mut c = db();
    let (a, _, ap, people) = setup(&mut c, 2, 4);
    let g = open(&mut c, WHO, &req(a, ap, 2), 400).unwrap();
    let s = round::display_state(&c, a).unwrap();
    let b = s.game.unwrap();
    assert!(s.round.is_none(), "容器轮次不当作抽人轮次展示");
    assert_eq!(
        b.segments.iter().map(|x| x.left).collect::<Vec<_>>(),
        vec![2, 2]
    );
    for p in &people {
        turn(&mut c, WHO, g, *p, 500).unwrap();
    }
    assert!(round::honor_roll(&c, a).unwrap().is_empty(), "未结束不上榜");
    close(&mut c, WHO, g, 600).unwrap();
    let roll = round::honor_roll(&c, a).unwrap();
    assert_eq!(roll[0].winners.len(), 2);
    assert!(roll[0].winners.iter().all(|w| w.staff_no.is_none()));
    let report =
        String::from_utf8(crate::report::fairness_report(&mut c, WHO, a, 700).unwrap()).unwrap();
    assert!(report.contains("抽奖品场次") && report.contains("空签×2"));
    let rid = get(&c, g).unwrap().items[0].round_id;
    assert!(round::verify(&mut c, WHO, rid, 800).unwrap().ok);
}
