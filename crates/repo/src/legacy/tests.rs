use super::*;
use crate::testutil::*;
use lottery_core::crypto::{decrypt_phone, generate_master_key};

const PASS: &str = "old-pass";
const SALT: &[u8] = b"salt-0123456789a";

/// 用与迁移相同的假设格式造旧密文（nonce 固定仅供测试）。
fn old_cipher(phone: &str) -> String {
    use aes_gcm::aead::{Aead, KeyInit};
    use aes_gcm::{Aes256Gcm, Key, Nonce};
    let mut k = [0u8; 32];
    pbkdf2::pbkdf2_hmac::<sha2::Sha256>(PASS.as_bytes(), SALT, 100_000, &mut k);
    let ct = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&k))
        .encrypt(Nonce::from_slice(&[7u8; 12]), phone.as_bytes())
        .unwrap();
    let mut blob = vec![7u8; 12];
    blob.extend(ct);
    BASE64.encode(&blob)
}

fn sample() -> Vec<u8> {
    json!({
      "meta": { "salt": BASE64.encode(SALT) },
      "tables": {
        "prizes": [ {"id": 1, "name": "一等奖", "count": 2, "remaining": 1}, {"id": 2, "name": "二等奖", "count": 3, "remaining": 3} ],
        "participants": [
          {"id": 10, "name": "张三", "employeeId": "E001", "department": "研发", "weight": 3, "tags": ["新人"], "participantType": "internal",
           "phone": old_cipher("13812345678"), "fixedPrizeId": 1, "excludedPrizeIds": [2]},
          {"id": 11, "name": "李四", "employeeId": "E002", "participantType": "external", "isBanned": true, "phone": "!!!坏密文"},
          {"id": 12, "name": "", "employeeId": "E003"}
        ],
        "records": [
          {"prizeId": 1, "prizeName": "一等奖", "employeeId": "E001", "drawTime": 5, "operator": "root", "claimCode": "ABC", "claimed": true, "claimedAt": 9, "claim_operator": "王会计"},
          {"prizeId": 1, "employeeId": "E002", "sysStatus": 1, "claimCode": "ABC"},
          {"prizeId": 99, "employeeId": "E002"}
        ]
      }
    })
    .to_string()
    .into_bytes()
}

#[test]
fn dry_run_changes_nothing_then_commit_migrates_with_reencrypted_phone() {
    let mut c = db();
    let key = generate_master_key().unwrap();
    let rep = migrate_from_v1(
        &mut c,
        WHO,
        Some(&key),
        &sample(),
        Some(PASS),
        &LegacyOpts::default(),
        false,
        50,
    )
    .unwrap();
    assert!(!rep.committed);
    let n: i64 = c
        .query_row("SELECT COUNT(*) FROM participant", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 0, "预检必须回滚");

    let rep = migrate_from_v1(
        &mut c,
        WHO,
        Some(&key),
        &sample(),
        Some(PASS),
        &LegacyOpts::default(),
        true,
        60,
    )
    .unwrap();
    assert!(rep.committed);
    assert_eq!(rep.key_mismatch, vec!["E002".to_string()]);
    let get = |t: &str| rep.counts.iter().find(|x| x.table == t).unwrap().clone();
    assert_eq!(
        (get("participants").new, get("participants").skipped),
        (2, 1)
    );
    assert_eq!((get("records").new, get("records").skipped), (2, 1));

    // 手机号用新主密钥可解，掩码正确
    let (enc, mask): (Vec<u8>, String) = c
        .query_row(
            "SELECT phone_enc, phone_mask FROM participant WHERE staff_no='E001'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(decrypt_phone(&key, &enc).unwrap(), "13812345678");
    assert_eq!(mask, "138****5678");
    // 内定/禁奖规则、禁抽状态
    let rules: i64 = c
        .query_row("SELECT COUNT(*) FROM staff_prize_rule", [], |r| r.get(0))
        .unwrap();
    assert_eq!(rules, 2);
    let st: i64 = c
        .query_row(
            "SELECT status FROM participant WHERE staff_no='E002'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(st, 1);
    // 记录：已领取 + 作废；重复确认码被改写不冲突
    let v: Vec<(i64, String)> = c
        .prepare("SELECT claim_status, claim_code FROM win_record ORDER BY seq")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(|x| x.unwrap())
        .collect();
    assert_eq!(v[0], (1, "ABC".to_string()));
    assert_eq!(v[1].0, 3);
    assert_ne!(v[1].1, "ABC");
    // 名额：count 与 remaining 取大
    let q: i64 = c
        .query_row(
            "SELECT total_qty FROM activity_prize ORDER BY id LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(q, 2);
    // 审计
    let a: i64 = c
        .query_row(
            "SELECT COUNT(*) FROM audit_log WHERE action='MIGRATION_RUN'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(a, 1);
}

#[test]
fn wrong_passphrase_marks_key_mismatch_without_failing() {
    let mut c = db();
    let key = generate_master_key().unwrap();
    let rep = migrate_from_v1(
        &mut c,
        WHO,
        Some(&key),
        &sample(),
        Some("bad"),
        &LegacyOpts::default(),
        true,
        1,
    )
    .unwrap();
    assert!(rep.key_mismatch.contains(&"E001".to_string()));
    let enc: Option<Vec<u8>> = c
        .query_row(
            "SELECT phone_enc FROM participant WHERE staff_no='E001'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(enc.is_none());
}

#[test]
fn garbage_input_is_rejected_and_nothing_written() {
    let mut c = db();
    assert!(migrate_from_v1(
        &mut c,
        WHO,
        None,
        b"not json",
        None,
        &LegacyOpts::default(),
        true,
        1
    )
    .is_err());
    assert!(migrate_from_v1(
        &mut c,
        WHO,
        None,
        b"{}",
        None,
        &LegacyOpts::default(),
        true,
        1
    )
    .is_err());
    let n: i64 = c
        .query_row("SELECT COUNT(*) FROM activity", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 0);
}

#[test]
fn opts_override_salt_and_iterations_and_report_detects_tables() {
    let mut c = db();
    let key = generate_master_key().unwrap();
    // 备份里没有 salt：不给 opts 时留空并告警；给了 opts 就能解密
    let mut v: serde_json::Value = serde_json::from_slice(&sample()).unwrap();
    v["meta"] = json!({});
    v["tables"]["weird"] = json!([1, 2]);
    let bytes = v.to_string().into_bytes();
    let rep = migrate_from_v1(
        &mut c,
        WHO,
        Some(&key),
        &bytes,
        Some(PASS),
        &LegacyOpts::default(),
        false,
        1,
    )
    .unwrap();
    assert!(rep.key_mismatch.contains(&"E001".to_string()));
    assert!(rep.warnings.iter().any(|w| w.contains("盐")));
    assert!(rep
        .detected
        .iter()
        .any(|d| d.contains("weird") && d.contains("未识别")));
    let opts = LegacyOpts {
        salt_b64: Some(BASE64.encode(SALT)),
        iterations: Some(100_000),
    };
    let rep =
        migrate_from_v1(&mut c, WHO, Some(&key), &bytes, Some(PASS), &opts, false, 1).unwrap();
    assert!(!rep.key_mismatch.contains(&"E001".to_string()));
    // 迭代次数不对 → 解不开（用于排查真实备份参数）
    let opts = LegacyOpts {
        salt_b64: Some(BASE64.encode(SALT)),
        iterations: Some(1000),
    };
    let rep =
        migrate_from_v1(&mut c, WHO, Some(&key), &bytes, Some(PASS), &opts, false, 1).unwrap();
    assert!(rep.key_mismatch.contains(&"E001".to_string()));
}

/// docs/testdata 里发给用户的虚构备份必须始终能原样导入。
#[test]
fn shipped_demo_backup_imports_cleanly() {
    let bytes = include_bytes!("../../../../docs/testdata/legacy-v1.4.1-demo.json");
    let mut c = db();
    let key = generate_master_key().unwrap();
    let rep = migrate_from_v1(
        &mut c,
        WHO,
        Some(&key),
        bytes,
        Some("demo-legacy-2026"),
        &LegacyOpts::default(),
        true,
        70,
    )
    .unwrap();
    assert!(rep.key_mismatch.is_empty(), "{:?}", rep.key_mismatch);
    assert!(rep.warnings.is_empty(), "{:?}", rep.warnings);
    let get = |t: &str| rep.counts.iter().find(|x| x.table == t).unwrap().new;
    assert_eq!(
        (get("prizes"), get("participants"), get("records")),
        (4, 200, 3)
    );
    let enc: Vec<u8> = c
        .query_row(
            "SELECT phone_enc FROM participant WHERE staff_no='T0005'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(decrypt_phone(&key, &enc).unwrap(), "13800000005");
}
