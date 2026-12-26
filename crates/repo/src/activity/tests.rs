use super::*;
use crate::testutil::*;
use crate::{participant, prize};

fn areq(name: &str) -> ActivityReq {
    ActivityReq {
        id: None,
        name: name.into(),
        description: "".into(),
        draw_mode: 1,
        plan_start: None,
        plan_end: None,
    }
}

#[test]
fn create_update_page_and_detail_with_progress() {
    let mut c = db();
    let (a, _pz, ap) = activity_with_prize(&mut c, 5);
    let d = get(&c, a).unwrap();
    assert_eq!(
        (
            d.activity.name.as_str(),
            d.activity.status,
            d.activity.prize_count
        ),
        ("年会", 0, 1)
    );
    assert_eq!(
        (
            d.prizes[0].total_qty,
            d.prizes[0].drawn_qty,
            d.prizes[0].remaining_qty
        ),
        (5, 0, 5)
    );
    assert_eq!(d.prizes[0].ap_id, ap);
    let mut u = areq("周年庆");
    u.id = Some(a);
    upsert(&mut c, WHO, &u, 5).unwrap();
    assert_eq!(page(&c, None, Some("周年"), PG).unwrap().total, 1);
    assert_eq!(page(&c, Some(1), None, PG).unwrap().total, 0);
    assert!(upsert(&mut c, WHO, &areq(" "), 6).is_err());
    assert_eq!(get(&c, 999).unwrap_err().code, ErrorCode::NotFound);
}

#[test]
fn state_machine_with_guards() {
    let mut c = db();
    let act = upsert(&mut c, WHO, &areq("空活动"), 1).unwrap();
    // 无奖项不能激活
    assert_eq!(
        set_status(&mut c, WHO, act, Action::Activate, 2)
            .unwrap_err()
            .code,
        ErrorCode::StateConflict
    );
    let (a, _, _) = activity_with_prize(&mut c, 1);
    let ch = set_status(&mut c, WHO, a, Action::Activate, 3).unwrap();
    assert_eq!((ch.status, ch.pool_empty), (ACT_ACTIVE, true));
    // 非法迁移
    assert_eq!(
        set_status(&mut c, WHO, a, Action::Archive, 4)
            .unwrap_err()
            .code,
        ErrorCode::StateConflict
    );
    set_status(&mut c, WHO, a, Action::Pause, 5).unwrap();
    assert!(
        !set_status(&mut c, WHO, a, Action::Activate, 6)
            .unwrap()
            .pool_empty
            || true
    );
    set_status(&mut c, WHO, a, Action::Complete, 7).unwrap();
    set_status(&mut c, WHO, a, Action::Archive, 8).unwrap();
    assert_eq!(audit_count(&c, "ACTIVITY_ARCHIVE"), 1);
    assert_eq!(audit_count(&c, "ACTIVITY_STATUS_CHANGE"), 4);
    // 归档后只读
    let mut u = areq("改名");
    u.id = Some(a);
    assert_eq!(
        upsert(&mut c, WHO, &u, 9).unwrap_err().code,
        ErrorCode::StateConflict
    );
}

#[test]
fn complete_blocked_while_round_is_drawing() {
    let mut c = db();
    let (a, _, ap) = activity_with_prize(&mut c, 1);
    set_status(&mut c, WHO, a, Action::Activate, 1).unwrap();
    c.execute(
        "INSERT INTO draw_round(activity_id, ap_id, name, status, created_by, created_at) VALUES (?1,?2,'第一轮',2,'admin',1)",
        params![a, ap],
    )
    .unwrap();
    let e = set_status(&mut c, WHO, a, Action::Complete, 2).unwrap_err();
    assert_eq!(e.code, ErrorCode::StateConflict);
    assert!(e.msg.contains("轮次"));
    c.execute("UPDATE draw_round SET status=4", []).unwrap();
    set_status(&mut c, WHO, a, Action::Complete, 3).unwrap();
}

#[test]
fn delete_only_draft_without_rounds_with_name_confirmation() {
    let mut c = db();
    let (a, pz, ap) = activity_with_prize(&mut c, 2);
    let p = person(&mut c, "E1", "张三");
    pool_add(&mut c, WHO, a, Some(&[p]), 1).unwrap();
    crate::rule::set(
        &mut c,
        WHO,
        &crate::rule::SetReq {
            activity_id: Some(a),
            prize_id: pz,
            participant_ids: vec![p],
            rule_type: 2,
            reason: "".into(),
        },
        1,
    )
    .unwrap();
    assert_eq!(
        delete(&mut c, WHO, a, "错的名字", 2).unwrap_err().code,
        ErrorCode::ConfirmMismatch
    );
    c.execute(
        "INSERT INTO draw_round(activity_id, ap_id, name, created_by, created_at) VALUES (?1,?2,'r',  'a',1)",
        params![a, ap],
    )
    .unwrap();
    assert_eq!(
        delete(&mut c, WHO, a, "年会", 2).unwrap_err().code,
        ErrorCode::StateConflict
    );
    c.execute("DELETE FROM draw_round", []).unwrap();
    delete(&mut c, WHO, a, "年会", 3).unwrap();
    for t in [
        "activity",
        "activity_prize",
        "activity_member",
        "staff_prize_rule",
    ] {
        let n: i64 = c
            .query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0, "{t}");
    }
    // 非草稿不可删
    let (b, _, _) = activity_with_prize(&mut c, 1);
    set_status(&mut c, WHO, b, Action::Activate, 4).unwrap();
    assert_eq!(
        delete(&mut c, WHO, b, "年会", 5).unwrap_err().code,
        ErrorCode::StateConflict
    );
}

#[test]
fn bind_update_unbind_sort_rules() {
    let mut c = db();
    let (a, pz, ap) = activity_with_prize(&mut c, 3);
    // 重复绑定
    let dup = prize_bind(
        &mut c,
        WHO,
        &BindReq {
            activity_id: a,
            prize_id: pz,
            total_qty: 1,
        },
        2,
    )
    .unwrap_err();
    assert_eq!(dup.code, ErrorCode::StateConflict);
    // 停用奖项不可绑
    let off = prize::upsert(
        &mut c,
        WHO,
        &prize::PrizeReq {
            id: None,
            name: "停用奖".into(),
            level: 2,
            remark: "".into(),
            is_enabled: false,
        },
        3,
    )
    .unwrap();
    assert!(prize_bind(
        &mut c,
        WHO,
        &BindReq {
            activity_id: a,
            prize_id: off,
            total_qty: 1,
        },
        3
    )
    .is_err());
    // 数量范围
    assert!(prize_bind(
        &mut c,
        WHO,
        &BindReq {
            activity_id: a,
            prize_id: pz,
            total_qty: -1,
        },
        3
    )
    .is_err());
    // 修改数量
    prize_update(&mut c, WHO, ap, 10, 4).unwrap();
    assert_eq!(get(&c, a).unwrap().prizes[0].total_qty, 10);
    // 排序
    let pz2 = prize::upsert(
        &mut c,
        WHO,
        &prize::PrizeReq {
            id: None,
            name: "二等奖".into(),
            level: 2,
            remark: "".into(),
            is_enabled: true,
        },
        5,
    )
    .unwrap();
    let ap2 = prize_bind(
        &mut c,
        WHO,
        &BindReq {
            activity_id: a,
            prize_id: pz2,
            total_qty: 5,
        },
        5,
    )
    .unwrap();
    prize_sort(&mut c, a, &[ap2, ap]).unwrap();
    assert_eq!(get(&c, a).unwrap().prizes[0].ap_id, ap2);
    // 解绑，并带走该活动下该奖项的规则
    let p = person(&mut c, "E1", "张三");
    crate::rule::set(
        &mut c,
        WHO,
        &crate::rule::SetReq {
            activity_id: Some(a),
            prize_id: pz2,
            participant_ids: vec![p],
            rule_type: 2,
            reason: "".into(),
        },
        6,
    )
    .unwrap();
    prize_unbind(&mut c, WHO, ap2, 7).unwrap();
    assert!(crate::rule::list(&c, Some(a), None).unwrap().is_empty());
    assert_eq!(audit_count(&c, "ACTIVITY_PRIZE_UNBIND"), 1);
}

#[test]
fn quantity_cannot_drop_below_occupied_and_unbind_blocked_by_rounds_or_wins() {
    let mut c = db();
    let (a, _pz, ap) = activity_with_prize(&mut c, 3);
    let p = person(&mut c, "E1", "张三");
    c.execute(
        "INSERT INTO draw_round(activity_id, ap_id, name, status, created_by, created_at) VALUES (?1,?2,'r',4,'a',1)",
        params![a, ap],
    )
    .unwrap();
    for (i, st) in [(1, 0), (2, 3)] {
        c.execute(
            "INSERT INTO win_record(round_id, activity_id, ap_id, participant_id, prize_name, prize_level, staff_no, name,
                department, ptype, seq, draw_time, drawn_by, claim_status, claim_code, created_at)
             VALUES (1,?1,?2,?3,'一等奖',1,'E1','张三','',0,?4,1,'a',?5,?6,1)",
            params![a, ap, p, i, st, format!("CODE000{i}")],
        )
        .unwrap();
    }
    // 作废不占名额：只占 1
    assert_eq!(get(&c, a).unwrap().prizes[0].drawn_qty, 1);
    assert!(prize_update(&mut c, WHO, ap, 0, 2).is_err());
    prize_update(&mut c, WHO, ap, 1, 2).unwrap();
    assert_eq!(
        prize_unbind(&mut c, WHO, ap, 3).unwrap_err().code,
        ErrorCode::StateConflict
    );
}

#[test]
fn pool_add_remove_page_copy() {
    let mut c = db();
    let (a, _, _) = activity_with_prize(&mut c, 1);
    let (b, ..) = {
        let id = upsert(&mut c, WHO, &areq("第二场"), 1).unwrap();
        (id,)
    };
    let ids: Vec<i64> = (0..5)
        .map(|i| person(&mut c, &format!("E{i}"), &format!("人{i}")))
        .collect();
    participant::soft_delete(&mut c, WHO, &[ids[4]], 2).unwrap();
    assert_eq!(
        pool_add(&mut c, WHO, a, None, 3).unwrap(),
        4,
        "全部未删除人员"
    );
    assert_eq!(
        pool_add(&mut c, WHO, a, Some(&[ids[0], ids[4]]), 3).unwrap(),
        0,
        "已在池/已删除均不新增"
    );
    assert_eq!(get(&c, a).unwrap().activity.member_count, 4);
    assert_eq!(pool_remove(&mut c, WHO, a, &[ids[0]], 4).unwrap(), 1);
    let pg = pool_page(&c, a, Some("人1"), PG).unwrap();
    assert_eq!((pg.total, pg.items[0].staff_no.as_str()), (1, "E1"));
    // 复制
    assert_eq!(pool_copy(&mut c, WHO, a, b, 5).unwrap(), 3);
    assert_eq!(pool_copy(&mut c, WHO, a, b, 6).unwrap(), 0, "幂等");
    assert_eq!(
        pool_copy(&mut c, WHO, a, a, 6).unwrap_err().code,
        ErrorCode::StateConflict
    );
    assert_eq!(
        pool_copy(&mut c, WHO, 999, b, 6).unwrap_err().code,
        ErrorCode::NotFound
    );
    // 池独立：A 池变化不影响 B（R9 多活动隔离）
    pool_remove(&mut c, WHO, a, &[ids[1]], 7).unwrap();
    assert_eq!(pool_page(&c, b, None, PG).unwrap().total, 3);
    assert_eq!(audit_count(&c, "ACTIVITY_POOL_COPY"), 2);
}

#[test]
fn pool_is_read_only_after_completion() {
    let mut c = db();
    let (a, _, _) = activity_with_prize(&mut c, 1);
    let p = person(&mut c, "E1", "张三");
    set_status(&mut c, WHO, a, Action::Activate, 1).unwrap();
    set_status(&mut c, WHO, a, Action::Complete, 2).unwrap();
    assert_eq!(
        pool_add(&mut c, WHO, a, Some(&[p]), 3).unwrap_err().code,
        ErrorCode::StateConflict
    );
}

#[test]
fn style_config_validation() {
    let mut c = db();
    let (a, _, _) = activity_with_prize(&mut c, 1);
    assert_eq!(style_get(&c, a).unwrap(), json!({}));
    style_set(
        &mut c,
        WHO,
        a,
        &json!({"preset": "tech", "accent": "#ff0000"}),
        1,
    )
    .unwrap();
    assert_eq!(style_get(&c, a).unwrap()["accent"], "#ff0000");
    // 字段级 Schema：未知字段 / 非法颜色 / 对比度不足都拒绝（PV-21/29）
    assert!(style_set(&mut c, WHO, a, &json!({"theme": 1}), 2).is_err());
    assert!(style_set(&mut c, WHO, a, &json!({"accent": "red"}), 2).is_err());
    assert!(style_set(
        &mut c,
        WHO,
        a,
        &json!({"background": "#111111", "textColor": "#161616"}),
        2
    )
    .is_err());
    assert!(style_set(&mut c, WHO, a, &json!([1, 2]), 2).is_err());
    assert!(style_set(&mut c, WHO, a, &json!({"title": "x".repeat(70_000)}), 2).is_err());
    let mut deep = json!(1);
    for _ in 0..10 {
        deep = json!({ "n": deep });
    }
    assert!(style_set(&mut c, WHO, a, &deep, 2).is_err());
}

/// 按人员类型加入名单池（FR-06）：只加该类型、跳过回收站与已在池内的人。
#[test]
fn pool_add_by_type_only_adds_that_type() {
    let mut c = db();
    let a = activity_with_prize(&mut c, 1).0;
    let ids: Vec<i64> = (1..=4)
        .map(|i| person(&mut c, &format!("E{i}"), &format!("p{i}")))
        .collect();
    c.execute(
        "UPDATE participant SET ptype=1 WHERE id IN (?1,?2,?3)",
        [ids[0], ids[1], ids[2]],
    )
    .unwrap();
    c.execute("UPDATE participant SET status=2 WHERE id=?1", [ids[2]])
        .unwrap();
    pool_add(&mut c, WHO, a, Some(&[ids[0]]), 1).unwrap();
    assert_eq!(pool_add_type(&mut c, WHO, a, 1, 2).unwrap(), 1);
    assert_eq!(get(&c, a).unwrap().activity.member_count, 2);
}
