//! 混沌/崩溃演练（设计文档 §19.7、DoD“kill -9 恢复矩阵四时点”）。
//!
//! 用磁盘库 + “丢弃连接且不提交/不收尾”模拟进程被杀：SQLite WAL 保证已提交事务持久、未提交事务整体消失。
//! 真正的 kill -9 进程级演练见 docs/运维手册.md（需真机）。

use crate::round::{self, UpsertReq};
use crate::testutil::*;
use crate::{activity, open_and_migrate};
use lottery_core::activity::Action;
use rusqlite::Connection;
use std::path::Path;

fn prepare(path: &Path) -> (i64, i64) {
    let mut c = open_and_migrate(path).unwrap();
    let (a, _pz, ap) = activity_with_prize(&mut c, 5);
    let ids: Vec<i64> = (0..10)
        .map(|i| person(&mut c, &format!("K{i:02}"), &format!("人{i}")))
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
            name: "崩溃演练".into(),
            repeat_policy: 1,
            batch_size: 3,
        },
        3,
    )
    .unwrap();
    (a, r)
}

fn reopen(p: &Path) -> Connection {
    open_and_migrate(p).unwrap()
}

fn status(c: &Connection, r: i64) -> i64 {
    c.query_row("SELECT status FROM draw_round WHERE id=?1", [r], |x| {
        x.get(0)
    })
    .unwrap()
}

fn wins(c: &Connection, r: i64) -> i64 {
    c.query_row(
        "SELECT COUNT(*) FROM win_record WHERE round_id=?1",
        [r],
        |x| x.get(0),
    )
    .unwrap()
}

#[test]
fn crash_point_1_after_freeze_state_and_pool_persist() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("t.db");
    let (_, r) = prepare(&p);
    {
        let mut c = reopen(&p);
        round::freeze(&mut c, WHO, r, 4).unwrap();
    } // 连接丢弃 = 进程被杀
    let c = reopen(&p);
    assert_eq!(status(&c, r), 1);
    let n: i64 = c
        .query_row("SELECT COUNT(*) FROM pool_member", [], |x| x.get(0))
        .unwrap();
    assert_eq!(n, 10);
    assert!(round::unfinished(&c).unwrap().is_empty());
}

#[test]
fn crash_point_2_drawing_state_is_reported_by_startup_scan() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("t.db");
    let (_, r) = prepare(&p);
    {
        let mut c = reopen(&p);
        round::freeze(&mut c, WHO, r, 4).unwrap();
        round::start(&mut c, WHO, r, 5).unwrap();
    }
    let c = reopen(&p);
    let u = round::unfinished(&c).unwrap();
    assert_eq!(u.len(), 1);
    assert_eq!(u[0].id, r);
}

#[test]
fn crash_point_3_uncommitted_draw_leaves_nothing_and_can_redo() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("t.db");
    let (_, r) = prepare(&p);
    {
        let mut c = reopen(&p);
        round::freeze(&mut c, WHO, r, 4).unwrap();
        round::start(&mut c, WHO, r, 5).unwrap();
        // 抽取事务写到一半被杀：手工开事务写入一条记录后不提交
        let tx = c.transaction().unwrap();
        tx.execute("UPDATE draw_round SET drawn_count=99 WHERE id=?1", [r])
            .unwrap();
        // 不 commit，事务随连接丢弃而回滚
    }
    let mut c = reopen(&p);
    assert_eq!(wins(&c, r), 0);
    let drawn: i64 = c
        .query_row("SELECT drawn_count FROM draw_round WHERE id=?1", [r], |x| {
            x.get(0)
        })
        .unwrap();
    assert_eq!(drawn, 0, "未提交的修改必须整体消失");
    // 可正常重抽并通过复算
    round::draw(&mut c, WHO, r, 6).unwrap();
    round::finish(&mut c, WHO, r, 7).unwrap();
    assert!(round::verify(&mut c, WHO, r, 8).unwrap().ok);
}

#[test]
fn crash_point_4_after_draw_commit_results_persist_and_verify() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("t.db");
    let (_, r) = prepare(&p);
    {
        let mut c = reopen(&p);
        round::freeze(&mut c, WHO, r, 4).unwrap();
        round::start(&mut c, WHO, r, 5).unwrap();
        round::draw(&mut c, WHO, r, 6).unwrap();
    } // 抽取已提交、尚未收束时被杀
    let mut c = reopen(&p);
    assert_eq!(wins(&c, r), 3);
    assert_eq!(
        round::unfinished(&c).unwrap().len(),
        1,
        "仍停在开奖中，需走恢复向导"
    );
    round::finish(&mut c, WHO, r, 7).unwrap();
    round::confirm(&mut c, WHO, r, 8).unwrap();
    assert!(round::verify(&mut c, WHO, r, 9).unwrap().ok);
    assert_eq!(wins(&c, r), 3, "收束/确认不得改变已落库名单");
}

#[test]
fn audit_chain_survives_reopen() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("t.db");
    let (_, r) = prepare(&p);
    {
        let mut c = reopen(&p);
        round::freeze(&mut c, WHO, r, 4).unwrap();
    }
    let mut c = reopen(&p);
    assert!(crate::auditq::verify_chain(&mut c, WHO, 9).unwrap().ok);
}

/// 子进程工作者：仅当设置了 CHAOS_DB 时才干活（死循环抽奖），平时是个空测试。
#[test]
fn chaos_child_worker() {
    let Ok(path) = std::env::var("CHAOS_DB") else {
        return;
    };
    let a: i64 = std::env::var("CHAOS_ACT").unwrap().parse().unwrap();
    let ap: i64 = std::env::var("CHAOS_AP").unwrap().parse().unwrap();
    let mut c = open_and_migrate(Path::new(&path)).unwrap();
    let mut t = 100;
    loop {
        let r = round::upsert(
            &mut c,
            WHO,
            &UpsertReq {
                id: None,
                activity_id: a,
                ap_id: ap,
                name: format!("子进程轮{t}"),
                repeat_policy: 2,
                batch_size: 2,
            },
            t,
        )
        .unwrap();
        round::freeze(&mut c, WHO, r, t + 1).unwrap();
        round::start(&mut c, WHO, r, t + 2).unwrap();
        round::draw(&mut c, WHO, r, t + 3).unwrap();
        round::finish(&mut c, WHO, r, t + 4).unwrap();
        round::confirm(&mut c, WHO, r, t + 5).unwrap();
        t += 10;
    }
}

/// 真实进程级 kill -9（PV-51）：子进程不停地走完整四步开奖，父进程在中途 SIGKILL 它，
/// 然后重开数据库检查：完整性、审计链、每轮名单与计数一致、已完成轮次复算通过。
#[test]
fn real_process_kill_leaves_consistent_database() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("k.db");
    let (a, ap) = {
        let mut c = open_and_migrate(&p).unwrap();
        let (a, _pz, ap) = activity_with_prize(&mut c, 100_000);
        let ids: Vec<i64> = (0..60)
            .map(|i| person(&mut c, &format!("Z{i:03}"), &format!("人{i}")))
            .collect();
        activity::pool_add(&mut c, WHO, a, Some(&ids), 1).unwrap();
        activity::set_status(&mut c, WHO, a, Action::Activate, 2).unwrap();
        (a, ap)
    };
    let mut kills = 0;
    for round_no in 0..3 {
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "chaos_tests::chaos_child_worker", "--nocapture"])
            .env("CHAOS_DB", &p)
            .env("CHAOS_ACT", a.to_string())
            .env("CHAOS_AP", ap.to_string())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        // 等子进程真的写出了新的中奖记录，再随机再等一会儿后杀掉
        let count = || -> i64 {
            // 只读连接轮询，不与写入中的子进程争写锁
            let r = Connection::open_with_flags(&p, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
                .unwrap();
            r.busy_timeout(std::time::Duration::from_secs(5)).unwrap();
            r.query_row("SELECT COUNT(*) FROM win_record", [], |x| x.get(0))
                .unwrap_or(0)
        };
        let before = count();
        let start = std::time::Instant::now();
        loop {
            let n = count();
            if n >= before + 4 || start.elapsed().as_secs() > 60 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        std::thread::sleep(std::time::Duration::from_millis(15 * (round_no + 1)));
        child.kill().unwrap();
        child.wait().unwrap();
        kills += 1;

        let mut c = reopen(&p);
        let ic: String = c
            .query_row("PRAGMA integrity_check", [], |x| x.get(0))
            .unwrap();
        assert_eq!(ic, "ok");
        assert!(crate::auditq::verify_chain(&mut c, WHO, 9).unwrap().ok);
        // 每轮：有效中奖数 == drawn_count（触发器维护），无半截数据
        let bad: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM draw_round r WHERE r.drawn_count <>
                 (SELECT COUNT(*) FROM win_record w WHERE w.round_id=r.id AND w.claim_status<>3)",
                [],
                |x| x.get(0),
            )
            .unwrap();
        assert_eq!(bad, 0, "kill -9 后不允许出现计数与记录不一致的轮次");
        // 被杀时最多一个轮次停在中间态；已确认/待确认的轮次复算必须通过
        assert!(round::unfinished(&c).unwrap().len() <= 1);
        let ids: Vec<i64> = c
            .prepare("SELECT id FROM draw_round WHERE status IN (3,4)")
            .unwrap()
            .query_map([], |x| x.get(0))
            .unwrap()
            .map(|x| x.unwrap())
            .collect();
        assert!(!ids.is_empty());
        for id in ids {
            assert!(
                round::verify(&mut c, WHO, id, 10).unwrap().ok,
                "轮次 {id} 复算失败"
            );
        }
        // 清理：把停在中间态的轮次作废/收束掉，下一次循环继续
        for r in round::unfinished(&c).unwrap() {
            if r.drawn_count == 0 {
                round::draw(&mut c, WHO, r.id, 11).unwrap();
            }
            round::finish(&mut c, WHO, r.id, 11).unwrap();
            round::confirm(&mut c, WHO, r.id, 12).unwrap();
        }
    }
    assert_eq!(kills, 3);
}
