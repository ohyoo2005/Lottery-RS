use super::*;
use crate::testutil::*;

fn preq(name: &str) -> PrizeReq {
    PrizeReq {
        id: None,
        name: name.into(),
        level: 1,
        remark: "".into(),
        is_enabled: true,
    }
}

#[test]
fn crud_and_filters() {
    let mut c = db();
    let a = upsert(&mut c, WHO, &preq("一等奖"), 1).unwrap();
    upsert(&mut c, WHO, &preq("参与奖"), 2).unwrap();
    let mut u = preq("特等奖");
    u.id = Some(a);
    u.is_enabled = false;
    upsert(&mut c, WHO, &u, 3).unwrap();
    assert_eq!(page(&c, None, None, PG).unwrap().total, 2);
    assert_eq!(
        page(&c, Some("特"), None, PG).unwrap().items[0].name,
        "特等奖"
    );
    assert_eq!(page(&c, None, Some(false), PG).unwrap().total, 1);
    assert!(upsert(&mut c, WHO, &preq(" "), 4).is_err());
    u.id = Some(999);
    assert_eq!(
        upsert(&mut c, WHO, &u, 4).unwrap_err().code,
        ErrorCode::NotFound
    );
}

#[test]
fn delete_blocked_when_bound_or_has_rules_otherwise_physical() {
    let mut c = db();
    let (_act, pz, _ap) = activity_with_prize(&mut c, 2);
    let e = delete(&mut c, WHO, pz, 5).unwrap_err();
    assert_eq!(e.code, ErrorCode::StateConflict);
    assert!(e.msg.contains("停用"));
    let free = upsert(&mut c, WHO, &preq("闲置奖"), 6).unwrap();
    delete(&mut c, WHO, free, 7).unwrap();
    assert_eq!(
        delete(&mut c, WHO, free, 8).unwrap_err().code,
        ErrorCode::NotFound
    );
    assert_eq!(audit_count(&c, "PRIZE_DELETE"), 1);
}

#[test]
fn bound_count_in_page() {
    let mut c = db();
    activity_with_prize(&mut c, 2);
    assert_eq!(
        page(&c, None, None, PG).unwrap().items[0].bound_activities,
        1
    );
}

#[test]
fn icon_roundtrip() {
    let mut c = db();
    let id = upsert(&mut c, WHO, &preq("一等奖"), 1).unwrap();
    assert!(icon_get(&c, id).unwrap().is_none());
    let png = {
        let mut v = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
        v.extend(b"xxIEND\xAEB`\x82");
        v
    };
    icon_set(&mut c, WHO, id, &png, 2).unwrap();
    assert_eq!(icon_get(&c, id).unwrap().unwrap().0, "image/png");
    assert_eq!(
        icon_set(&mut c, WHO, id, b"bad", 3).unwrap_err().code,
        ErrorCode::PhotoInvalid
    );
}
