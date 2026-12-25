use super::*;
use crate::activity::set_status;
use crate::testutil::*;
use lottery_core::activity::Action;

fn setreq(act: Option<i64>, pz: i64, ids: Vec<i64>, t: i64, reason: &str) -> SetReq {
    SetReq {
        activity_id: act,
        prize_id: pz,
        participant_ids: ids,
        rule_type: t,
        reason: reason.into(),
    }
}

#[test]
fn fixed_requires_reason_and_activity_and_is_audited_with_reason() {
    let mut c = db();
    let (a, pz, _) = activity_with_prize(&mut c, 2);
    let p = person(&mut c, "E1", "张三");
    crate::activity::pool_add(&mut c, WHO, a, None, 1).unwrap();
    assert_eq!(
        set(&mut c, WHO, &setreq(Some(a), pz, vec![p], 1, "  "), 1)
            .unwrap_err()
            .code,
        ErrorCode::InvalidParam
    );
    assert_eq!(
        set(&mut c, WHO, &setreq(None, pz, vec![p], 1, "理由"), 1)
            .unwrap_err()
            .code,
        ErrorCode::InvalidParam
    );
    let ids = set(
        &mut c,
        WHO,
        &setreq(Some(a), pz, vec![p], 1, "年度贡献奖"),
        2,
    )
    .unwrap();
    assert_eq!(ids.len(), 1);
    let detail: String = c
        .query_row(
            "SELECT detail FROM audit_log WHERE action='STRATEGY_FIXED_SET'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(detail.contains("年度贡献奖") && detail.contains("E1"));
    // 失败的调用不留审计
    assert_eq!(audit_count(&c, "STRATEGY_FIXED_SET"), 1);
}

#[test]
fn fixed_count_cannot_exceed_quota_and_banned_people_cannot_be_fixed() {
    let mut c = db();
    let (a, pz, _) = activity_with_prize(&mut c, 1);
    let (p1, p2) = (person(&mut c, "E1", "甲"), person(&mut c, "E2", "乙"));
    crate::activity::pool_add(&mut c, WHO, a, None, 1).unwrap();
    set(&mut c, WHO, &setreq(Some(a), pz, vec![p1], 1, "r"), 1).unwrap();
    let e = set(&mut c, WHO, &setreq(Some(a), pz, vec![p2], 1, "r"), 2).unwrap_err();
    assert_eq!(e.code, ErrorCode::StateConflict);
    assert!(e.msg.contains("名额"));
    // 失败整体回滚：乙没有被写入
    assert_eq!(list(&c, Some(a), Some(1)).unwrap().len(), 1);
    c.execute("UPDATE participant SET status=1 WHERE id=?1", [p2])
        .unwrap();
    let (a2, pz2, _) = (a, pz, 0);
    c.execute("UPDATE activity_prize SET total_qty=5", [])
        .unwrap();
    assert!(
        set(&mut c, WHO, &setreq(Some(a2), pz2, vec![p2], 1, "r"), 3)
            .unwrap_err()
            .msg
            .contains("禁抽")
    );
}

#[test]
fn fixed_and_ban_are_mutually_exclusive_and_idempotent() {
    let mut c = db();
    let (a, pz, _) = activity_with_prize(&mut c, 3);
    let p = person(&mut c, "E1", "张三");
    let r1 = set(&mut c, WHO, &setreq(Some(a), pz, vec![p], 2, ""), 1).unwrap();
    let r2 = set(&mut c, WHO, &setreq(Some(a), pz, vec![p], 2, "补充理由"), 2).unwrap();
    assert_eq!(r1, r2, "同规则不重复");
    assert_eq!(list(&c, Some(a), None).unwrap()[0].reason, "补充理由");
    assert_eq!(
        set(&mut c, WHO, &setreq(Some(a), pz, vec![p], 1, "x"), 3)
            .unwrap_err()
            .code,
        ErrorCode::StateConflict
    );
}

#[test]
fn global_ban_rule_and_listing_scope() {
    let mut c = db();
    let (a, pz, _) = activity_with_prize(&mut c, 3);
    let p = person(&mut c, "E1", "张三");
    set(&mut c, WHO, &setreq(None, pz, vec![p], 2, "外部嘉宾"), 1).unwrap();
    set(&mut c, WHO, &setreq(None, pz, vec![p], 2, "外部嘉宾"), 2).unwrap();
    assert_eq!(
        list(&c, None, None).unwrap().len(),
        1,
        "全局规则 NULL 也不会重复"
    );
    assert_eq!(
        list(&c, Some(a), None).unwrap().len(),
        1,
        "活动视图包含全局规则"
    );
    assert_eq!(list(&c, Some(a), Some(1)).unwrap().len(), 0);
}

#[test]
fn prize_must_be_bound_participant_must_be_live_activity_must_be_editable() {
    let mut c = db();
    let (a, pz, _) = activity_with_prize(&mut c, 2);
    let other = crate::prize::upsert(
        &mut c,
        WHO,
        &crate::prize::PrizeReq {
            id: None,
            name: "未绑定".into(),
            level: 3,
            remark: "".into(),
            is_enabled: true,
        },
        1,
    )
    .unwrap();
    let p = person(&mut c, "E1", "张三");
    assert!(set(&mut c, WHO, &setreq(Some(a), other, vec![p], 2, ""), 2)
        .unwrap_err()
        .msg
        .contains("绑定"));
    assert_eq!(
        set(&mut c, WHO, &setreq(Some(a), pz, vec![999], 2, ""), 2)
            .unwrap_err()
            .code,
        ErrorCode::NotFound
    );
    assert_eq!(
        set(&mut c, WHO, &setreq(Some(a), pz, vec![], 2, ""), 2)
            .unwrap_err()
            .code,
        ErrorCode::InvalidParam
    );
    crate::participant::soft_delete(&mut c, WHO, &[p], 3).unwrap();
    assert!(set(&mut c, WHO, &setreq(Some(a), pz, vec![p], 2, ""), 3)
        .unwrap_err()
        .msg
        .contains("回收站"));
    crate::participant::restore(&mut c, WHO, &[p], 4).unwrap();
    set_status(&mut c, WHO, a, Action::Activate, 5).unwrap();
    set_status(&mut c, WHO, a, Action::Complete, 6).unwrap();
    assert_eq!(
        set(&mut c, WHO, &setreq(Some(a), pz, vec![p], 2, ""), 7)
            .unwrap_err()
            .code,
        ErrorCode::StateConflict
    );
}

#[test]
fn remove_checks_type_and_requires_reason_for_fixed_and_audits() {
    let mut c = db();
    let (a, pz, _) = activity_with_prize(&mut c, 2);
    let p = person(&mut c, "E1", "张三");
    crate::activity::pool_add(&mut c, WHO, a, None, 1).unwrap();
    let fixed = set(&mut c, WHO, &setreq(Some(a), pz, vec![p], 1, "r"), 1).unwrap();
    assert_eq!(
        remove(&mut c, WHO, 2, &fixed, "", 2).unwrap_err().code,
        ErrorCode::StateConflict,
        "类型不符"
    );
    assert_eq!(
        remove(&mut c, WHO, 1, &fixed, " ", 2).unwrap_err().code,
        ErrorCode::InvalidParam
    );
    assert_eq!(remove(&mut c, WHO, 1, &fixed, "名单有误", 3).unwrap(), 1);
    assert_eq!(
        audit_count(&c, "STRATEGY_FIXED_SET"),
        2,
        "设置与移除都留痕，审计无法清除"
    );
    assert_eq!(
        remove(&mut c, WHO, 1, &fixed, "x", 4).unwrap_err().code,
        ErrorCode::NotFound
    );
    assert!(crate::audit::verify_all(&c).unwrap().ok());
}
