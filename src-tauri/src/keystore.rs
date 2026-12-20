//! OS keyring 适配（设计文档 §15.2）：主密钥存 Windows 凭据管理器 / macOS 钥匙串 / Linux Secret Service。
//!
//! 条目账号用固定名 `master-key`（而非机器名）：机器改名不应导致密钥“丢失”并触发恢复码流程（PV-10）。
//! 任何 keyring 错误（权限/服务缺失/损坏）统一映射为 `KeyStoreError`，由上层走降级 D3。

use lottery_core::crypto::{MasterKey, KEY_LEN};
use lottery_core::keystore::{KeyStore, KeyStoreError};

const SERVICE: &str = "lottery-rs";
const ACCOUNT: &str = "master-key";

pub struct OsKeyStore;

impl OsKeyStore {
    fn entry() -> Result<keyring::Entry, KeyStoreError> {
        keyring::Entry::new(SERVICE, ACCOUNT).map_err(|_| KeyStoreError)
    }
}

impl KeyStore for OsKeyStore {
    fn load(&self) -> Result<Option<MasterKey>, KeyStoreError> {
        match Self::entry()?.get_secret() {
            Ok(bytes) => {
                let key: MasterKey = bytes.try_into().map_err(|_| KeyStoreError)?;
                debug_assert_eq!(key.len(), KEY_LEN);
                Ok(Some(key))
            }
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => Err(KeyStoreError),
        }
    }

    fn save(&self, key: &MasterKey) -> Result<(), KeyStoreError> {
        Self::entry()?.set_secret(key).map_err(|_| KeyStoreError)
    }
}
