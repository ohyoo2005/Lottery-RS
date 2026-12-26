use super::*;
use crate::testutil::*;
use lottery_core::xlsx::write_table;

fn req(no: &str, name: &str) -> UpsertReq {
    UpsertReq {
        id: None,
        staff_no: no.into(),
        name: name.into(),
        department: "研发部".into(),
        ptype: 0,
        phone: None,
        weight: 1,
        tags: vec![],
        status: 0,
    }
}

fn sheet(rows: &[[&str; 6]]) -> Vec<u8> {
    let data: Vec<Vec<String>> = rows
        .iter()
        .map(|r| r.iter().map(|s| s.to_string()).collect())
        .collect();
    write_table("名单", &TEMPLATE_HEADERS, &data, None).unwrap()
}

#[test]
fn create_update_and_unique_staff_no() {
    let mut c = db();
    let id = upsert(&mut c, WHO, Some(&KEY), &req("E1", "张三"), 1).unwrap();
    let mut u = req("E1", "张三丰");
    u.id = Some(id);
    upsert(&mut c, WHO, Some(&KEY), &u, 2).unwrap();
    assert_eq!(get(&c, id).unwrap().name, "张三丰");
    // 另一个人用同一工号 → E3003
    let e = upsert(&mut c, WHO, Some(&KEY), &req("E1", "李四"), 3).unwrap_err();
    assert_eq!(e.code, ErrorCode::DuplicateStaffNo);
    // 不存在的 id
    let mut ghost = req("E9", "x");
    ghost.id = Some(999);
    assert_eq!(
        upsert(&mut c, WHO, Some(&KEY), &ghost, 4).unwrap_err().code,
        ErrorCode::NotFound
    );
    assert_eq!(audit_count(&c, "PARTICIPANT_CREATE"), 1);
    assert_eq!(audit_count(&c, "PARTICIPANT_UPDATE"), 1);
}

#[test]
fn recycle_bin_staff_no_gives_specific_hint() {
    let mut c = db();
    let id = person(&mut c, "E1", "张三");
    soft_delete(&mut c, WHO, &[id], 5).unwrap();
    let e = upsert(&mut c, WHO, Some(&KEY), &req("E1", "新人"), 6).unwrap_err();
    assert_eq!(e.code, ErrorCode::DuplicateStaffNo);
    assert!(e.msg.contains("回收站"));
}

#[test]
fn phone_is_encrypted_at_rest_masked_in_views_and_keep_clear_semantics() {
    let mut c = db();
    let mut r = req("E1", "张三");
    r.phone = Some("138 0013 8000".into());
    let id = upsert(&mut c, WHO, Some(&KEY), &r, 1).unwrap();
    let (enc, mask): (Vec<u8>, String) = c
        .query_row(
            "SELECT phone_enc, phone_mask FROM participant WHERE id=?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert!(
        !enc.windows(11).any(|w| w == b"13800138000"),
        "密文里不得出现明文"
    );
    assert_eq!(mask, "138****8000");
    assert_eq!(decrypt_phone(&KEY, &enc).unwrap(), "13800138000");
    assert_eq!(
        get(&c, id).unwrap().phone_mask.as_deref(),
        Some("138****8000")
    );
    // 审计里不得出现手机号
    let all: String = c
        .prepare("SELECT group_concat(detail) FROM audit_log")
        .unwrap()
        .query_row([], |r| r.get(0))
        .unwrap();
    assert!(!all.contains("13800138000") && !all.contains("138****8000"));
    // None=保持
    let mut keep = req("E1", "张三");
    keep.id = Some(id);
    upsert(&mut c, WHO, Some(&KEY), &keep, 2).unwrap();
    assert!(get(&c, id).unwrap().phone_mask.is_some());
    // Some("")=清空
    keep.phone = Some("".into());
    upsert(&mut c, WHO, Some(&KEY), &keep, 3).unwrap();
    assert!(get(&c, id).unwrap().phone_mask.is_none());
}

#[test]
fn phone_without_master_key_is_e5003_and_bad_phone_is_e1001() {
    let mut c = db();
    let mut r = req("E1", "张三");
    r.phone = Some("13800138000".into());
    assert_eq!(
        upsert(&mut c, WHO, None, &r, 1).unwrap_err().code,
        ErrorCode::KeyUnavailable
    );
    r.phone = Some("123".into());
    assert_eq!(
        upsert(&mut c, WHO, Some(&KEY), &r, 1).unwrap_err().code,
        ErrorCode::InvalidParam
    );
    // 失败不留半条数据
    assert_eq!(page(&c, &Filter::default(), PG).unwrap().total, 0);
}

#[test]
fn sensitive_words_block_save_and_import() {
    let mut c = db();
    c.execute(
        "INSERT INTO sensitive_word(word, category, is_enabled) VALUES ('违禁',3,1)",
        [],
    )
    .unwrap();
    let e = upsert(&mut c, WHO, Some(&KEY), &req("E1", "违 禁人员"), 1).unwrap_err();
    assert_eq!(e.code, ErrorCode::InvalidParam);
    assert!(e.msg.contains("敏感词"));
    let rep = import(
        &mut c,
        WHO,
        Some(&KEY),
        &sheet(&[
            ["E2", "违禁者", "", "", "", ""],
            ["E3", "正常", "", "", "", ""],
        ]),
        &ImportOptions::default(),
        2,
    )
    .unwrap();
    assert_eq!((rep.inserted, rep.error_count), (1, 1));
    assert!(rep.error_rows[0].reason.contains("敏感词"));
    // 停用后不再拦截
    c.execute("UPDATE sensitive_word SET is_enabled=0", [])
        .unwrap();
    upsert(&mut c, WHO, Some(&KEY), &req("E1", "违禁人员"), 3).unwrap();
}

#[test]
fn page_filters_hide_recycle_bin_and_escape_wildcards() {
    let mut c = db();
    let a = person(&mut c, "E1", "张三");
    person(&mut c, "E2", "100%好人");
    person(&mut c, "E3", "李四");
    soft_delete(&mut c, WHO, &[a], 5).unwrap();
    assert_eq!(page(&c, &Filter::default(), PG).unwrap().total, 2);
    let bin = page(
        &c,
        &Filter {
            status: Some(2),
            ..Default::default()
        },
        PG,
    )
    .unwrap();
    assert_eq!(bin.total, 1);
    // % 按字面匹配，而不是通配
    let k = |s: &str| {
        page(
            &c,
            &Filter {
                keyword: Some(s.into()),
                ..Default::default()
            },
            PG,
        )
        .unwrap()
        .total
    };
    assert_eq!(k("%"), 1);
    assert_eq!(k("_"), 0);
    assert_eq!(k("E3"), 1);
    // 分页
    let p = page(&c, &Filter::default(), PageReq { page: 2, size: 1 }).unwrap();
    assert_eq!((p.total, p.items.len()), (2, 1));
}

#[test]
fn soft_delete_restore_purge_flow_and_guards() {
    let mut c = db();
    let a = person(&mut c, "E1", "张三");
    assert_eq!(soft_delete(&mut c, WHO, &[a], 5).unwrap(), 1);
    assert_eq!(
        soft_delete(&mut c, WHO, &[a], 6).unwrap(),
        0,
        "重复删除幂等"
    );
    assert_eq!(restore(&mut c, WHO, &[a], 7).unwrap(), 1);
    // 未在回收站不能 purge
    assert_eq!(
        purge(&mut c, WHO, &[a], "DELETE", "清理", 8)
            .unwrap_err()
            .code,
        ErrorCode::StateConflict
    );
    soft_delete(&mut c, WHO, &[a], 9).unwrap();
    // 确认文本 / 理由
    assert_eq!(
        purge(&mut c, WHO, &[a], "delete", "x", 10)
            .unwrap_err()
            .code,
        ErrorCode::ConfirmMismatch
    );
    assert_eq!(
        purge(&mut c, WHO, &[a], "DELETE", "  ", 10)
            .unwrap_err()
            .code,
        ErrorCode::InvalidParam
    );
    assert_eq!(purge(&mut c, WHO, &[a], "DELETE", "误导入", 11).unwrap(), 1);
    assert!(get(&c, a).is_err());
    assert_eq!(audit_count(&c, "PARTICIPANT_PURGE"), 1);
    assert!(crate::audit::verify_all(&c).unwrap().ok());
}

#[test]
fn purge_is_blocked_for_people_with_rules_and_pool_rows_are_cleaned() {
    let mut c = db();
    let (act, pz, _) = activity_with_prize(&mut c, 3);
    let a = person(&mut c, "E1", "张三");
    let b = person(&mut c, "E2", "李四");
    crate::rule::set(
        &mut c,
        WHO,
        &crate::rule::SetReq {
            activity_id: Some(act),
            prize_id: pz,
            participant_ids: vec![a],
            rule_type: 2,
            reason: "".into(),
        },
        1,
    )
    .unwrap();
    crate::activity::pool_add(&mut c, WHO, act, Some(&[b]), 2).unwrap();
    soft_delete(&mut c, WHO, &[a, b], 3).unwrap();
    let e = purge(&mut c, WHO, &[a], "DELETE", "x", 4).unwrap_err();
    assert_eq!(e.code, ErrorCode::StateConflict);
    assert_eq!(
        purge(&mut c, WHO, &[b], "DELETE", "x", 5).unwrap(),
        1,
        "池成员可清除并同步移出池"
    );
    let n: i64 = c
        .query_row("SELECT COUNT(*) FROM activity_member", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 0);
}

#[test]
fn sort_persists_order() {
    let mut c = db();
    let (a, b, d) = (
        person(&mut c, "E1", "a"),
        person(&mut c, "E2", "b"),
        person(&mut c, "E3", "c"),
    );
    sort(&mut c, &[d, a, b]).unwrap();
    let names: Vec<_> = page(&c, &Filter::default(), PG)
        .unwrap()
        .items
        .into_iter()
        .map(|p| p.name)
        .collect();
    assert_eq!(names, ["c", "a", "b"]);
}

/// 分页下拖动只重排传入的几行，其余人员的位置不变。
#[test]
fn sort_keeps_other_rows_in_place() {
    let mut c = db();
    let ids: Vec<i64> = (1..=5)
        .map(|i| person(&mut c, &format!("E{i}"), &format!("p{i}")))
        .collect();
    sort(&mut c, &[ids[3], ids[2]]).unwrap();
    let names: Vec<_> = page(&c, &Filter::default(), PG)
        .unwrap()
        .items
        .into_iter()
        .map(|p| p.name)
        .collect();
    assert_eq!(names, ["p1", "p2", "p4", "p3", "p5"]);
}

#[test]
fn photo_roundtrip_and_validation() {
    let mut c = db();
    let id = person(&mut c, "E1", "张三");
    let mut jpg = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 0];
    jpg.extend([0xFF, 0xD9]);
    photo_set(&mut c, WHO, id, &jpg, 5).unwrap();
    let (mime, bytes) = photo_get(&c, id).unwrap().unwrap();
    assert_eq!((mime, bytes), ("image/jpeg", jpg));
    assert!(get(&c, id).unwrap().has_photo);
    assert_eq!(
        photo_set(&mut c, WHO, id, b"GIF89a", 6).unwrap_err().code,
        ErrorCode::PhotoInvalid
    );
    assert_eq!(
        photo_set(&mut c, WHO, 999, &[0xFF, 0xD8, 0xFF, 0xFF, 0xD9], 6)
            .unwrap_err()
            .code,
        ErrorCode::NotFound
    );
}

#[test]
fn import_inserts_errors_and_returns_error_file_with_masked_phone() {
    let mut c = db();
    let b = sheet(&[
        ["E1", "张三", "研发部", "13800138000", "3", "骨干"],
        ["E2", "", "", "", "", ""],
        ["E3", "王五", "", "12345", "", ""],
        ["E4", "赵六", "", "13900139000", "99", ""],
    ]);
    let rep = import(&mut c, WHO, Some(&KEY), &b, &ImportOptions::default(), 10).unwrap();
    assert_eq!((rep.inserted, rep.updated, rep.error_count), (1, 0, 3));
    assert_eq!(
        rep.error_rows.iter().map(|e| e.line).collect::<Vec<_>>(),
        [3, 4, 5]
    );
    // 错误文件可再解析为 xlsx，且不含手机号明文
    let raw = BASE64.decode(rep.err_file.unwrap().as_bytes()).unwrap();
    let s = String::from_utf8_lossy(&raw);
    assert!(!s.contains("13900139000"));
    let v = get(&c, 1).unwrap();
    assert_eq!(
        (v.staff_no.as_str(), v.weight, v.tags.clone()),
        ("E1", 3, vec!["骨干".to_string()])
    );
    assert_eq!(v.phone_mask.as_deref(), Some("138****8000"));
    assert_eq!(audit_count(&c, "PARTICIPANT_IMPORT"), 1);
}

#[test]
fn import_conflict_modes() {
    let mut c = db();
    person(&mut c, "E1", "旧名");
    let b = sheet(&[
        ["E1", "新名", "新部", "", "2", ""],
        ["E1", "重复行", "", "", "", ""],
        ["E2", "李四", "", "", "", ""],
    ]);
    // 默认：库内冲突与文件内重复都是错误行
    let r1 = import(&mut c, WHO, Some(&KEY), &b, &ImportOptions::default(), 1).unwrap();
    assert_eq!((r1.inserted, r1.updated, r1.error_count), (1, 0, 2));
    assert!(r1.error_rows.iter().any(|e| e.reason.contains("覆盖更新")));
    assert!(r1.error_rows.iter().any(|e| e.reason.contains("第 2 行")));
    // 覆盖更新 + 文件内去重
    let r2 = import(
        &mut c,
        WHO,
        Some(&KEY),
        &b,
        &ImportOptions {
            dedupe: true,
            update_on_conflict: true,
        },
        2,
    )
    .unwrap();
    assert_eq!(
        (r2.inserted, r2.updated, r2.skipped, r2.error_count),
        (0, 2, 1, 0)
    );
    assert!(r2.err_file.is_none());
    let p = page(
        &c,
        &Filter {
            keyword: Some("E1".into()),
            ..Default::default()
        },
        PG,
    )
    .unwrap();
    assert_eq!(
        (
            p.items[0].name.as_str(),
            p.items[0].department.as_str(),
            p.items[0].weight
        ),
        ("新名", "新部", 2)
    );
}

#[test]
fn import_update_keeps_existing_phone_when_file_has_none_and_banned_status() {
    let mut c = db();
    let mut r = req("E1", "张三");
    r.phone = Some("13800138000".into());
    r.status = 1;
    let id = upsert(&mut c, WHO, Some(&KEY), &r, 1).unwrap();
    import(
        &mut c,
        WHO,
        Some(&KEY),
        &sheet(&[["E1", "张三三", "", "", "", ""]]),
        &ImportOptions {
            dedupe: false,
            update_on_conflict: true,
        },
        2,
    )
    .unwrap();
    let v = get(&c, id).unwrap();
    assert_eq!((v.name.as_str(), v.status), ("张三三", 1));
    assert_eq!(v.phone_mask.as_deref(), Some("138****8000"));
}

#[test]
fn import_into_recycle_bin_staff_no_is_an_error_row() {
    let mut c = db();
    let id = person(&mut c, "E1", "张三");
    soft_delete(&mut c, WHO, &[id], 2).unwrap();
    let rep = import(
        &mut c,
        WHO,
        Some(&KEY),
        &sheet(&[["E1", "张三", "", "", "", ""]]),
        &ImportOptions {
            dedupe: false,
            update_on_conflict: true,
        },
        3,
    )
    .unwrap();
    assert_eq!(rep.error_count, 1);
    assert!(rep.error_rows[0].reason.contains("回收站"));
}

#[test]
fn import_with_phones_needs_master_key_and_bad_files_are_rejected_without_writes() {
    let mut c = db();
    let b = sheet(&[["E1", "张三", "", "13800138000", "", ""]]);
    assert_eq!(
        import(&mut c, WHO, None, &b, &ImportOptions::default(), 1)
            .unwrap_err()
            .code,
        ErrorCode::KeyUnavailable
    );
    // 无手机号则无需密钥
    assert!(import(
        &mut c,
        WHO,
        None,
        &sheet(&[["E1", "张三", "", "", "", ""]]),
        &ImportOptions::default(),
        1
    )
    .is_ok());
    assert_eq!(
        import(
            &mut c,
            WHO,
            Some(&KEY),
            b"not xlsx",
            &ImportOptions::default(),
            1
        )
        .unwrap_err()
        .code,
        ErrorCode::ImportBadFormat
    );
    assert_eq!(audit_count(&c, "PARTICIPANT_IMPORT"), 1);
}

#[test]
fn import_20k_rows_within_budget() {
    let mut c = db();
    let rows: Vec<Vec<String>> = (0..20_000)
        .map(|i| {
            vec![
                format!("E{i:05}"),
                format!("员工{i}"),
                format!("部门{}", i % 30),
                format!("139{:08}", i),
                "".into(),
                "".into(),
            ]
        })
        .collect();
    let bytes = write_table("名单", &TEMPLATE_HEADERS, &rows, None).unwrap();
    let t = std::time::Instant::now();
    let rep = import(
        &mut c,
        WHO,
        Some(&KEY),
        &bytes,
        &ImportOptions::default(),
        1,
    )
    .unwrap();
    let el = t.elapsed();
    assert_eq!((rep.inserted, rep.error_count), (20_000, 0));
    // 设计文档 M2 门禁：2 万行导入达标。debug 构建下给 30s 宽限；release 实测远低于此。
    assert!(el.as_secs() < 30, "导入耗时 {el:?}");
    println!("20k 导入耗时 {el:?}");
}

#[test]
fn template_has_headers_and_parses_as_empty() {
    let t = template().unwrap();
    assert!(parse_roster(&t).unwrap().is_empty());
}

#[test]
fn export_masks_by_default_plain_needs_key_and_is_audited() {
    let mut c = db();
    let mut r = req("E1", "张三");
    r.phone = Some("13800138000".into());
    upsert(&mut c, WHO, Some(&KEY), &r, 1).unwrap();
    let text = |b: &[u8]| -> Vec<Vec<String>> {
        // 借助导入解析器之外的简单方式：重新读 xlsx 第一表
        use calamine::{Reader, Xlsx};
        let mut wb: Xlsx<_> = Xlsx::new(std::io::Cursor::new(b.to_vec())).unwrap();
        let n = wb.sheet_names()[0].clone();
        wb.worksheet_range(&n)
            .unwrap()
            .rows()
            .map(|r| r.iter().map(|c| c.to_string()).collect())
            .collect()
    };
    let masked = export(&mut c, WHO, Some(&KEY), &Filter::default(), true, false, 2).unwrap();
    let m = text(&masked);
    assert_eq!(
        m[0],
        [
            "工号",
            "姓名",
            "部门",
            "类型",
            "手机号",
            "权重",
            "标签",
            "状态"
        ]
    );
    assert_eq!(
        (m[1][3].as_str(), m[1][4].as_str()),
        ("员工", "138****8000")
    );
    // 不含手机号列
    let none = text(&export(&mut c, WHO, Some(&KEY), &Filter::default(), false, false, 3).unwrap());
    assert!(!none[0].contains(&"手机号".to_string()));
    // 明文
    assert_eq!(
        export(&mut c, WHO, None, &Filter::default(), true, true, 4)
            .unwrap_err()
            .code,
        ErrorCode::KeyUnavailable
    );
    let plain = text(&export(&mut c, WHO, Some(&KEY), &Filter::default(), true, true, 5).unwrap());
    assert_eq!(plain[1][4], "13800138000");
    assert_eq!(audit_count(&c, "PARTICIPANT_EXPORT"), 2);
    assert_eq!(audit_count(&c, "PARTICIPANT_EXPORT_PLAIN"), 1);
    // 审计里没有明文手机号
    let all: String = c
        .prepare("SELECT group_concat(detail) FROM audit_log")
        .unwrap()
        .query_row([], |r| r.get(0))
        .unwrap();
    assert!(!all.contains("13800138000"));
}

#[test]
fn export_respects_filter() {
    let mut c = db();
    person(&mut c, "E1", "张三");
    let b = person(&mut c, "E2", "李四");
    soft_delete(&mut c, WHO, &[b], 2).unwrap();
    use calamine::{Reader, Xlsx};
    let bytes = export(&mut c, WHO, Some(&KEY), &Filter::default(), true, false, 3).unwrap();
    let mut wb: Xlsx<_> = Xlsx::new(std::io::Cursor::new(bytes)).unwrap();
    let n = wb.sheet_names()[0].clone();
    assert_eq!(
        wb.worksheet_range(&n).unwrap().height(),
        2,
        "表头 + 1 行（回收站不导出）"
    );
}

/// docs/testdata 里发给用户的导入样例必须与当前校验规则一致。
#[test]
fn shipped_demo_rosters_match_the_validation_rules() {
    let ok = include_bytes!("../../../../docs/testdata/roster-300.xlsx");
    let bad = include_bytes!("../../../../docs/testdata/roster-errors.xlsx");
    let mut c = db();
    let opts = ImportOptions::default();
    let rep = import(&mut c, WHO, Some(&KEY), ok, &opts, 1).unwrap();
    assert_eq!((rep.inserted, rep.error_count), (300, 0));
    let rep = import(&mut c, WHO, Some(&KEY), bad, &opts, 2).unwrap();
    assert_eq!(
        (rep.inserted, rep.error_count),
        (1, 8),
        "{:?}",
        rep.error_rows
    );
}
