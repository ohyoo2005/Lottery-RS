use super::*;
use lottery_core::activity::Action;
use lottery_repo::activity as act;
use lottery_repo::auth::{bootstrap_admin, change_password, create_user, login, LoginReq};
use lottery_repo::common::Actor;
use lottery_repo::open_in_memory_migrated;
use lottery_repo::{participant, prize};

const WHO: Actor<'static> = Actor {
    id: 1,
    username: "admin",
};

fn person(c: &mut Connection, no: &str, name: &str) -> i64 {
    let r: participant::UpsertReq =
        serde_json::from_value(json!({"staffNo": no, "name": name})).unwrap();
    participant::upsert(c, WHO, None, &r, 100).unwrap()
}

fn activity_with_prize(c: &mut Connection, qty: i64) -> (i64, i64, i64) {
    let pz = prize::upsert(
        c,
        WHO,
        &serde_json::from_value(json!({"name": "一等奖", "level": 1})).unwrap(),
        100,
    )
    .unwrap();
    let a = act::upsert(
        c,
        WHO,
        &serde_json::from_value(json!({"name": "年会"})).unwrap(),
        100,
    )
    .unwrap();
    let ap = act::prize_bind(
        c,
        WHO,
        &serde_json::from_value(json!({"activityId": a, "prizeId": pz, "totalQty": qty})).unwrap(),
        100,
    )
    .unwrap();
    (a, pz, ap)
}
use serde_json::{json, Value};

const T: i64 = 5_000_000;

struct Fx {
    s: AppState,
    admin: String,
    op: String,
    aud: String,
    a: i64,
    ap: i64,
}

fn tok(c: &mut Connection, u: &str, p: &str) -> String {
    login(
        c,
        &LoginReq {
            username: u,
            password: p,
            window_kind: "admin",
        },
        T,
    )
    .unwrap()
    .token
}

fn fx() -> Fx {
    let mut c = open_in_memory_migrated().unwrap();
    let pwd = bootstrap_admin(&mut c, T).unwrap().unwrap();
    let t0 = tok(&mut c, "admin", &pwd);
    let admin = change_password(&mut c, &t0, &pwd, "NewPassw0rd9", T)
        .unwrap()
        .token;
    create_user(&c, "op", "操作员", "Passw0rd123", "operator", false, T).unwrap();
    create_user(&c, "aud", "审计", "Passw0rd123", "auditor", false, T).unwrap();
    let op = tok(&mut c, "op", "Passw0rd123");
    let aud = tok(&mut c, "aud", "Passw0rd123");
    let (a, _pz, ap) = activity_with_prize(&mut c, 5);
    let ids: Vec<i64> = (0..10)
        .map(|i| person(&mut c, &format!("E{i}"), "人"))
        .collect();
    act::pool_add(&mut c, WHO, a, Some(&ids), T).unwrap();
    act::set_status(&mut c, WHO, a, Action::Activate, T).unwrap();
    Fx {
        s: AppState::new(c),
        admin,
        op,
        aud,
        a,
        ap,
    }
}

fn ok<X: Serialize>(r: ApiResponse<X>) -> Value {
    let j = serde_json::to_value(r).unwrap();
    assert_eq!(j["ok"], true, "{j}");
    j["data"].clone()
}

fn code<X: Serialize>(r: ApiResponse<X>) -> String {
    let j = serde_json::to_value(r).unwrap();
    assert_eq!(j["ok"], false, "{j}");
    j["code"].as_str().unwrap().to_string()
}

fn req(f: &Fx) -> UpsertReq {
    UpsertReq {
        id: None,
        activity_id: f.a,
        ap_id: f.ap,
        name: "第一轮".into(),
        repeat_policy: 1,
        batch_size: 2,
    }
}

#[test]
fn auditor_is_denied_and_bad_token_is_e1002() {
    let f = fx();
    // 审计员可只读回看轮次与名单，但不能操作
    ok(round_list(&f.s, &f.aud, f.a, T));
    let acts = ok(history_activities(&f.s, &f.aud, T));
    assert_eq!(acts.as_array().unwrap().len(), 1);
    assert_eq!(code(round_upsert(&f.s, &f.aud, req(&f), T)), "E1003");
    assert_eq!(code(round_draw(&f.s, &f.aud, 1, T)), "E1003");
    assert_eq!(code(display_state_get(&f.s, &f.aud, f.a, T)), "E1003");
    assert_eq!(code(round_list(&f.s, "bogus", f.a, T)), "E1002");
}

#[test]
fn full_four_step_flow_through_ipc() {
    let f = fx();
    let id = ok(round_upsert(&f.s, &f.op, req(&f), T)).as_i64().unwrap();
    let fr = ok(round_freeze(&f.s, &f.op, id, T));
    assert_eq!(fr["poolTotal"], 10);
    assert_eq!(fr["seedHash"].as_str().unwrap().len(), 64);
    // 冻结后的 JSON 里没有种子字段（红线 F1）
    let v = ok(round_get(&f.s, &f.op, id, T));
    assert!(v.get("seed").is_none());
    ok(round_start(&f.s, &f.op, id, T));
    let d = ok(round_draw(&f.s, &f.op, id, T));
    assert_eq!(d["winners"].as_array().unwrap().len(), 2);
    // 预览与大屏同一函数：两次调用数据相同
    let s1 = ok(display_state_get(&f.s, &f.op, f.a, T));
    let s2 = ok(display_state_get(&f.s, &f.admin, f.a, T));
    assert_eq!(s1, s2);
    assert_eq!(s1["winners"].as_array().unwrap().len(), 2);
    ok(round_finish(&f.s, &f.op, id, T));
    assert_eq!(code(round_void(&f.s, &f.op, id, "  ".into(), T)), "E1001");
    ok(round_confirm(&f.s, &f.op, id, T));
    // 确认后种子公开且可复算
    let rep = ok(fairness_verify(&f.s, &f.aud, id, T));
    assert_eq!(rep["ok"], true);
    assert_eq!(rep["revealed"], true);
    let evs = ok(draw_event_list(&f.s, &f.admin, id, T));
    assert!(evs.as_array().unwrap().iter().any(|e| e["kind"] == "draw"));
    // 界面与大屏拿到的数据里不带内定信息
    assert!(evs
        .as_array()
        .unwrap()
        .iter()
        .all(|e| e.get("payload").is_none()));
    let winners = ok(round_winners(&f.s, &f.admin, id, T));
    assert!(winners
        .as_array()
        .unwrap()
        .iter()
        .all(|w| w.get("isFixed").is_none()));
}
