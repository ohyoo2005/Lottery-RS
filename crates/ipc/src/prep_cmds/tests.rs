use super::*;
use lottery_core::xlsx::{write_table, TEMPLATE_HEADERS};
use lottery_repo::auth::{bootstrap_admin, change_password, create_user, login, LoginReq};
use lottery_repo::open_in_memory_migrated;
use serde_json::json;

const T: i64 = 5_000_000;

struct Fx {
    s: AppState,
    admin: String,
    op: String,
    aud: String,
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
    let s = AppState::new(c);
    *s.master_key.lock().unwrap() = Some([9u8; 32]);
    Fx { s, admin, op, aud }
}

fn v<T: Serialize>(r: ApiResponse<T>) -> Value {
    serde_json::to_value(r).unwrap()
}

fn ok<T: Serialize>(r: ApiResponse<T>) -> Value {
    let j = v(r);
    assert_eq!(j["ok"], true, "{j}");
    j["data"].clone()
}

fn code<T: Serialize>(r: ApiResponse<T>) -> String {
    let j = v(r);
    assert_eq!(j["ok"], false, "{j}");
    j["code"].as_str().unwrap().to_string()
}

fn sheet(rows: &[[&str; 6]]) -> String {
    let data: Vec<Vec<String>> = rows
        .iter()
        .map(|r| r.iter().map(|s| s.to_string()).collect())
        .collect();
    BASE64.encode(&write_table("名单", &TEMPLATE_HEADERS, &data, None).unwrap())
}

fn preq(no: &str, name: &str) -> UpsertReq {
    serde_json::from_value(json!({"staffNo": no, "name": name})).unwrap()
}

#[test]
fn auditor_cannot_touch_any_preparation_command() {
    let f = fx();
    let a = &f.aud;
    assert_eq!(
        code(participant_page(&f.s, a, Filter::default(), 1, 10, T)),
        "E1003"
    );
    assert_eq!(
        code(participant_upsert(&f.s, a, preq("E1", "x"), T)),
        "E1003"
    );
    assert_eq!(code(prize_page(&f.s, a, None, None, 1, 10, T)), "E1003");
    assert_eq!(code(activity_page(&f.s, a, None, None, 1, 10, T)), "E1003");
    assert_eq!(
        code(setting_set(
            &f.s,
            a,
            "appearance.theme".into(),
            json!("dark"),
            T
        )),
        "E1003"
    );
    assert_eq!(
        code(dict_upsert(
            &f.s,
            a,
            serde_json::from_value(json!({"dtype":"x","code":"1","name":"n"})).unwrap(),
            T
        )),
        "E1003"
    );
    assert_eq!(code(sw_page(&f.s, a, None, None, 1, 10, T)), "E1003");
    assert_eq!(code(help_delete(&f.s, a, 1, T)), "E1003");
    assert_eq!(code(prize_rule_list(&f.s, a, None, None, T)), "E1003");
    // 登录态即可读：设置、字典、帮助
    assert!(ok(setting_get(&f.s, a, Some("display".into()), T)).is_object());
    assert!(!ok(dict_list(&f.s, a, Some("ptype".into()), T))
        .as_array()
        .unwrap()
        .is_empty());
    assert!(!ok(help_page(&f.s, a, None, None, T))
        .as_array()
        .unwrap()
        .is_empty());
}

#[test]
fn invalid_token_and_forced_password_change_are_gated() {
    let f = fx();
    assert_eq!(
        code(participant_page(&f.s, "bad", Filter::default(), 1, 10, T)),
        "E1002"
    );
    let mut c = f.s.db.lock().unwrap();
    create_user(&c, "newbie", "新人", "Passw0rd123", "operator", true, T).unwrap();
    let t = tok(&mut c, "newbie", "Passw0rd123");
    drop(c);
    assert_eq!(
        code(participant_page(&f.s, &t, Filter::default(), 1, 10, T)),
        "E2005"
    );
    assert_eq!(
        code(setting_set(
            &f.s,
            &t,
            "appearance.theme".into(),
            json!("dark"),
            T
        )),
        "E2005"
    );
}

#[test]
fn operator_runs_the_whole_preparation_flow() {
    let f = fx();
    let (s, op) = (&f.s, &f.op);
    // 名单：导入 → 分页
    let rep = ok(participant_import(
        s,
        op,
        sheet(&[
            ["E1", "张三", "研发部", "13800138000", "", ""],
            ["E2", "李四", "", "", "", ""],
        ]),
        Default::default(),
        T,
    ));
    assert_eq!(rep["inserted"], 2);
    let page = ok(participant_page(s, op, Filter::default(), 1, 10, T));
    assert_eq!(page["total"], 2);
    // 响应里没有手机号明文/密文字段
    let txt = page.to_string();
    assert!(
        !txt.contains("13800138000") && !txt.contains("phoneEnc") && txt.contains("138****8000")
    );
    // 奖项 → 活动 → 绑定 → 名单池 → 激活
    let pid = ok(prize_upsert(
        s,
        op,
        serde_json::from_value(json!({"name":"一等奖","level":1})).unwrap(),
        T,
    ))
    .as_i64()
    .unwrap();
    let aid = ok(activity_upsert(
        s,
        op,
        serde_json::from_value(json!({"name":"年会"})).unwrap(),
        T,
    ))
    .as_i64()
    .unwrap();
    ok(activity_prize_bind(
        s,
        op,
        serde_json::from_value(json!({"activityId":aid,"prizeId":pid,"totalQty":2})).unwrap(),
        T,
    ));
    assert_eq!(ok(activity_pool_add(s, op, aid, None, T)), 2);
    let st = ok(activity_set_status(s, op, aid, "activate".into(), T));
    assert_eq!(
        (st["status"].as_i64(), st["poolEmpty"].as_bool()),
        (Some(1), Some(false))
    );
    let d = ok(activity_get(s, op, aid, T));
    assert_eq!(
        (
            d["memberCount"].as_i64(),
            d["prizes"][0]["remainingQty"].as_i64()
        ),
        (Some(2), Some(2))
    );
    // 设置
    ok(setting_set(
        s,
        &f.admin,
        "appearance.theme".into(),
        json!("dark"),
        T,
    ));
    assert_eq!(
        ok(setting_get(s, op, Some("appearance".into()), T))["appearance.theme"],
        "dark"
    );
}

#[test]
fn fixed_rules_need_dedicated_permission_ban_rules_do_not() {
    let f = fx();
    let (s, op, ad) = (&f.s, &f.op, &f.admin);
    ok(participant_import(
        s,
        ad,
        sheet(&[["E1", "张三", "", "", "", ""]]),
        Default::default(),
        T,
    ));
    let pid = ok(prize_upsert(
        s,
        ad,
        serde_json::from_value(json!({"name":"一等奖"})).unwrap(),
        T,
    ))
    .as_i64()
    .unwrap();
    let aid = ok(activity_upsert(
        s,
        ad,
        serde_json::from_value(json!({"name":"年会"})).unwrap(),
        T,
    ))
    .as_i64()
    .unwrap();
    ok(activity_prize_bind(
        s,
        ad,
        serde_json::from_value(json!({"activityId":aid,"prizeId":pid,"totalQty":2})).unwrap(),
        T,
    ));
    ok(activity_pool_add(s, ad, aid, None, T));
    let fixed: SetReq = serde_json::from_value(json!({"activityId":aid,"prizeId":pid,"participantIds":[1],"ruleType":1,"reason":"特别贡献"})).unwrap();
    let ban: SetReq = serde_json::from_value(
        json!({"activityId":aid,"prizeId":pid,"participantIds":[1],"ruleType":2}),
    )
    .unwrap();
    // operator 默认无内定权限（PV-02），但可设禁奖
    assert_eq!(code(prize_rule_set(s, op, fixed.clone(), T)), "E1003");
    ok(prize_rule_set(s, op, ban.clone(), T));
    let list = ok(prize_rule_list(s, op, Some(aid), None, T));
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(code(prize_rule_list(s, op, Some(aid), Some(1), T)), "E1003");
    // 管理员：先移除禁奖再内定；列表可见两类
    ok(prize_rule_remove(s, ad, 2, vec![1], "".into(), T));
    ok(prize_rule_set(s, ad, fixed, T));
    assert_eq!(
        ok(prize_rule_list(s, ad, Some(aid), None, T))
            .as_array()
            .unwrap()
            .len(),
        1
    );
    // operator 看不到内定条目（未授权类型不返回），即便不指定类型
    assert!(ok(prize_rule_list(s, op, Some(aid), None, T))
        .as_array()
        .unwrap()
        .is_empty());
    // 互斥：已内定的人不能再被禁奖
    assert_eq!(code(prize_rule_set(s, op, ban, T)), "E1005");
}

#[test]
fn plain_phone_export_needs_second_permission() {
    let f = fx();
    let (s, op, ad) = (&f.s, &f.op, &f.admin);
    ok(participant_import(
        s,
        ad,
        sheet(&[["E1", "张三", "", "13800138000", "", ""]]),
        Default::default(),
        T,
    ));
    // operator 有 participant:export 但没有 export:plain_phone
    assert_eq!(
        code(participant_export(s, op, Filter::default(), true, true, T)),
        "E1003"
    );
    let masked = ok(participant_export(s, op, Filter::default(), true, false, T));
    assert!(masked["dataBase64"].as_str().unwrap().len() > 100);
    let plain = ok(participant_export(s, ad, Filter::default(), true, true, T));
    assert_eq!(plain["mime"], XLSX_MIME);
}

#[test]
fn missing_master_key_blocks_phone_writes_with_e5003() {
    let f = fx();
    *f.s.master_key.lock().unwrap() = None;
    assert_eq!(
        code(participant_import(
            &f.s,
            &f.op,
            sheet(&[["E1", "x", "", "13800138000", "", ""]]),
            Default::default(),
            T
        )),
        "E5003"
    );
    ok(participant_import(
        &f.s,
        &f.op,
        sheet(&[["E1", "x", "", "", "", ""]]),
        Default::default(),
        T,
    ));
}

#[test]
fn bad_base64_and_bad_action_are_rejected_cleanly() {
    let f = fx();
    assert_eq!(
        code(participant_import(
            &f.s,
            &f.op,
            "!!!not-base64".into(),
            Default::default(),
            T
        )),
        "E1001"
    );
    assert_eq!(
        code(participant_import(
            &f.s,
            &f.op,
            BASE64.encode(b"hello"),
            Default::default(),
            T
        )),
        "E3005"
    );
    assert_eq!(
        code(activity_set_status(&f.s, &f.op, 1, "explode".into(), T)),
        "E1001"
    );
    // 归档需要 activity:archive（operator 默认拥有全部非敏感权限，管理员当然有）
    assert!(has_permission(
        &["activity:archive"],
        Action::Archive.permission()
    ));
}

#[test]
fn template_and_photo_roundtrip_through_base64() {
    let f = fx();
    let t = ok(participant_template(&f.s, &f.op, T));
    assert!(t["dataBase64"].as_str().unwrap().len() > 100);
    ok(participant_import(
        &f.s,
        &f.op,
        sheet(&[["E1", "x", "", "", "", ""]]),
        Default::default(),
        T,
    ));
    let jpg = BASE64.encode(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 0xFF, 0xD9]);
    ok(participant_photo_set(&f.s, &f.op, 1, jpg.clone(), T));
    let img = ok(participant_photo_get(&f.s, &f.op, 1, T));
    assert_eq!(
        (img["mime"].as_str(), img["dataBase64"].as_str()),
        (Some("image/jpeg"), Some(jpg.as_str()))
    );
    assert_eq!(
        code(participant_photo_set(
            &f.s,
            &f.op,
            1,
            BASE64.encode(b"GIF89a"),
            T
        )),
        "E3006"
    );
}

#[test]
fn sensitive_words_help_dict_commands() {
    let f = fx();
    let (s, ad) = (&f.s, &f.admin);
    assert_eq!(ok(sw_import(s, ad, "甲\n乙".into(), 3, T))["inserted"], 2);
    assert_eq!(ok(sw_page(s, ad, None, None, 1, 10, T))["total"], 2);
    let id = ok(help_upsert(
        s,
        ad,
        serde_json::from_value(
            json!({"category":"c","title":"t","content":"<script>x</script><p>ok</p>"}),
        )
        .unwrap(),
        T,
    ))
    .as_i64()
    .unwrap();
    let h = ok(help_page(s, &f.aud, Some("c".into()), None, T));
    assert!(!h[0]["content"].as_str().unwrap().contains("script"));
    ok(help_delete(s, ad, id, T));
    let d = ok(dict_upsert(
        s,
        ad,
        serde_json::from_value(json!({"dtype":"level","code":"1","name":"一级"})).unwrap(),
        T,
    ));
    assert!(d.as_i64().is_some());
}

#[test]
fn audit_chain_stays_valid_after_a_busy_session() {
    let f = fx();
    ok(participant_import(
        &f.s,
        &f.admin,
        sheet(&[["E1", "x", "", "13800138000", "", ""]]),
        Default::default(),
        T,
    ));
    ok(setting_set(
        &f.s,
        &f.admin,
        "display.music_volume".into(),
        json!(30),
        T,
    ));
    ok(participant_soft_delete(&f.s, &f.admin, vec![1], T));
    let c = f.s.db.lock().unwrap();
    assert!(lottery_repo::audit::verify_all(&c).unwrap().ok());
}

#[test]
fn operator_can_toggle_stage_view_without_setting_permission() {
    let f = fx();
    ok(crate::media_cmds::stage_view_set(
        &f.s, &f.op, false, false, T,
    ));
    let a = ok(crate::media_cmds::stage_assets_get(&f.s));
    assert_eq!(a["showRoundInfo"], serde_json::json!(false));
    assert_eq!(a["showRemaining"], serde_json::json!(false));
    assert_eq!(
        code(crate::media_cmds::stage_view_set(
            &f.s, "bad", true, true, T
        )),
        "E1002"
    );
}
