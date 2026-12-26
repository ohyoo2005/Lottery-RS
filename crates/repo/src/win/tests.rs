use super::*;
use crate::activity;
use crate::round::{self, UpsertReq};
use crate::testutil::*;
use lottery_core::activity::Action;

/// 造已确认的一轮（qty 名额，抽 n 人）。返回 (activity, ap, round, win ids)。
fn finished(c: &mut Connection, qty: i64, n: i64) -> (i64, i64, i64, Vec<i64>) {
    let (a, _pz, ap) = activity_with_prize(c, qty);
    let ids: Vec<i64> = (0..12)
        .map(|i| person(c, &format!("E{i:02}"), &format!("人{i}")))
        .collect();
    activity::pool_add(c, WHO, a, Some(&ids), 1).unwrap();
    activity::set_status(c, WHO, a, Action::Activate, 2).unwrap();
    let r = round::upsert(
        c,
        WHO,
        &UpsertReq {
            id: None,
            activity_id: a,
            ap_id: ap,
            name: "一轮".into(),
            repeat_policy: 1,
            batch_size: n,
        },
        3,
    )
    .unwrap();
    round::freeze(c, WHO, r, 4).unwrap();
    round::start(c, WHO, r, 5).unwrap();
    round::draw(c, WHO, r, 6).unwrap();
    round::finish(c, WHO, r, 7).unwrap();
    round::confirm(c, WHO, r, 8).unwrap();
    let w = round::winners(c, r, false)
        .unwrap()
        .into_iter()
        .map(|x| x.id)
        .collect();
    (a, ap, r, w)
}

#[test]
fn claim_flow_and_double_claim_is_e4009() {
    let mut c = db();
    let (_, _, _, w) = finished(&mut c, 5, 3);
    let rep = claim(&mut c, WHO, &w[..2], "王会计", 100).unwrap();
    assert_eq!((rep.ok.len(), rep.failed.len()), (2, 0));
    let rep = claim(&mut c, WHO, &[w[0], w[2]], "", 101).unwrap();
    assert_eq!(rep.ok, vec![w[2]]);
    assert_eq!(rep.failed[0].code, "E4009");
    assert!(rep.failed[0].msg.contains("王会计"));
    let r = page(&c, &RecordFilter::default(), PG).unwrap();
    let got = r.items.iter().find(|x| x.id == w[2]).unwrap();
    assert_eq!(
        (
            got.claim_status,
            got.claim_operator.as_deref(),
            got.claimed_at
        ),
        (1, Some("admin"), Some(101))
    );
    assert_eq!(audit_count(&c, "WIN_CLAIM"), 2);
}

#[test]
fn claim_requires_confirmed_round() {
    let mut c = db();
    let (a, _pz, ap) = activity_with_prize(&mut c, 3);
    let ids: Vec<i64> = (0..5)
        .map(|i| person(&mut c, &format!("E{i}"), "人"))
        .collect();
    activity::pool_add(&mut c, WHO, a, Some(&ids), 1).unwrap();
    activity::set_status(&mut c, WHO, a, Action::Activate, 2).unwrap();
    let r = round::upsert(
        &mut c,
        WHO,
        &UpsertReq {
            id: None,
            activity_id: a,
            ap_id: ap,
            name: "x".into(),
            repeat_policy: 1,
            batch_size: 2,
        },
        3,
    )
    .unwrap();
    round::freeze(&mut c, WHO, r, 4).unwrap();
    round::start(&mut c, WHO, r, 5).unwrap();
    round::draw(&mut c, WHO, r, 6).unwrap();
    let w = round::winners(&c, r, false).unwrap();
    let rep = claim(&mut c, WHO, &[w[0].id], "", 7).unwrap();
    assert_eq!(rep.failed[0].code, "E4004");
    assert_eq!(
        forfeit(&mut c, WHO, w[0].id, "x", 8).unwrap_err().code,
        ErrorCode::IllegalTransition
    );
}

#[test]
fn claim_validates_input() {
    let mut c = db();
    assert_eq!(
        claim(&mut c, WHO, &[], "", 1).unwrap_err().code,
        ErrorCode::InvalidParam
    );
    let rep = claim(&mut c, WHO, &[999], "", 1).unwrap();
    assert_eq!(rep.failed[0].code, "E1004");
}

#[test]
fn forfeit_then_redraw_takes_over_the_slot() {
    let mut c = db();
    let (a, ap, r, w) = finished(&mut c, 3, 3);
    // 名额已满，补抽前必须有弃奖
    assert_eq!(
        round::redraw(&mut c, WHO, r, "x", 1, 10).unwrap_err().code,
        ErrorCode::QuotaFull
    );
    assert_eq!(
        forfeit(&mut c, WHO, w[0], "  ", 11).unwrap_err().code,
        ErrorCode::InvalidParam
    );
    forfeit(&mut c, WHO, w[0], "本人放弃", 11).unwrap();
    assert_eq!(
        forfeit(&mut c, WHO, w[0], "again", 12).unwrap_err().code,
        ErrorCode::IllegalTransition
    );
    let n = round::redraw(&mut c, WHO, r, "弃奖补抽", 5, 13).unwrap();
    assert_eq!(round::get(&c, n).unwrap().batch_size, 1);
    round::freeze(&mut c, WHO, n, 14).unwrap();
    round::start(&mut c, WHO, n, 15).unwrap();
    let out = round::draw(&mut c, WHO, n, 16).unwrap();
    assert_eq!(out.winners.len(), 1);
    assert!(out.quota_full);
    // 弃奖者不会再中（活动内唯一）
    let forfeited = page(
        &c,
        &RecordFilter {
            claim_status: Some(2),
            ..Default::default()
        },
        PG,
    )
    .unwrap()
    .items[0]
        .staff_no
        .clone();
    assert_ne!(out.winners[0].staff_no, forfeited);
    // 再抽 → 名额满
    assert_eq!(
        round::draw(&mut c, WHO, n, 17).unwrap_err().code,
        ErrorCode::QuotaFull
    );
    let s = stats(&c, Some(a)).unwrap();
    assert_eq!((s.total, s.forfeited, s.pending), (4, 1, 3));
    let _ = ap;
}

#[test]
fn void_releases_quota_and_allows_claimed() {
    let mut c = db();
    let (a, _, r, w) = finished(&mut c, 3, 3);
    claim(&mut c, WHO, &[w[0]], "", 20).unwrap();
    void(&mut c, WHO, w[0], "核错人", 21).unwrap(); // 已核销也可作废
    assert_eq!(
        void(&mut c, WHO, w[0], "again", 22).unwrap_err().code,
        ErrorCode::IllegalTransition
    );
    assert_eq!(
        void(&mut c, WHO, w[1], "", 22).unwrap_err().code,
        ErrorCode::InvalidParam
    );
    assert_eq!(round::get(&c, r).unwrap().remaining_qty, 1);
    let s = stats(&c, Some(a)).unwrap();
    assert_eq!((s.voided, s.claimed, s.total), (1, 0, 3));
    assert_eq!(
        claim(&mut c, WHO, &[w[0]], "", 23).unwrap().failed[0].code,
        "E4004"
    );
}

#[test]
fn search_exact_and_fuzzy() {
    let mut c = db();
    let (_, _, _, w) = finished(&mut c, 3, 2);
    let rec = page(&c, &RecordFilter::default(), PG).unwrap().items;
    let code = rec
        .iter()
        .find(|x| x.id == w[0])
        .unwrap()
        .claim_code
        .clone();
    // 精确：忽略大小写与空白
    let r = search(&c, &format!(" {} ", code.to_lowercase()), true, None).unwrap();
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].id, w[0]);
    assert!(search(&c, &code[..4], true, None).unwrap().is_empty());
    assert!(!search(&c, &code[..4], false, None).unwrap().is_empty());
    assert!(search(&c, "  ", false, None).unwrap().is_empty());
    // % 不作通配
    assert!(search(&c, "%", false, None).unwrap().is_empty());
}

#[test]
fn page_filters_and_stats_rate() {
    let mut c = db();
    let (a, _, _, w) = finished(&mut c, 4, 4);
    claim(&mut c, WHO, &w[..2], "", 30).unwrap();
    let r = page(
        &c,
        &RecordFilter {
            activity_id: Some(a),
            claim_status: Some(1),
            ..Default::default()
        },
        PG,
    )
    .unwrap();
    assert_eq!(r.total, 2);
    let s = stats(&c, None).unwrap();
    assert_eq!((s.total, s.claimed, s.pending), (4, 2, 2));
    assert!((s.claim_rate - 0.5).abs() < 1e-9);
    assert_eq!(stats(&c, Some(999)).unwrap().claim_rate, 0.0);
}

#[test]
fn ledger_export_has_rows_and_no_phone() {
    let mut c = db();
    let (a, _, _, w) = finished(&mut c, 4, 4);
    claim(&mut c, WHO, &w[..1], "张三", 30).unwrap();
    forfeit(&mut c, WHO, w[1], "放弃", 31).unwrap();
    let all = export_ledger(&mut c, WHO, a, false, 40).unwrap();
    let un = export_ledger(&mut c, WHO, a, true, 41).unwrap();
    assert!(all.starts_with(b"PK") && un.starts_with(b"PK"));
    let count = |bytes: &[u8]| -> usize {
        use calamine::{Reader, Xlsx};
        let mut wb: Xlsx<_> =
            calamine::open_workbook_from_rs(std::io::Cursor::new(bytes.to_vec())).unwrap();
        wb.worksheet_range_at(0).unwrap().unwrap().rows().count() - 1
    };
    assert_eq!(count(&all), 4);
    assert_eq!(count(&un), 3); // 待领取 2 + 已弃奖 1
    assert_eq!(audit_count(&c, "RECORD_EXPORT"), 2);
    // 台账会打印、传阅：不带内定标记（披露以公平性报告为准）
    let head: Vec<String> = {
        use calamine::{Reader, Xlsx};
        let mut wb: Xlsx<_> = calamine::open_workbook_from_rs(std::io::Cursor::new(all)).unwrap();
        let range = wb.worksheet_range_at(0).unwrap().unwrap();
        range
            .rows()
            .next()
            .unwrap()
            .iter()
            .map(|v| v.to_string())
            .collect()
    };
    assert!(!head.iter().any(|h| h.contains("内定")), "{head:?}");
}
