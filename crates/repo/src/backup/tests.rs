use super::*;
use crate::testutil::*;
use tempfile::tempdir;

const FREE: u64 = 0;

fn count(c: &Connection, t: &str) -> i64 {
    c.query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get(0))
        .unwrap()
}

#[test]
fn create_records_sha_summary_and_audit() {
    let mut c = db();
    person(&mut c, "E1", "甲");
    let d = tempdir().unwrap();
    let id = create(&mut c, WHO, d.path(), KIND_MANUAL, None, "手动", FREE, 1000).unwrap();
    let r = list(&c).unwrap();
    assert_eq!(r.len(), 1);
    assert_eq!(
        (r[0].id, r[0].is_encrypted, r[0].file_exists),
        (id, false, true)
    );
    assert_eq!(r[0].rows_summary["participant"], 1);
    assert_eq!(r[0].sha256.len(), 64);
    assert_eq!(audit_count(&c, "BACKUP_CREATE"), 1);
    // 明文备份是合法 SQLite 文件
    assert!(std::fs::read(&r[0].file_path)
        .unwrap()
        .starts_with(b"SQLite format 3"));
    // 审计里不含口令/路径外的敏感内容
    let det: String = c
        .query_row(
            "SELECT detail FROM audit_log WHERE action='BACKUP_CREATE'",
            [],
            |x| x.get(0),
        )
        .unwrap();
    assert!(!det.contains("passphrase"));
}

#[test]
fn encrypted_backup_needs_passphrase_and_hides_plaintext() {
    let mut c = db();
    person(&mut c, "E1", "甲");
    let d = tempdir().unwrap();
    let id = create(
        &mut c,
        WHO,
        d.path(),
        KIND_MANUAL,
        Some("Pass-1234"),
        "",
        FREE,
        1000,
    )
    .unwrap();
    let r = list(&c).unwrap();
    let bytes = std::fs::read(&r[0].file_path).unwrap();
    assert!(!bytes.starts_with(b"SQLite format 3") && r[0].is_encrypted);
    assert_eq!(
        verify(&c, d.path(), Some(id), None, None).unwrap_err().code,
        ErrorCode::BackupCorrupt
    );
    assert_eq!(
        verify(&c, d.path(), Some(id), None, Some("wrong-pass"))
            .unwrap_err()
            .code,
        ErrorCode::BackupCorrupt
    );
    let v = verify(&c, d.path(), Some(id), None, Some("Pass-1234")).unwrap();
    assert!(v.integrity_ok && v.encrypted && v.sha_ok == Some(true));
    assert_eq!(
        create(&mut c, WHO, d.path(), 0, Some("short"), "", FREE, 1001)
            .unwrap_err()
            .code,
        ErrorCode::InvalidParam
    );
}

#[test]
fn tampered_byte_is_e5001() {
    let mut c = db();
    let d = tempdir().unwrap();
    let id = create(&mut c, WHO, d.path(), KIND_MANUAL, None, "", FREE, 1000).unwrap();
    let path = list(&c).unwrap()[0].file_path.clone();
    let mut b = std::fs::read(&path).unwrap();
    let n = b.len() / 2;
    b[n] ^= 0xFF;
    std::fs::write(&path, b).unwrap();
    assert_eq!(
        verify(&c, d.path(), Some(id), None, None).unwrap_err().code,
        ErrorCode::BackupCorrupt
    );
    // 不在记录里的文件（外部 U 盘）：无 sha，靠 integrity_check / 非库文件识别
    std::fs::write(d.path().join("junk.db"), b"not a database at all").unwrap();
    let junk = d.path().join("junk.db");
    assert_eq!(
        verify(&c, d.path(), None, junk.to_str(), None)
            .unwrap_err()
            .code,
        ErrorCode::BackupCorrupt
    );
    assert_eq!(
        verify(&c, d.path(), None, None, None).unwrap_err().code,
        ErrorCode::InvalidParam
    );
}

#[test]
fn backup_roundtrip_restore_brings_back_rows_and_keeps_new_index() {
    let mut c = db();
    let a = person(&mut c, "E1", "甲");
    person(&mut c, "E2", "乙");
    let d = tempdir().unwrap();
    create(&mut c, WHO, d.path(), KIND_MANUAL, None, "基准", FREE, 1000).unwrap();
    let base = list(&c).unwrap()[0].file_path.clone();
    // 之后新增数据与新备份
    person(&mut c, "E3", "丙");
    c.execute("UPDATE participant SET name='改名' WHERE id=?1", [a])
        .unwrap();
    create(&mut c, WHO, d.path(), KIND_MANUAL, None, "之后", FREE, 2000).unwrap();
    assert_eq!(count(&c, "participant"), 3);
    // 确认文本错误
    assert_eq!(
        restore(&mut c, WHO, d.path(), &base, None, "restore", FREE, 3000)
            .unwrap_err()
            .code,
        ErrorCode::ConfirmMismatch
    );
    let rep = restore(&mut c, WHO, d.path(), &base, None, "RESTORE", FREE, 3000).unwrap();
    assert_eq!(rep.rows["participant"], 2);
    assert_eq!(count(&c, "participant"), 2);
    let nm: String = c
        .query_row("SELECT name FROM participant WHERE id=?1", [a], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(nm, "甲");
    // 备份索引：基准 + 之后 + 恢复前保护备份，都还在
    let recs = list(&c).unwrap();
    assert_eq!(recs.len(), 3);
    assert!(recs.iter().any(|r| r.kind == KIND_PROTECT && r.id > 0));
    assert!(recs.iter().all(|r| r.file_exists));
    assert_eq!(audit_count(&c, "BACKUP_RESTORE"), 1);
    // 审计链仍完整
    assert!(crate::audit::verify_all(&c).unwrap().ok());
    // 能用恢复前保护备份“撤销”这次恢复
    let protect = recs
        .iter()
        .find(|r| r.kind == KIND_PROTECT)
        .unwrap()
        .file_path
        .clone();
    restore(&mut c, WHO, d.path(), &protect, None, "RESTORE", FREE, 4000).unwrap();
    assert_eq!(count(&c, "participant"), 3);
}

#[test]
fn restore_rejects_bad_files_without_touching_data() {
    let mut c = db();
    person(&mut c, "E1", "甲");
    let d = tempdir().unwrap();
    let bad = d.path().join("bad.db");
    std::fs::write(&bad, b"garbage").unwrap();
    let e = restore(
        &mut c,
        WHO,
        d.path(),
        bad.to_str().unwrap(),
        None,
        "RESTORE",
        FREE,
        10,
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::BackupCorrupt);
    assert_eq!(count(&c, "participant"), 1);
    assert_eq!(
        count(&c, "backup_record"),
        0,
        "校验失败时不应产生保护性备份"
    );
}

#[test]
fn restore_rejects_newer_schema_e5002() {
    let mut c = db();
    let d = tempdir().unwrap();
    create(&mut c, WHO, d.path(), KIND_MANUAL, None, "", FREE, 1).unwrap();
    let p = list(&c).unwrap()[0].file_path.clone();
    // 伪造“更新版本”的库：直接把 user_version 改大
    let fake = d.path().join("future.db");
    std::fs::copy(&p, &fake).unwrap();
    Connection::open(&fake)
        .unwrap()
        .execute_batch("PRAGMA user_version = 99")
        .unwrap();
    let e = restore(
        &mut c,
        WHO,
        d.path(),
        fake.to_str().unwrap(),
        None,
        "RESTORE",
        FREE,
        2,
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::BackupVersion);
}

#[test]
fn restoring_old_schema_backup_gets_migrated() {
    // 造一份只有 V1 的备份：V2（activity_member）应在恢复后被补上
    let d = tempdir().unwrap();
    let v1 = d.path().join("v1.db");
    {
        let mut c = crate::open_path(&v1).unwrap();
        crate::migrate(&mut c, &MIGRATIONS[..1]).unwrap();
        crate::seed::ensure_builtin_roles(&c).unwrap();
        crate::audit::ensure_genesis(&c).unwrap();
    }
    let mut c = db();
    let rep = restore(
        &mut c,
        WHO,
        d.path(),
        v1.to_str().unwrap(),
        None,
        "RESTORE",
        FREE,
        5,
    )
    .unwrap();
    assert_eq!(rep.schema_version, 1);
    assert_eq!(current_schema(&c).unwrap() as usize, MIGRATIONS.len());
    assert_eq!(count(&c, "activity_member"), 0);
}

#[test]
fn disk_guard_blocks_writes_d2() {
    let mut c = db();
    let d = tempdir().unwrap();
    let e = create(&mut c, WHO, d.path(), KIND_MANUAL, None, "", u64::MAX, 1).unwrap_err();
    assert_eq!(e.code, ErrorCode::DiskFull);
    assert_eq!(count(&c, "backup_record"), 0);
    assert!(
        auto(&mut c, WHO, d.path(), KIND_AUTO_ROUND, u64::MAX, 1)
            .unwrap_err()
            .code
            == ErrorCode::DiskFull
    );
}

#[test]
fn auto_backup_unwritable_dir_gives_strong_hint_d10() {
    let mut c = db();
    let d = tempdir().unwrap();
    let file_as_dir = d.path().join("occupied");
    std::fs::write(&file_as_dir, b"x").unwrap();
    let e = auto(&mut c, WHO, &file_as_dir, KIND_AUTO_START, FREE, 1).unwrap_err();
    assert!(e.msg.contains("手动导出"), "{}", e.msg);
}

#[test]
fn prune_keeps_policy_counts() {
    let mut c = db();
    let d = tempdir().unwrap();
    for i in 0..13 {
        create(
            &mut c,
            WHO,
            d.path(),
            KIND_AUTO_START,
            None,
            "",
            FREE,
            1000 + i,
        )
        .unwrap();
    }
    create(&mut c, WHO, d.path(), KIND_MANUAL, None, "", FREE, 5000).unwrap();
    let n = prune(&mut c, WHO, 6000).unwrap();
    assert_eq!(n, 3);
    let recs = list(&c).unwrap();
    assert_eq!(
        recs.iter().filter(|r| r.kind == KIND_AUTO_START).count(),
        10
    );
    assert_eq!(recs.iter().filter(|r| r.kind == KIND_MANUAL).count(), 1);
    // 留下的是最新的；被清理的文件已删除
    assert!(recs
        .iter()
        .filter(|r| r.kind == KIND_AUTO_START)
        .all(|r| r.created_at >= 1003));
    let files = std::fs::read_dir(d.path()).unwrap().count();
    assert_eq!(files, 11);
    assert_eq!(prune(&mut c, WHO, 6001).unwrap(), 0);
    assert_eq!(latest_at(&c).unwrap(), Some(5000));
}

#[test]
fn mirror_copy_makes_redundant_copy_and_health_flags_missing() {
    let mut c = db();
    let d = tempdir().unwrap();
    let m = tempdir().unwrap();
    crate::setting::set(
        &mut c,
        WHO,
        "data.backup_mirror_dir",
        &serde_json::json!(m.path().to_string_lossy()),
        1,
    )
    .unwrap();
    let id = create(&mut c, WHO, d.path(), KIND_MANUAL, None, "", 0, 5).unwrap();
    let rec = list(&c).unwrap().into_iter().find(|r| r.id == id).unwrap();
    let name = std::path::Path::new(&rec.file_path)
        .file_name()
        .unwrap()
        .to_owned();
    assert!(m.path().join(&name).exists(), "镜像目录应有同名副本");
    let h = crate::sys::health(&c, d.path(), false, 6).unwrap();
    assert_eq!(h.iter().find(|x| x.key == "mirror").unwrap().level, "ok");
    std::fs::remove_file(m.path().join(&name)).unwrap();
    let h = crate::sys::health(&c, d.path(), false, 6).unwrap();
    assert_eq!(h.iter().find(|x| x.key == "mirror").unwrap().level, "warn");
}
