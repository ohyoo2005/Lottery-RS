use super::*;
use lottery_repo::auth::{bootstrap_admin, change_password, create_user, login, LoginReq};
use lottery_repo::open_in_memory_migrated;
use lottery_repo::participant;
use serde_json::json;

const T: i64 = 5_000_000;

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

fn code<X: serde::Serialize>(r: ApiResponse<X>) -> String {
    let v = serde_json::to_value(r).unwrap();
    v["code"].as_str().unwrap_or("OK").to_string()
}

fn setup() -> (AppState, String, String) {
    let mut c = open_in_memory_migrated().unwrap();
    let pwd = bootstrap_admin(&mut c, T).unwrap().unwrap();
    let t0 = tok(&mut c, "admin", &pwd);
    let admin = change_password(&mut c, &t0, &pwd, "NewPassw0rd9", T)
        .unwrap()
        .token;
    create_user(&c, "aud", "审计", "Passw0rd123", "auditor", false, T).unwrap();
    let aud = tok(&mut c, "aud", "Passw0rd123");
    (AppState::new(c), admin, aud)
}

#[test]
fn privacy_flow_and_permissions() {
    let (s, admin, aud) = setup();
    assert_eq!(code(privacy_status(&s, "bad", T)), "E1002");
    assert!(matches!(
        serde_json::to_value(privacy_status(&s, &admin, T)).unwrap()["data"],
        serde_json::Value::Null
    ));
    assert!(privacy_accept(&s, &admin, T).is_ok());
    let v = serde_json::to_value(privacy_status(&s, &aud, T)).unwrap();
    assert_eq!(v["data"], json!(T));
    // 审计员没有清除个人信息 / 迁移权限
    assert_eq!(code(pii_anonymize(&s, &aud, vec![1], T)), "E1003");
    assert_eq!(
        code(migrate_from_v1(
            &s,
            &aud,
            String::new(),
            None,
            Default::default(),
            false,
            T
        )),
        "E1003"
    );
}

#[test]
fn anonymize_browse_and_migrate_preview_via_admin() {
    let (s, admin, _) = setup();
    {
        let mut c = s.db.lock().unwrap();
        let w = lottery_repo::common::Actor {
            id: 1,
            username: "admin",
        };
        let r: participant::UpsertReq =
            serde_json::from_value(json!({"staffNo": "E1", "name": "张三"})).unwrap();
        participant::upsert(&mut c, w, None, &r, 1).unwrap();
    }
    assert!(ops_db_stats(&s, &admin, T).is_ok());
    assert_eq!(
        code(ops_data_browse(&s, &admin, "sys_user".into(), 1, 10, T)),
        "E1001"
    );
    assert!(ops_data_browse(&s, &admin, "participant".into(), 1, 10, T).is_ok());
    assert!(pii_anonymize(&s, &admin, vec![1], T).is_ok());
    // 确认词错误
    assert_eq!(
        code(pii_retention_purge(&s, &admin, 1, 0, "x".into(), T)),
        "E1006"
    );
    // 预检：合法 JSON 不落库
    let j = json!({"participants": [{"name": "甲", "employeeId": "X1"}]}).to_string();
    let r = migrate_from_v1(
        &s,
        &admin,
        BASE64.encode(j.as_bytes()),
        None,
        Default::default(),
        false,
        T,
    );
    assert!(r.is_ok());
    let n: i64 =
        s.db.lock()
            .unwrap()
            .query_row(
                "SELECT COUNT(*) FROM participant WHERE staff_no='X1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
    assert_eq!(n, 0);
}

#[test]
fn about_streams_hash_and_export_writes_file() {
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("x.bin");
    std::fs::write(&f, b"abc").unwrap();
    let v = serde_json::to_value(app_about(Some(&f))).unwrap();
    assert_eq!(
        v["data"]["exeSha256"],
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let out = d.path().join("out.xlsx");
    assert!(write_export(out.to_str().unwrap(), &BASE64.encode(b"hello")).is_ok());
    assert_eq!(std::fs::read(&out).unwrap(), b"hello");
    assert_eq!(
        code(write_export("/no/such/dir/x", &BASE64.encode(b"1"))),
        "E1008"
    );
}
