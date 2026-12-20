//! 主密钥编排（设计文档 §15.2 / 降级 D3）。
//!
//! 流程：keyring 取密钥 → 与库内 `key_check` 比对 → 通过即就绪；
//! keyring 不可用 / 缺失 / 不匹配且库内已有加密数据 → 进入“需要恢复码”流程（E5003）。
//! 首次运行生成主密钥与恢复码，恢复码**只返回一次**，库内仅存其包裹后的密文。

use crate::error::Error;
use lottery_core::crypto::{
    generate_master_key, key_check, new_recovery_code, unwrap_master_key, wrap_master_key,
    MasterKey,
};
use lottery_core::keystore::KeyStore;
use lottery_core::{CoreError, ErrorCode};
use rusqlite::{params, Connection, OptionalExtension};

const META_CHECK: &str = "key_check";
const META_WRAPPED: &str = "wrapped_master";

/// 密钥就绪结果。
#[derive(Debug, PartialEq, Eq)]
pub enum KeyOutcome {
    Ready {
        key: MasterKey,
        /// 仅首次生成（或重新包裹）时有值，必须立即展示给用户并提示妥善保管。
        new_recovery_code: Option<String>,
        /// keyring 不可用时为 true：密钥只驻留内存，界面需常驻黄条（D3）。
        keyring_degraded: bool,
    },
    /// 库内已有加密数据但拿不到正确密钥：必须让用户输入恢复码（E5003）。
    NeedRecovery { keyring_degraded: bool },
}

fn dberr(e: rusqlite::Error) -> CoreError {
    Error::from(e).into()
}

fn meta_get(conn: &Connection, key: &str) -> Result<Option<String>, CoreError> {
    conn.query_row(
        "SELECT value FROM app_meta WHERE key = ?1",
        params![key],
        |r| r.get(0),
    )
    .optional()
    .map_err(dberr)
}

fn meta_put(conn: &Connection, key: &str, value: &str) -> Result<(), CoreError> {
    conn.execute(
        "INSERT INTO app_meta(key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )
    .map(|_| ())
    .map_err(dberr)
}

/// 生成恢复码并把包裹后的主密钥与校验值写入 `app_meta`。
fn provision(conn: &Connection, key: &MasterKey) -> Result<String, CoreError> {
    let code = new_recovery_code()?;
    let wrapped = wrap_master_key(&code, key)?;
    meta_put(conn, META_WRAPPED, &hex::encode(wrapped))?;
    meta_put(conn, META_CHECK, &key_check(key))?;
    Ok(code)
}

/// 启动时调用：确保主密钥可用。
pub fn ensure_master_key(conn: &Connection, store: &dyn KeyStore) -> Result<KeyOutcome, CoreError> {
    let check = meta_get(conn, META_CHECK)?;
    let loaded = store.load();
    let degraded = loaded.is_err();

    match (loaded, check) {
        // keyring 有密钥 + 库内有校验值：比对
        (Ok(Some(k)), Some(c)) => {
            if key_check(&k) == c {
                Ok(KeyOutcome::Ready {
                    key: k,
                    new_recovery_code: None,
                    keyring_degraded: false,
                })
            } else {
                Ok(KeyOutcome::NeedRecovery {
                    keyring_degraded: false,
                })
            }
        }
        // keyring 有密钥但库内无校验值（如换了新库）：以 keyring 为准，重新包裹并给出新恢复码
        (Ok(Some(k)), None) => {
            let code = provision(conn, &k)?;
            Ok(KeyOutcome::Ready {
                key: k,
                new_recovery_code: Some(code),
                keyring_degraded: false,
            })
        }
        // 全新安装（keyring 空 / 不可用，库内也无校验值）：生成
        (Ok(None) | Err(_), None) => {
            let key = generate_master_key()?;
            let saved = store.save(&key).is_ok();
            let code = provision(conn, &key)?;
            Ok(KeyOutcome::Ready {
                key,
                new_recovery_code: Some(code),
                keyring_degraded: degraded || !saved,
            })
        }
        // 库内已有密钥材料，但 keyring 取不到：必须恢复码
        (Ok(None) | Err(_), Some(_)) => Ok(KeyOutcome::NeedRecovery {
            keyring_degraded: degraded,
        }),
    }
}

/// 用恢复码恢复主密钥（E5003 流程）。成功后尝试写回 keyring，失败则保持降级。
/// 返回 `(密钥, keyring_degraded)`。
pub fn recover_with_code(
    conn: &Connection,
    store: &dyn KeyStore,
    code: &str,
) -> Result<(MasterKey, bool), CoreError> {
    let wrapped_hex =
        meta_get(conn, META_WRAPPED)?.ok_or_else(|| CoreError::new(ErrorCode::KeyUnavailable))?;
    let wrapped =
        hex::decode(wrapped_hex).map_err(|_| CoreError::new(ErrorCode::RecoveryCodeBad))?;
    let key = unwrap_master_key(code, &wrapped)?;
    // 双重校验：解出的密钥必须与库内校验值一致
    let expected = meta_get(conn, META_CHECK)?;
    if expected.as_deref() != Some(key_check(&key).as_str()) {
        return Err(CoreError::new(ErrorCode::RecoveryCodeBad));
    }
    let degraded = store.save(&key).is_err();
    Ok((key, degraded))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::open_in_memory_migrated;
    use lottery_core::keystore::{BrokenKeyStore, MemoryKeyStore};

    fn ready(o: KeyOutcome) -> (MasterKey, Option<String>, bool) {
        match o {
            KeyOutcome::Ready {
                key,
                new_recovery_code,
                keyring_degraded,
            } => (key, new_recovery_code, keyring_degraded),
            other => panic!("期望 Ready，实际 {other:?}"),
        }
    }

    #[test]
    fn first_run_generates_key_and_one_time_recovery_code() {
        let c = open_in_memory_migrated().unwrap();
        let store = MemoryKeyStore::new();
        let (k, code, degraded) = ready(ensure_master_key(&c, &store).unwrap());
        assert!(code.is_some() && !degraded);
        assert_eq!(store.load().unwrap(), Some(k));
        // 恢复码明文与主密钥明文都不得落库
        let all: String = c
            .prepare("SELECT value FROM app_meta")
            .unwrap()
            .query_map([], |r| r.get::<_, String>(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        assert!(!all.contains(code.as_deref().unwrap()));
        assert!(!all.contains(&hex::encode(k)));
    }

    #[test]
    fn second_start_is_silent_no_new_code() {
        let c = open_in_memory_migrated().unwrap();
        let store = MemoryKeyStore::new();
        let (k1, _, _) = ready(ensure_master_key(&c, &store).unwrap());
        let (k2, code, _) = ready(ensure_master_key(&c, &store).unwrap());
        assert_eq!(k1, k2);
        assert!(code.is_none(), "恢复码只展示一次");
    }

    #[test]
    fn keyring_down_on_first_run_degrades_but_still_works() {
        let c = open_in_memory_migrated().unwrap();
        let (_, code, degraded) = ready(ensure_master_key(&c, &BrokenKeyStore).unwrap());
        assert!(code.is_some());
        assert!(degraded, "D3：必须标记降级");
    }

    #[test]
    fn keyring_lost_after_provisioning_requires_recovery_code() {
        let c = open_in_memory_migrated().unwrap();
        let store = MemoryKeyStore::new();
        let (key, code, _) = ready(ensure_master_key(&c, &store).unwrap());
        let code = code.unwrap();

        // 换机器 / keyring 被清：空 keyring 与损坏 keyring 都要求恢复码
        let empty = MemoryKeyStore::new();
        assert_eq!(
            ensure_master_key(&c, &empty).unwrap(),
            KeyOutcome::NeedRecovery {
                keyring_degraded: false
            }
        );
        assert_eq!(
            ensure_master_key(&c, &BrokenKeyStore).unwrap(),
            KeyOutcome::NeedRecovery {
                keyring_degraded: true
            }
        );

        // 错误恢复码 → E5007；正确恢复码 → 同一把主密钥，并写回 keyring
        let bad = recover_with_code(&c, &empty, "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA").unwrap_err();
        assert_eq!(bad.code, ErrorCode::RecoveryCodeBad);
        let (recovered, degraded) = recover_with_code(&c, &empty, &code).unwrap();
        assert_eq!(recovered, key);
        assert!(!degraded);
        assert_eq!(empty.load().unwrap(), Some(key));
    }

    #[test]
    fn mismatched_keyring_key_requires_recovery() {
        let c = open_in_memory_migrated().unwrap();
        ready(ensure_master_key(&c, &MemoryKeyStore::new()).unwrap());
        let wrong = MemoryKeyStore::new();
        wrong.save(&[9u8; 32]).unwrap();
        assert_eq!(
            ensure_master_key(&c, &wrong).unwrap(),
            KeyOutcome::NeedRecovery {
                keyring_degraded: false
            }
        );
    }

    #[test]
    fn recovery_without_provisioning_is_e5003() {
        let c = open_in_memory_migrated().unwrap();
        let e = recover_with_code(&c, &MemoryKeyStore::new(), "X").unwrap_err();
        assert_eq!(e.code, ErrorCode::KeyUnavailable);
    }
}
