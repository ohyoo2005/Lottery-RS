//! 主密钥存储抽象（设计文档 §15.2）。
//!
//! 生产实现为 OS keyring（Windows 凭据管理器 / macOS 钥匙串 / Linux Secret Service），
//! 在 `src-tauri` 内适配；core 只定义 trait，保证可测、不依赖系统库。

use crate::crypto::MasterKey;
use std::sync::Mutex;

/// 密钥存储不可用（权限/损坏/服务缺失）。触发降级 D3：改走恢复码流程。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyStoreError;

pub trait KeyStore: Send + Sync {
    /// 读取主密钥；`Ok(None)` 表示尚未写入（首次运行）。
    fn load(&self) -> Result<Option<MasterKey>, KeyStoreError>;
    fn save(&self, key: &MasterKey) -> Result<(), KeyStoreError>;
}

/// 内存实现：单测与“keyring 不可用”降级时的会话内驻留。
#[derive(Default)]
pub struct MemoryKeyStore(Mutex<Option<MasterKey>>);

impl MemoryKeyStore {
    pub fn new() -> Self {
        Self::default()
    }
}

impl KeyStore for MemoryKeyStore {
    fn load(&self) -> Result<Option<MasterKey>, KeyStoreError> {
        self.0.lock().map(|g| *g).map_err(|_| KeyStoreError)
    }
    fn save(&self, key: &MasterKey) -> Result<(), KeyStoreError> {
        self.0
            .lock()
            .map(|mut g| *g = Some(*key))
            .map_err(|_| KeyStoreError)
    }
}

/// 永远失败的实现，用于测试 D3 降级路径。
pub struct BrokenKeyStore;

impl KeyStore for BrokenKeyStore {
    fn load(&self) -> Result<Option<MasterKey>, KeyStoreError> {
        Err(KeyStoreError)
    }
    fn save(&self, _key: &MasterKey) -> Result<(), KeyStoreError> {
        Err(KeyStoreError)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_store_roundtrip() {
        let s = MemoryKeyStore::new();
        assert_eq!(s.load().unwrap(), None);
        s.save(&[7u8; 32]).unwrap();
        assert_eq!(s.load().unwrap(), Some([7u8; 32]));
    }

    #[test]
    fn broken_store_always_errors() {
        assert!(BrokenKeyStore.load().is_err());
        assert!(BrokenKeyStore.save(&[0u8; 32]).is_err());
    }
}
