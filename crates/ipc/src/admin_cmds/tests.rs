use super::*;
use lottery_repo::auth::{bootstrap_admin, change_password, create_user, login, LoginReq};
use lottery_repo::open_in_memory_migrated;

const T: i64 = 5_000_000;

fn code<X: serde::Serialize>(r: ApiResponse<X>) -> String {
    let v = serde_json::to_value(r).unwrap();
    v["code"].as_str().unwrap_or("OK").to_string()
}

fn tok(c: &mut rusqlite::Connection, u: &str, p: &str) -> String {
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

#[test]
fn user_admin_flow_and_permission_denied_for_operator() {
    let mut c = open_in_memory_migrated().unwrap();
    let pwd = bootstrap_admin(&mut c, T).unwrap().unwrap();
    let t0 = tok(&mut c, "admin", &pwd);
    let admin = change_password(&mut c, &t0, &pwd, "NewPassw0rd9", T)
        .unwrap()
        .token;
    create_user(&c, "op", "操作员", "Passw0rd123", "operator", false, T).unwrap();
    let op = tok(&mut c, "op", "Passw0rd123");
    let s = AppState::new(c);

    // 操作员无用户管理权限
    assert_eq!(code(user_list(&s, &op, T)), "E1003");
    assert_eq!(code(user_reset_password(&s, &op, 1, T)), "E1003");
    // 管理员创建用户，拿到一次性密码
    let r = user_create(
        &s,
        &admin,
        UserCreate {
            username: "newbie".into(),
            display_name: "新人".into(),
            role_code: "auditor".into(),
        },
        T,
    );
    let v = serde_json::to_value(r).unwrap();
    assert_eq!(v["ok"], true);
    assert!(v["data"]["initialPassword"].as_str().unwrap().len() >= 12);
    assert_eq!(
        serde_json::to_value(user_list(&s, &admin, T)).unwrap()["data"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(
        serde_json::to_value(role_list(&s, &admin, T)).unwrap()["ok"],
        true
    );
    // 不能删/停自己
    assert_eq!(code(user_delete(&s, &admin, 1, T)), "E1005");
}
