//! V1 基线的行为测试：触发器、视图、约束、审计链（设计文档 §19.3）。

use crate::audit::{append, verify_all, NewAudit};
use crate::{open_and_migrate, open_in_memory_migrated};
use rusqlite::{params, Connection};
use serde_json::json;

fn ev(n: i64) -> NewAudit<'static> {
    NewAudit {
        ts: 1_000 + n,
        user_id: Some(1),
        username: "admin",
        action: "LOGIN",
        target_kind: "user",
        target_id: "1",
        detail: json!({"n": n, "phone": "138****5678"}),
    }
}

/// 造一套最小业务数据：活动/奖项/绑定/轮次/名单，返回 (activity, ap, round, participant)。
fn seed_business(c: &Connection) -> (i64, i64, i64, i64) {
    c.execute_batch(
        "INSERT INTO activity(name, created_by, created_at, updated_at) VALUES ('年会','admin',1,1);
         INSERT INTO prize(name, created_at, updated_at) VALUES ('一等奖',1,1);
         INSERT INTO activity_prize(activity_id, prize_id, total_qty) VALUES (1,1,3);
         INSERT INTO draw_round(activity_id, ap_id, name, created_by, created_at) VALUES (1,1,'第1轮','admin',1);
         INSERT INTO participant(staff_no, name, created_at, updated_at) VALUES ('E001','张三',1,1);
         INSERT INTO participant(staff_no, name, created_at, updated_at) VALUES ('E002','李四',1,1);
         INSERT INTO participant(staff_no, name, created_at, updated_at) VALUES ('E003','王五',1,1);",
    )
    .unwrap();
    (1, 1, 1, 1)
}

fn add_win(c: &Connection, participant: i64, seq: i64, code: &str) {
    c.execute(
        "INSERT INTO win_record(round_id, activity_id, ap_id, participant_id, prize_name, prize_level,
           staff_no, name, department, ptype, seq, draw_time, drawn_by, claim_code, created_at)
         VALUES (1,1,1,?1,'一等奖',1,'E','n','d',0,?2,1,'admin',?3,1)",
        params![participant, seq, code],
    )
    .unwrap();
}

fn remaining(c: &Connection) -> (i64, i64) {
    c.query_row(
        "SELECT drawn_qty, remaining_qty FROM v_activity_prize_progress WHERE ap_id=1",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .unwrap()
}

fn drawn_count(c: &Connection) -> i64 {
    c.query_row("SELECT drawn_count FROM draw_round WHERE id=1", [], |r| {
        r.get(0)
    })
    .unwrap()
}

#[test]
fn baseline_creates_all_tables_and_sets_version() {
    let c = open_in_memory_migrated().unwrap();
    let v: u32 = c
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    assert_eq!(v as usize, crate::MIGRATIONS.len());
    for t in [
        "participant",
        "activity",
        "prize",
        "activity_prize",
        "draw_round",
        "pool_snapshot",
        "pool_member",
        "win_record",
        "staff_prize_rule",
        "role",
        "sys_user",
        "session",
        "audit_log",
        "draw_event",
        "setting",
        "dict_item",
        "sensitive_word",
        "help_article",
        "backup_record",
        "app_meta",
    ] {
        let n: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?1",
                [t],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 1, "缺表 {t}");
    }
}

#[test]
fn builtin_roles_seeded_once() {
    let c = open_in_memory_migrated().unwrap();
    let n: i64 = c
        .query_row("SELECT COUNT(*) FROM role WHERE is_system=1", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(n, 3);
    assert_eq!(
        crate::seed::ensure_builtin_roles(&c).unwrap(),
        0,
        "幂等：不得重复插入"
    );
    let admin: String = c
        .query_row("SELECT permissions FROM role WHERE code='admin'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Vec<String>>(&admin).unwrap().len(),
        53
    );
}

#[test]
fn audit_log_rejects_update_and_delete() {
    let c = open_in_memory_migrated().unwrap();
    append(&c, &ev(1)).unwrap();
    let up = c
        .execute("UPDATE audit_log SET action='X'", []) // redline-ok: 触发器负向测试
        .unwrap_err();
    assert_eq!(
        crate::Error::from(up).code(),
        lottery_core::ErrorCode::AuditAppendOnly
    );
    let del = c.execute("DELETE FROM audit_log", []).unwrap_err(); // redline-ok: 触发器负向测试
    assert_eq!(
        crate::Error::from(del).code(),
        lottery_core::ErrorCode::AuditAppendOnly
    );
}

#[test]
fn audit_chain_appends_and_verifies() {
    let c = open_in_memory_migrated().unwrap();
    for n in 1..=20 {
        assert_eq!(append(&c, &ev(n)).unwrap(), n);
    }
    let rep = verify_all(&c).unwrap();
    assert!(rep.ok());
    assert_eq!(rep.checked, 20);
}

#[test]
fn direct_tampering_is_detected_even_after_dropping_triggers() {
    // 模拟“拿到库文件的攻击者”：先拆触发器再改库——哈希链仍须发现
    let c = open_in_memory_migrated().unwrap();
    for n in 1..=10 {
        append(&c, &ev(n)).unwrap();
    }
    c.execute_batch("DROP TRIGGER audit_log_no_update;")
        .unwrap();
    c.execute("UPDATE audit_log SET detail='{\"n\":999}' WHERE seq=4", []) // redline-ok: 触发器负向测试
        .unwrap();
    assert_eq!(verify_all(&c).unwrap().broken_at, Some(4));
}

#[test]
fn audit_rolls_back_with_business_transaction() {
    // 业务与审计同生共死：事务回滚则审计不入链
    let mut c = open_in_memory_migrated().unwrap();
    {
        let tx = c.transaction().unwrap();
        append(&tx, &ev(1)).unwrap();
        tx.rollback().unwrap();
    }
    let n: i64 = c
        .query_row("SELECT COUNT(*) FROM audit_log", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 0);
    append(&c, &ev(2)).unwrap();
    assert_eq!(append(&c, &ev(3)).unwrap(), 2, "回滚不应留下 seq 空洞");
    assert!(verify_all(&c).unwrap().ok());
}

#[test]
fn remaining_is_derived_and_void_frees_quota() {
    let c = open_in_memory_migrated().unwrap();
    seed_business(&c);
    assert_eq!(remaining(&c), (0, 3));
    add_win(&c, 1, 1, "AAAAAAAA");
    add_win(&c, 2, 2, "BBBBBBBB");
    assert_eq!(remaining(&c), (2, 1));
    // 作废（3）释放名额；弃奖（2）仍占名额以保留台账可追溯
    c.execute("UPDATE win_record SET claim_status=3 WHERE seq=2", [])
        .unwrap();
    assert_eq!(remaining(&c), (1, 2));
    c.execute("UPDATE win_record SET claim_status=2 WHERE seq=1", [])
        .unwrap();
    assert_eq!(remaining(&c), (1, 2));
}

#[test]
fn drawn_count_trigger_tracks_non_voided() {
    let c = open_in_memory_migrated().unwrap();
    seed_business(&c);
    add_win(&c, 1, 1, "AAAAAAAA");
    add_win(&c, 2, 2, "BBBBBBBB");
    assert_eq!(drawn_count(&c), 2);
    c.execute("UPDATE win_record SET claim_status=3 WHERE seq=1", [])
        .unwrap();
    assert_eq!(drawn_count(&c), 1);
}

#[test]
fn unique_and_check_constraints_hold() {
    let c = open_in_memory_migrated().unwrap();
    seed_business(&c);
    add_win(&c, 1, 1, "AAAAAAAA");
    // 同轮 seq 唯一 / 确认码全局唯一
    let dup_seq = c.execute(
        "INSERT INTO win_record(round_id, activity_id, ap_id, participant_id, prize_name, prize_level, staff_no, name, department, ptype, seq, draw_time, drawn_by, claim_code, created_at)
         VALUES (1,1,1,2,'x',1,'E','n','d',0,1,1,'a','CCCCCCCC',1)", []);
    assert!(dup_seq.is_err());
    // 权重范围 / 批量范围
    assert!(c
        .execute("UPDATE participant SET weight=11 WHERE id=1", [])
        .is_err());
    assert!(c
        .execute("UPDATE draw_round SET batch_size=101 WHERE id=1", [])
        .is_err());
    // 外键开启
    assert!(c
        .execute(
            "INSERT INTO activity_prize(activity_id, prize_id, total_qty) VALUES (99,1,1)",
            []
        )
        .is_err());
}

#[test]
fn open_and_migrate_on_disk_is_idempotent() {
    let dir = std::env::temp_dir().join(format!("lotteryrs-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("t.db");
    let _ = std::fs::remove_file(&path);
    {
        let c = open_and_migrate(&path).unwrap();
        append(&c, &ev(1)).unwrap();
    }
    let c = open_and_migrate(&path).unwrap(); // 重开：不重复迁移，链与创世保持
    assert_eq!(append(&c, &ev(2)).unwrap(), 2);
    assert!(verify_all(&c).unwrap().ok());
    let mode: String = c
        .query_row("PRAGMA journal_mode", [], |r| r.get(0))
        .unwrap();
    assert_eq!(mode, "wal");
    drop(c);
    let _ = std::fs::remove_dir_all(&dir);
}
