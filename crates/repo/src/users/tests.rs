use super::*;
use crate::auth::{bootstrap_admin, change_password, login, LoginReq};
use crate::open_in_memory_migrated;

const T: i64 = 1_000_000;
const ADMIN: Actor<'static> = Actor {
    id: 1,
    username: "admin",
};

fn all() -> Vec<String> {
    lottery_core::permission::ALL_PERMISSIONS
        .iter()
        .map(|s| s.to_string())
        .collect()
}

fn setup() -> Connection {
    let mut c = open_in_memory_migrated().unwrap();
    bootstrap_admin(&mut c, T).unwrap();
    c
}

fn mk(c: &mut Connection, name: &str, role: &str) -> (i64, String) {
    user_create(
        c,
        ADMIN,
        &all(),
        &UserCreate {
            username: name.into(),
            display_name: "测试".into(),
            role_code: role.into(),
        },
        T,
    )
    .unwrap()
}

#[test]
fn create_login_with_generated_password_forces_change() {
    let mut c = setup();
    let (id, pwd) = mk(&mut c, "op1", "operator");
    assert!(id > 1);
    let ok = login(
        &mut c,
        &LoginReq {
            username: "op1",
            password: &pwd,
            window_kind: "admin",
        },
        T,
    )
    .unwrap();
    assert!(ok.ctx.user.must_change_pwd);
    change_password(&mut c, &ok.token, &pwd, "NewPassw0rd9", T).unwrap();
    // 用户名非法 / 重复
    assert!(user_create(
        &mut c,
        ADMIN,
        &all(),
        &UserCreate {
            username: "a b".into(),
            display_name: "x".into(),
            role_code: "operator".into()
        },
        T
    )
    .is_err());
    assert!(user_create(
        &mut c,
        ADMIN,
        &all(),
        &UserCreate {
            username: "op1".into(),
            display_name: "x".into(),
            role_code: "operator".into()
        },
        T
    )
    .is_err());
}

#[test]
fn generated_password_works_even_with_strict_policy() {
    let mut c = setup();
    c.execute("INSERT OR REPLACE INTO setting(key,value,updated_by,updated_at) VALUES ('security.pwd_require_symbol','true','t',1)", []).unwrap();
    c.execute("INSERT OR REPLACE INTO setting(key,value,updated_by,updated_at) VALUES ('security.pwd_min_length','16','t',1)", []).unwrap();
    let (_, pwd) = mk(&mut c, "op2", "operator");
    let ok = login(
        &mut c,
        &LoginReq {
            username: "op2",
            password: &pwd,
            window_kind: "admin",
        },
        T,
    )
    .unwrap();
    // 改密按策略：缺符号被拒，满足后通过
    assert!(change_password(&mut c, &ok.token, &pwd, "NewPassw0rd9", T).is_err());
    assert!(change_password(&mut c, &ok.token, &pwd, "NewPassw0rd9!!!!xyz", T).is_ok());
}

#[test]
fn cannot_grant_permissions_the_actor_lacks() {
    let mut c = setup();
    let limited: Vec<String> = vec!["role:manage".into(), "user:manage".into()];
    let e = role_upsert(
        &mut c,
        ADMIN,
        &limited,
        &RoleUpsert {
            id: None,
            code: "x".into(),
            name: "X".into(),
            permissions: vec!["system:reset".into()],
            remark: "".into(),
        },
        T,
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::PermissionDenied);
    let e = user_create(
        &mut c,
        ADMIN,
        &limited,
        &UserCreate {
            username: "boss".into(),
            display_name: "x".into(),
            role_code: "admin".into(),
        },
        T,
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::PermissionDenied);
}

#[test]
fn last_admin_and_self_are_protected() {
    let mut c = setup();
    let e = user_update(
        &mut c,
        ADMIN,
        &all(),
        &UserUpdate {
            id: 1,
            display_name: "x".into(),
            role_code: "operator".into(),
            status: 1,
        },
        T,
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::StateConflict);
    let e = user_delete(&mut c, ADMIN, 1, T).unwrap_err();
    assert_eq!(e.code, ErrorCode::StateConflict);
    // 第二个管理员存在后，由其降级第一个管理员可以
    let (id2, _) = mk(&mut c, "adm2", "admin");
    let a2 = Actor {
        id: id2,
        username: "adm2",
    };
    user_update(
        &mut c,
        a2,
        &all(),
        &UserUpdate {
            id: 1,
            display_name: "旧管理员".into(),
            role_code: "operator".into(),
            status: 1,
        },
        T,
    )
    .unwrap();
    // 现在 adm2 是唯一管理员，不能自降
    assert!(user_update(
        &mut c,
        a2,
        &all(),
        &UserUpdate {
            id: id2,
            display_name: "x".into(),
            role_code: "operator".into(),
            status: 1
        },
        T
    )
    .is_err());
}

#[test]
fn disable_kills_sessions_reset_password_and_delete_rules() {
    let mut c = setup();
    let (id, pwd) = mk(&mut c, "op3", "operator");
    let ok = login(
        &mut c,
        &LoginReq {
            username: "op3",
            password: &pwd,
            window_kind: "admin",
        },
        T,
    )
    .unwrap();
    user_update(
        &mut c,
        ADMIN,
        &all(),
        &UserUpdate {
            id,
            display_name: "x".into(),
            role_code: "operator".into(),
            status: 0,
        },
        T,
    )
    .unwrap();
    assert!(crate::auth::validate_session(&c, &ok.token, T).is_err());
    let new = user_reset_password(&mut c, ADMIN, id, T).unwrap();
    assert_ne!(new, pwd);
    // 有审计记录（登录过）→ 不能删除
    assert_eq!(
        user_delete(&mut c, ADMIN, id, T).unwrap_err().code,
        ErrorCode::StateConflict
    );
    // 从未登录的新账号可以删除
    let (id9, _) = mk(&mut c, "tmp9", "auditor");
    user_delete(&mut c, ADMIN, id9, T).unwrap();
    assert!(user_list(&c).unwrap().iter().all(|u| u.id != id9));
}

#[test]
fn custom_role_lifecycle_and_system_roles_immutable() {
    let mut c = setup();
    let id = role_upsert(
        &mut c,
        ADMIN,
        &all(),
        &RoleUpsert {
            id: None,
            code: "checker".into(),
            name: "核验员".into(),
            permissions: vec![
                "record:view".into(),
                "record:claim".into(),
                "record:view".into(),
            ],
            remark: "".into(),
        },
        T,
    )
    .unwrap();
    let r = role_list(&c)
        .unwrap()
        .into_iter()
        .find(|r| r.id == id)
        .unwrap();
    assert_eq!(r.permissions.len(), 2);
    assert!(role_upsert(
        &mut c,
        ADMIN,
        &all(),
        &RoleUpsert {
            id: None,
            code: "checker".into(),
            name: "x".into(),
            permissions: vec![],
            remark: "".into()
        },
        T
    )
    .is_err());
    assert!(role_upsert(
        &mut c,
        ADMIN,
        &all(),
        &RoleUpsert {
            id: Some(id),
            code: "checker".into(),
            name: "x".into(),
            permissions: vec!["nope:x".into()],
            remark: "".into()
        },
        T
    )
    .is_err());
    let sys = role_list(&c)
        .unwrap()
        .into_iter()
        .find(|r| r.is_system)
        .unwrap();
    assert!(role_upsert(
        &mut c,
        ADMIN,
        &all(),
        &RoleUpsert {
            id: Some(sys.id),
            code: sys.code.clone(),
            name: "x".into(),
            permissions: vec![],
            remark: "".into()
        },
        T
    )
    .is_err());
    assert!(role_delete(&mut c, ADMIN, sys.id, T).is_err());
    let (uid, _) = mk(&mut c, "chk1", "checker");
    assert_eq!(
        role_delete(&mut c, ADMIN, id, T).unwrap_err().code,
        ErrorCode::StateConflict
    );
    user_delete(&mut c, ADMIN, uid, T).unwrap();
    role_delete(&mut c, ADMIN, id, T).unwrap();
}

#[test]
fn password_expiry_forces_change_on_login() {
    let mut c = setup();
    let (_, pwd) = mk(&mut c, "op4", "operator");
    let ok = login(
        &mut c,
        &LoginReq {
            username: "op4",
            password: &pwd,
            window_kind: "admin",
        },
        T,
    )
    .unwrap();
    change_password(&mut c, &ok.token, &pwd, "NewPassw0rd9", T).unwrap();
    c.execute("INSERT OR REPLACE INTO setting(key,value,updated_by,updated_at) VALUES ('security.pwd_expire_days','30','t',1)", []).unwrap();
    let ok = login(
        &mut c,
        &LoginReq {
            username: "op4",
            password: "NewPassw0rd9",
            window_kind: "admin",
        },
        T + 29 * 86_400_000,
    )
    .unwrap();
    assert!(!ok.ctx.user.must_change_pwd);
    let ok = login(
        &mut c,
        &LoginReq {
            username: "op4",
            password: "NewPassw0rd9",
            window_kind: "admin",
        },
        T + 31 * 86_400_000,
    )
    .unwrap();
    assert!(ok.ctx.user.must_change_pwd);
}
