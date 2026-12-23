use super::*;
use crate::activity;
use crate::testutil::*;

fn ids(c: &mut Connection) -> (i64, Vec<i64>) {
    let (a, _pz, _ap) = activity_with_prize(c, 3);
    let v: Vec<i64> = (0..3)
        .map(|i| person(c, &format!("P{i}"), &format!("姓名{i}")))
        .collect();
    activity::pool_add(c, WHO, a, Some(&v), 1).unwrap();
    (a, v)
}

#[test]
fn privacy_accept_is_idempotent_and_audited() {
    let mut c = db();
    assert_eq!(privacy_status(&c).unwrap(), None);
    assert_eq!(privacy_accept(&mut c, WHO, 10).unwrap(), 10);
    assert_eq!(privacy_accept(&mut c, WHO, 99).unwrap(), 10);
    let n: i64 = c
        .query_row(
            "SELECT COUNT(*) FROM audit_log WHERE action='PRIVACY_ACCEPT'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(n, 1);
}

#[test]
fn anonymize_clears_pii_but_keeps_rows_and_bans() {
    let mut c = db();
    let (_, v) = ids(&mut c);
    assert_eq!(anonymize(&mut c, WHO, &v[..2], 5).unwrap(), 2);
    // 重复执行不再计数
    assert_eq!(anonymize(&mut c, WHO, &v[..2], 6).unwrap(), 0);
    let (name, staff, status, phone): (String, String, i64, Option<Vec<u8>>) = c
        .query_row(
            "SELECT name, staff_no, status, phone_enc FROM participant WHERE id=?1",
            [v[0]],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .unwrap();
    assert!(name.starts_with("已匿名") && staff.starts_with("ANON-") && status == 1);
    assert!(phone.is_none());
    // 审计里不含姓名
    let d: String = c
        .query_row(
            "SELECT detail FROM audit_log WHERE action='PII_ANONYMIZE' ORDER BY seq LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(!d.contains("姓名"));
    assert!(anonymize(&mut c, WHO, &[], 7).is_err());
}

#[test]
fn retention_requires_archived_and_elapsed_days() {
    let mut c = db();
    let (a, v) = ids(&mut c);
    // 未归档
    assert_eq!(
        retention_preview(&c, a).unwrap_err().code,
        ErrorCode::StateConflict
    );
    c.execute(
        "UPDATE activity SET status=4, updated_at=1000, archived_at=1000 WHERE id=?1",
        [a],
    )
    .unwrap();
    assert_eq!(retention_preview(&c, a).unwrap(), 3);
    // 未满 30 天
    let e = retention_purge(&mut c, WHO, a, 30, 1000 + 29 * 86_400_000).unwrap_err();
    assert_eq!(e.code, ErrorCode::StateConflict);
    assert_eq!(
        retention_purge(&mut c, WHO, a, 30, 1000 + 31 * 86_400_000).unwrap(),
        3
    );
    let left: i64 = c
        .query_row(
            "SELECT COUNT(*) FROM participant WHERE id IN (?1,?2,?3) AND staff_no NOT LIKE 'ANON-%'",
            [v[0], v[1], v[2]],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(left, 0);
}

#[test]
fn retention_skips_people_in_live_activities() {
    let mut c = db();
    let (a, v) = ids(&mut c);
    let (b, _, _) = activity_with_prize(&mut c, 1);
    activity::pool_add(&mut c, WHO, b, Some(&v[..1]), 2).unwrap();
    c.execute(
        "UPDATE activity SET status=4, updated_at=0 WHERE id=?1",
        [a],
    )
    .unwrap();
    assert_eq!(retention_purge(&mut c, WHO, a, 0, 10).unwrap(), 2);
}
