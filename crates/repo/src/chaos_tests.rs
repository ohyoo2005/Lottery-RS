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
