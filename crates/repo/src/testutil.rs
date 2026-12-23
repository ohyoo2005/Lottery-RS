//! 仓储层测试共用夹具。

use crate::common::{Actor, PageReq};
use crate::open_in_memory_migrated;
use lottery_core::crypto::MasterKey;
use rusqlite::Connection;

pub const WHO: Actor<'static> = Actor {
    id: 1,
    username: "admin",
};
pub const KEY: MasterKey = [7u8; 32];
pub const PG: PageReq = PageReq { page: 1, size: 100 };

pub fn db() -> Connection {
    open_in_memory_migrated().unwrap()
}

pub fn audit_count(c: &Connection, action: &str) -> i64 {
    c.query_row(
        "SELECT COUNT(*) FROM audit_log WHERE action=?1",
        [action],
        |r| r.get(0),
    )
    .unwrap()
}

/// 造一个人，返回 id。
pub fn person(c: &mut Connection, no: &str, name: &str) -> i64 {
    crate::participant::upsert(
        c,
        WHO,
        Some(&KEY),
        &crate::participant::UpsertReq {
            id: None,
            staff_no: no.into(),
            name: name.into(),
            department: "研发部".into(),
            ptype: 0,
            phone: None,
            weight: 1,
            tags: vec![],
            status: 0,
        },
        100,
    )
    .unwrap()
}

/// 造奖项 + 活动并绑定，返回 (activity_id, prize_id, ap_id)。
pub fn activity_with_prize(c: &mut Connection, qty: i64) -> (i64, i64, i64) {
    use crate::{activity, prize};
    let pz = prize::upsert(
        c,
        WHO,
        &prize::PrizeReq {
            id: None,
            name: "一等奖".into(),
            level: 1,
            remark: "".into(),
            is_enabled: true,
        },
        100,
    )
    .unwrap();
    let a = activity::upsert(
        c,
        WHO,
        &activity::ActivityReq {
            id: None,
            name: "年会".into(),
            description: "".into(),
            draw_mode: 1,
            plan_start: None,
            plan_end: None,
        },
        100,
    )
    .unwrap();
    let ap = activity::prize_bind(
        c,
        WHO,
        &activity::BindReq {
            activity_id: a,
            prize_id: pz,
            total_qty: qty,
            unlock_hint: "".into(),
        },
        100,
    )
    .unwrap();
    (a, pz, ap)
}
