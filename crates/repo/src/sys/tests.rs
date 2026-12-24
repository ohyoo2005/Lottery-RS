use super::*;
use crate::backup::{create, KIND_AUTO_START, KIND_MANUAL};
use crate::testutil::*;
use tempfile::tempdir;

fn count(c: &Connection, t: &str) -> i64 {
    c.query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get(0))
        .unwrap()
}

#[test]
fn reset_business_keeps_people_and_audit_and_backs_up_first() {
    let mut c = db();
    let (_a, _pz, _ap) = activity_with_prize(&mut c, 3);
    person(&mut c, "E1", "甲");
    let d = tempdir().unwrap();
    assert_eq!(
        data_reset(
            &mut c,
            WHO,
            d.path(),
            ResetScope::Business,
            "reset",
            "x",
            0,
            1
        )
        .unwrap_err()
        .code,
        ErrorCode::ConfirmMismatch
    );
    assert_eq!(
        data_reset(
            &mut c,
            WHO,
            d.path(),
            ResetScope::Business,
            "RESET",
            " ",
            0,
            1
        )
        .unwrap_err()
        .code,
        ErrorCode::InvalidParam
    );
    assert_eq!(count(&c, "backup_record"), 0, "校验未过不得有任何副作用");
    let audit_before = count(&c, "audit_log");
    let protect = data_reset(
        &mut c,
        WHO,
        d.path(),
        ResetScope::Business,
        "RESET",
        "年会结束清场",
        0,
        2,
    )
    .unwrap();
    assert_eq!(
        (
            count(&c, "activity"),
            count(&c, "activity_prize"),
            count(&c, "participant"),
            count(&c, "prize")
        ),
        (0, 0, 1, 1)
    );
    assert!(count(&c, "audit_log") > audit_before, "审计只增不删");
    assert_eq!(audit_count(&c, "DATA_RESET"), 1);
    // 保护性备份里还有被重置前的数据
    let recs = crate::backup::list(&c).unwrap();
    assert_eq!(
        recs.iter().find(|r| r.id == protect).unwrap().rows_summary["activity"],
        1
    );
    assert!(crate::audit::verify_all(&c).unwrap().ok());
}

#[test]
fn reset_all_clears_people_and_prizes_and_logs_scope_is_refused() {
    let mut c = db();
    activity_with_prize(&mut c, 3);
    person(&mut c, "E1", "甲");
    let d = tempdir().unwrap();
    data_reset(&mut c, WHO, d.path(), ResetScope::All, "RESET", "x", 0, 1).unwrap();
    assert_eq!((count(&c, "participant"), count(&c, "prize")), (0, 0));
    assert_eq!(
        ResetScope::parse("logs").unwrap_err().code,
        ErrorCode::AuditAppendOnly
    );
    assert_eq!(
        ResetScope::parse("zzz").unwrap_err().code,
        ErrorCode::InvalidParam
    );
    assert_eq!(ResetScope::parse("business").unwrap(), ResetScope::Business);
}

#[test]
fn reset_with_drawn_rounds_respects_fk_order() {
    use crate::round::{self, UpsertReq};
    let mut c = db();
    let (a, _pz, ap) = activity_with_prize(&mut c, 3);
    let ids: Vec<i64> = (0..5)
        .map(|i| person(&mut c, &format!("E{i}"), "人"))
        .collect();
    crate::activity::pool_add(&mut c, WHO, a, Some(&ids), 1).unwrap();
    crate::activity::set_status(&mut c, WHO, a, lottery_core::activity::Action::Activate, 2)
        .unwrap();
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
    let d = tempdir().unwrap();
    // 开奖中 / 待确认时拒绝重置，且不产生任何删除
    for step in ["drawing", "pending"] {
        let e = data_reset(
            &mut c,
            WHO,
            d.path(),
            ResetScope::Business,
            "RESET",
            "清场",
            0,
            7,
        )
        .unwrap_err();
        assert_eq!(e.code, lottery_core::ErrorCode::StateConflict, "{step}");
        assert_eq!(count(&c, "win_record"), 2);
        if step == "drawing" {
            round::finish(&mut c, WHO, r, 6).unwrap();
        }
    }
    round::confirm(&mut c, WHO, r, 6).unwrap();
    data_reset(
        &mut c,
        WHO,
        d.path(),
        ResetScope::Business,
        "RESET",
        "清场",
        0,
        7,
    )
    .unwrap();
    for t in [
        "draw_round",
        "win_record",
        "pool_snapshot",
        "pool_member",
        "draw_event",
    ] {
        assert_eq!(count(&c, t), 0, "{t}");
    }
}

#[test]
fn health_flags_missing_backup_then_ok_and_detects_clock_rollback() {
    let mut c = db();
    person(&mut c, "E1", "甲"); // 审计 ts=100
    let d = tempdir().unwrap();
    let h = health(&c, d.path(), false, 200).unwrap();
    let lv = |k: &str, h: &[Check]| h.iter().find(|x| x.key == k).unwrap().level;
    assert_eq!(
        (
            lv("db", &h),
            lv("audit", &h),
            lv("backup", &h),
            lv("clock", &h),
            lv("key", &h)
        ),
        ("ok", "ok", "warn", "ok", "ok")
    );
    create(&mut c, WHO, d.path(), KIND_MANUAL, None, "", 0, 300).unwrap();
    let h = health(&c, d.path(), true, 400).unwrap();
    assert_eq!((lv("backup", &h), lv("key", &h)), ("ok", "warn"));
    // 24 小时后备份过期
    let h = health(&c, d.path(), false, 300 + 25 * 3600 * 1000).unwrap();
    assert_eq!(lv("backup", &h), "warn");
    // 时钟回拨：当前时间远早于最近审计
    let h = health(&c, d.path(), false, -1_000_000).unwrap();
    assert_eq!(lv("clock", &h), "warn");
}

#[test]
fn health_detects_audit_tamper() {
    let mut c = db();
    person(&mut c, "E1", "甲");
    person(&mut c, "E2", "乙");
    c.execute_batch("DROP TRIGGER audit_log_no_update").unwrap();
    c.execute(
        "UPDATE audit_log SET action='X' WHERE seq=(SELECT MAX(seq) FROM audit_log)", // redline-ok: 篡改检测测试
        [],
    )
    .unwrap();
    let d = tempdir().unwrap();
    let h = health(&c, d.path(), false, 200).unwrap();
    assert_eq!(h.iter().find(|x| x.key == "audit").unwrap().level, "error");
}

#[test]
fn info_reports_sizes() {
    let c = db();
    let d = tempdir().unwrap();
    let i = info(&c, d.path(), false).unwrap();
    assert!(i.db_bytes > 0 && i.audit_count >= 0);
    assert_eq!(i.schema_version as usize, crate::MIGRATIONS.len());
    assert!(
        write_guard(d.path()).is_ok() || free_space(d.path()).unwrap_or(u64::MAX) < MIN_FREE_BYTES
    );
}

#[test]
fn fresh_install_opens_without_recovery() {
    let d = tempdir().unwrap();
    let (c, note) =
        open_with_recovery(&d.path().join("lottery.db"), &d.path().join("backups"), 1).unwrap();
    assert!(note.is_none());
    assert_eq!(count(&c, "audit_log"), 0);
}

#[test]
fn corrupt_db_is_quarantined_and_restored_from_latest_valid_backup_d1() {
    let d = tempdir().unwrap();
    let db_path = d.path().join("lottery.db");
    let bdir = d.path().join("backups");
    {
        let mut c = open_and_migrate(&db_path).unwrap();
        person(&mut c, "E1", "甲");
        create(&mut c, WHO, &bdir, KIND_AUTO_START, None, "", 0, 1000).unwrap();
        person(&mut c, "E2", "乙");
        create(&mut c, WHO, &bdir, KIND_AUTO_START, None, "", 0, 2000).unwrap(); // 最新，但稍后损坏它
        person(&mut c, "E3", "丙");
    }
    // 最新备份损坏
    let newest = std::fs::read_dir(&bdir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.to_string_lossy().contains("-2000.db"))
        .unwrap();
    std::fs::write(&newest, b"this is not sqlite").unwrap();
    // 主库损坏
    std::fs::write(&db_path, b"garbage garbage garbage garbage").unwrap();
    let (c, note) = open_with_recovery(&db_path, &bdir, 5000).unwrap();
    let note = note.expect("应触发自愈");
    assert!(note.quarantined.contains(".corrupt-5000"));
    assert_eq!(
        note.backup_created_at, 1000,
        "应跳过损坏的最新备份，用次新的"
    );
    assert_eq!(count(&c, "participant"), 1);
    assert!(
        d.path().join(&note.quarantined).exists(),
        "损坏文件应被保留以便取证"
    );
}

#[test]
fn corrupt_db_without_any_backup_degrades_to_fresh_db() {
    // PV-41：没有可用备份也不拒绝启动——隔离损坏文件，以全新空库继续营业并明确告知
    let d = tempdir().unwrap();
    let db_path = d.path().join("lottery.db");
    std::fs::write(&db_path, b"garbage garbage garbage garbage").unwrap();
    let (c, note) = open_with_recovery(&db_path, &d.path().join("no-such-dir"), 1).unwrap();
    let note = note.unwrap();
    assert!(note.restored_from.is_empty());
    assert!(d.path().join(&note.quarantined).exists());
    assert_eq!(count(&c, "participant"), 0);
}

#[test]
fn newer_schema_is_not_auto_recovered() {
    // 库的 user_version 高于程序已知版本 → 迁移器拒绝，必须阻断而不是“自愈”
    let d = tempdir().unwrap();
    let db_path = d.path().join("lottery.db");
    {
        let c = open_and_migrate(&db_path).unwrap();
        c.execute_batch("PRAGMA user_version = 99").unwrap();
    }
    let e = open_with_recovery(&db_path, &d.path().join("backups"), 1)
        .err()
        .unwrap();
    assert_eq!(e.code, ErrorCode::BackupVersion);
    assert!(db_path.exists());
}
