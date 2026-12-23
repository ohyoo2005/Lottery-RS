//! 业务全链路闭环测试：从建活动到归档清除，验证每一环衔接、审计链与复算（含 PV-48 哈希化快照）。

use crate::testutil::*;
use crate::{activity, audit, pii, round, win};
use lottery_core::activity::Action;

#[test]
fn full_lifecycle_closes_the_loop_and_verify_survives_anonymization() {
    let mut c = db();
    // 1 建活动 + 奖项(3 名额) + 名单池 12 人 → 激活
    let (a, _pz, ap) = activity_with_prize(&mut c, 3);
    let people: Vec<i64> = (0..12)
        .map(|i| person(&mut c, &format!("XQ{i:03}"), &format!("人{i}")))
        .collect();
    activity::pool_add(&mut c, WHO, a, Some(&people), 200).unwrap();
    activity::set_status(&mut c, WHO, a, Action::Activate, 300).unwrap();

    // 2 第一轮抽 2 个：冻结 → 开始 → 抽取 → 结束 → 确认
    let r1 = round::upsert(
        &mut c,
        WHO,
        &round::UpsertReq {
            id: None,
            activity_id: a,
            ap_id: ap,
            name: "第一轮".into(),
            repeat_policy: 2,
            batch_size: 2,
        },
        400,
    )
    .unwrap();
    round::freeze(&mut c, WHO, r1, 500).unwrap();
    round::start(&mut c, WHO, r1, 501).unwrap();
    let out = round::draw(&mut c, WHO, r1, 502).unwrap();
    assert_eq!(out.winners.len(), 2);
    round::finish(&mut c, WHO, r1, 503).unwrap();
    round::confirm(&mut c, WHO, r1, 504).unwrap();

    // 3 领取一人、弃奖一人
    let w = round::winners(&c, r1, false).unwrap();
    let rep = win::claim(&mut c, WHO, &[w[0].id], "前台", 600).unwrap();
    assert_eq!(rep.ok.len(), 1);
    win::forfeit(&mut c, WHO, w[1].id, "本人放弃", 601).unwrap();

    // 4 补抽：弃奖名额由补抽轮接管，抽满后名额归零
    let r2 = round::redraw(&mut c, WHO, r1, "弃奖补抽", 1, 700).unwrap();
    round::freeze(&mut c, WHO, r2, 701).unwrap();
    round::start(&mut c, WHO, r2, 702).unwrap();
    round::draw(&mut c, WHO, r2, 703).unwrap();
    round::finish(&mut c, WHO, r2, 704).unwrap();
    round::confirm(&mut c, WHO, r2, 705).unwrap();

    // 5 两轮均可复算
    for r in [r1, r2] {
        let v = round::verify(&mut c, WHO, r, 800).unwrap();
        assert!(v.ok, "轮次 {r} 复算应通过");
        assert!(v.revealed);
    }

    // 6 完成 → 归档 → 保留期清除（days=0）
    activity::set_status(&mut c, WHO, a, Action::Complete, 900).unwrap();
    activity::set_status(&mut c, WHO, a, Action::Archive, 901).unwrap();
    let n = pii::retention_purge(&mut c, WHO, a, 0, 1_000).unwrap();
    assert!(n >= 12, "名单池成员应全部匿名化，实际 {n}");

    // 7 PV-48：匿名化后复算仍通过（快照只存 id|weight 哈希，姓名/工号不入哈希）
    for r in [r1, r2] {
        let v = round::verify(&mut c, WHO, r, 1_100).unwrap();
        assert!(v.ok, "匿名化后轮次 {r} 复算应仍通过");
        assert!(v.member_hash_ok);
    }

    // 8 审计链完整，且不含任何姓名/工号明文
    assert!(audit::verify_all(&c).unwrap().ok());
    let leaked: i64 = c
        .query_row(
            "SELECT COUNT(*) FROM audit_log WHERE (detail LIKE '%XQ0%' OR detail LIKE '%人0%')",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(leaked, 0, "审计明细不应包含姓名/工号");
}

/// §19.6 性能预算：1 万人池、单批 100 人，抽奖命令 P95 ≤ 1s（含事务）。
#[test]
#[ignore = "性能预算，仅 release 下运行"]
fn draw_batch_of_100_from_10k_pool_within_budget() {
    let mut c = db();
    let (a, _pz, ap) = activity_with_prize(&mut c, 2_000);
    let people: Vec<i64> = (0..10_000)
        .map(|i| person(&mut c, &format!("P{i:05}"), "人"))
        .collect();
    activity::pool_add(&mut c, WHO, a, Some(&people), 200).unwrap();
    activity::set_status(&mut c, WHO, a, Action::Activate, 300).unwrap();
    let r = round::upsert(
        &mut c,
        WHO,
        &round::UpsertReq {
            id: None,
            activity_id: a,
            ap_id: ap,
            name: "大批量".into(),
            repeat_policy: 1,
            batch_size: 100,
        },
        400,
    )
    .unwrap();
    round::freeze(&mut c, WHO, r, 500).unwrap();
    round::start(&mut c, WHO, r, 501).unwrap();
    let mut ms: Vec<u128> = (0..20)
        .map(|i| {
            let t = std::time::Instant::now();
            round::draw(&mut c, WHO, r, 600 + i).unwrap();
            t.elapsed().as_millis()
        })
        .collect();
    ms.sort_unstable();
    println!("draw latency ms: {ms:?}");
    assert!(ms[18] <= 1_000, "P95={}ms", ms[18]);
}
