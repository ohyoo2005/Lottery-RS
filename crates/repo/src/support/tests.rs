use super::*;
use crate::testutil::*;

#[test]
fn defaults_are_seeded_idempotently() {
    let c = db();
    let d = dict_list(&c, Some("ptype")).unwrap();
    assert_eq!(
        d.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(),
        ["员工", "嘉宾"]
    );
    crate::seed_defaults::ensure_defaults(&c, 5).unwrap();
    assert_eq!(dict_list(&c, Some("ptype")).unwrap().len(), 2);
    let help = help_list(&c, None, None).unwrap();
    assert!(help.len() >= 5 && help.iter().all(|h| !h.content.contains("<script")));
    crate::seed_defaults::ensure_defaults(&c, 6).unwrap();
    assert_eq!(help_list(&c, None, None).unwrap().len(), help.len());
}

fn item(dtype: &str, code: &str, name: &str) -> DictItem {
    DictItem {
        id: None,
        dtype: dtype.into(),
        code: code.into(),
        name: name.into(),
        sort_order: 0,
        is_enabled: true,
    }
}

#[test]
fn dict_crud_validation_and_in_use_protection() {
    let mut c = db();
    let id = dict_upsert(&mut c, WHO, &item("dept_level", "a", "一级"), 1).unwrap();
    assert_eq!(
        dict_upsert(&mut c, WHO, &item("dept_level", "a", "重复"), 2)
            .unwrap_err()
            .code,
        ErrorCode::StateConflict
    );
    assert!(dict_upsert(&mut c, WHO, &item("Bad Type", "a", "x"), 2).is_err());
    assert!(dict_upsert(&mut c, WHO, &item("t", "", "x"), 2).is_err());
    let mut u = item("dept_level", "a", "改名");
    u.id = Some(id);
    dict_upsert(&mut c, WHO, &u, 3).unwrap();
    assert_eq!(dict_list(&c, Some("dept_level")).unwrap()[0].name, "改名");
    dict_delete(&mut c, WHO, id, 4).unwrap();
    assert_eq!(
        dict_delete(&mut c, WHO, id, 5).unwrap_err().code,
        ErrorCode::NotFound
    );
    // 正在使用的人员类型不可删
    person(&mut c, "E1", "张三");
    let ptype0 = dict_list(&c, Some("ptype"))
        .unwrap()
        .into_iter()
        .find(|d| d.code == "0")
        .unwrap();
    assert_eq!(
        dict_delete(&mut c, WHO, ptype0.id.unwrap(), 6)
            .unwrap_err()
            .code,
        ErrorCode::StateConflict
    );
    assert_eq!(audit_count(&c, "DICT_UPDATE"), 3);
}

#[test]
fn sensitive_words_crud_import_and_audit_does_not_store_the_word() {
    let mut c = db();
    let id = sw_upsert(
        &mut c,
        WHO,
        &SensitiveWord {
            id: None,
            word: " 禁词甲 ".into(),
            category: 3,
            is_enabled: true,
        },
        1,
    )
    .unwrap();
    assert_eq!(
        sw_upsert(
            &mut c,
            WHO,
            &SensitiveWord {
                id: None,
                word: "禁词甲".into(),
                category: 3,
                is_enabled: true
            },
            2
        )
        .unwrap_err()
        .code,
        ErrorCode::StateConflict
    );
    assert!(sw_upsert(
        &mut c,
        WHO,
        &SensitiveWord {
            id: None,
            word: "x".into(),
            category: 9,
            is_enabled: true
        },
        2
    )
    .is_err());
    let rep = sw_import(&mut c, WHO, "禁词甲\n禁词乙\n\n  禁词丙  \n", 2, 3).unwrap();
    assert_eq!((rep.inserted, rep.skipped, rep.invalid), (2, 1, 0));
    let rep = sw_import(&mut c, WHO, &format!("{}\nok", "长".repeat(31)), 0, 4).unwrap();
    assert_eq!((rep.inserted, rep.invalid), (1, 1));
    assert_eq!(sw_page(&c, Some("禁词"), None, PG).unwrap().total, 3);
    assert_eq!(sw_page(&c, None, Some(2), PG).unwrap().total, 2);
    sw_delete(&mut c, WHO, id, 5).unwrap();
    assert_eq!(enabled_words(&c).unwrap().len(), 3);
    let all: String = c
        .prepare("SELECT group_concat(detail) FROM audit_log")
        .unwrap()
        .query_row([], |r| r.get(0))
        .unwrap();
    assert!(!all.contains("禁词"), "审计不记录敏感词本身");
}

#[test]
fn help_content_is_sanitized_on_save() {
    let mut c = db();
    let id = help_upsert(
        &mut c,
        WHO,
        &HelpArticle {
            id: None,
            category: "测试".into(),
            title: "标题".into(),
            content: r#"<p onclick="x()">正文</p><script>alert(1)</script>"#.into(),
            sort_order: 99,
            updated_at: 0,
        },
        1,
    )
    .unwrap();
    let a = help_list(&c, Some("测试"), None).unwrap().remove(0);
    assert_eq!(a.id, Some(id));
    assert!(
        a.content.contains("正文")
            && !a.content.contains("script")
            && !a.content.contains("onclick")
    );
    let mut u = a.clone();
    u.title = "新标题".into();
    help_upsert(&mut c, WHO, &u, 2).unwrap();
    assert_eq!(help_list(&c, None, Some("新标题")).unwrap().len(), 1);
    assert!(help_upsert(
        &mut c,
        WHO,
        &HelpArticle {
            title: " ".into(),
            ..a.clone()
        },
        3
    )
    .is_err());
    help_delete(&mut c, WHO, id, 4).unwrap();
    assert_eq!(
        help_delete(&mut c, WHO, id, 5).unwrap_err().code,
        ErrorCode::NotFound
    );
}
