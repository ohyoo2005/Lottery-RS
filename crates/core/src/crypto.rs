//! 对称加密与密钥材料（设计文档 §15.2，红线 A2 / T3）。
//!
//! - 手机号：AES-256-GCM，落库格式 `nonce(12) || ciphertext || tag(16)`。
//! - 主密钥：32 字节 OS 熵；由 OS keyring 保存，另以“恢复码派生的 KEK”加密备份一份。
//! - 恢复码：base32(20 字节 OS 熵)，经 argon2id 派生 KEK。
//!
//! 本模块不碰任何 IO，所有随机数只来自 `getrandom`（红线 T1）。

use crate::error::{CoreError, ErrorCode};
use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Key, Nonce};
use argon2::{Algorithm, Argon2, Params, Version};
use data_encoding::BASE32_NOPAD;
use sha2::{Digest, Sha256};

pub const KEY_LEN: usize = 32;
const NONCE_LEN: usize = 12;
const SALT_LEN: usize = 16;
const TAG_LEN: usize = 16;

/// 32 字节主密钥。
pub type MasterKey = [u8; KEY_LEN];

/// 从 OS 熵填充随机字节。
pub fn random_bytes<const N: usize>() -> Result<[u8; N], CoreError> {
    let mut buf = [0u8; N];
    getrandom::fill(&mut buf).map_err(|_| CoreError::new(ErrorCode::KeyUnavailable))?;
    Ok(buf)
}

/// `[0, n)` 上的均匀随机整数（拒绝采样，无模偏差）。`n` 必须 > 0。
pub fn random_below(n: u32) -> Result<u32, CoreError> {
    if n == 0 {
        return Err(CoreError::new(ErrorCode::InvalidParam));
    }
    let limit = u32::MAX - (u32::MAX % n);
    loop {
        let v = u32::from_le_bytes(random_bytes::<4>()?);
        if v < limit {
            return Ok(v % n);
        }
    }
}

pub fn generate_master_key() -> Result<MasterKey, CoreError> {
    random_bytes::<KEY_LEN>()
}

/// 启动时快速校验 keyring 取出的密钥是否正确：`SHA256(key || "check")`（十六进制）。
pub fn key_check(key: &MasterKey) -> String {
    let mut h = Sha256::new();
    h.update(key);
    h.update(b"check");
    hex::encode(h.finalize())
}

// ---------------------------------------------------------------- 手机号

/// 加密手机号，返回 `nonce || ciphertext || tag`。每次加密用新随机 nonce。
pub fn encrypt_phone(key: &MasterKey, plain: &str) -> Result<Vec<u8>, CoreError> {
    seal(key, plain.as_bytes())
}

/// 解密手机号；失败返回 E5004（调用方按 D4 降级为掩码 + key_mismatch，不阻断业务）。
pub fn decrypt_phone(key: &MasterKey, blob: &[u8]) -> Result<String, CoreError> {
    let bytes = open(key, blob).map_err(|_| CoreError::new(ErrorCode::DecryptFailed))?;
    String::from_utf8(bytes).map_err(|_| CoreError::new(ErrorCode::DecryptFailed))
}

/// 手机号掩码：保留前 3 后 4，中间以 `*` 替换（11 位 → `138****5678`）。
/// 少于 8 位的号码全部掩码，避免保留首尾后几乎完全暴露。
pub fn mask_phone(phone: &str) -> String {
    let chars: Vec<char> = phone.chars().filter(|c| !c.is_whitespace()).collect();
    let n = chars.len();
    if n < 8 {
        return "*".repeat(n);
    }
    let head: String = chars[..3].iter().collect();
    let tail: String = chars[n - 4..].iter().collect();
    format!("{head}{}{tail}", "*".repeat(n - 7))
}

/// 用主密钥加密一段机密字节（种子等），格式同手机号：`nonce‖密文‖tag`。
pub fn seal_secret(key: &MasterKey, plain: &[u8]) -> Result<Vec<u8>, CoreError> {
    seal(key, plain)
}

/// 解密 `seal_secret` 的产物；失败 → E5004。
pub fn open_secret(key: &MasterKey, blob: &[u8]) -> Result<Vec<u8>, CoreError> {
    open(key, blob).map_err(|_| CoreError::new(ErrorCode::DecryptFailed))
}

fn seal(key: &MasterKey, plain: &[u8]) -> Result<Vec<u8>, CoreError> {
    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(key));
    let nonce_bytes = random_bytes::<NONCE_LEN>()?;
    let ct = cipher
        .encrypt(Nonce::from_slice(&nonce_bytes), plain)
        .map_err(|_| CoreError::new(ErrorCode::KeyUnavailable))?;
    let mut out = Vec::with_capacity(NONCE_LEN + ct.len());
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&ct);
    Ok(out)
}

fn open(key: &MasterKey, blob: &[u8]) -> Result<Vec<u8>, ()> {
    if blob.len() < NONCE_LEN + TAG_LEN {
        return Err(());
    }
    let (nonce, ct) = blob.split_at(NONCE_LEN);
    Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(key))
        .decrypt(Nonce::from_slice(nonce), ct)
        .map_err(|_| ())
}

// ---------------------------------------------------------------- 旧系统（v1.4.1）手机号

/// 解密 v1.4.1 备份中的手机号密文（迁移专用，设计 §21.2 / D4）。
///
/// 假设格式（PV-49，待用真实备份验证）：口令经 PBKDF2-HMAC-SHA256（10 万次）+ 旧盐派生 32 字节密钥，
/// 密文为 `nonce(12) || ciphertext || tag(16)`。解密失败 → E5004，调用方标记 key_mismatch。
pub fn legacy_derive_key(passphrase: &str, salt: &[u8], iterations: u32) -> MasterKey {
    let mut key = [0u8; KEY_LEN];
    pbkdf2::pbkdf2_hmac::<Sha256>(passphrase.as_bytes(), salt, iterations.max(1), &mut key);
    key
}

/// 单条解密（派生一次密钥）。批量迁移请先 [`legacy_derive_key`] 再循环解密。
pub fn legacy_decrypt_phone(
    passphrase: &str,
    salt: &[u8],
    iterations: u32,
    blob: &[u8],
) -> Result<String, CoreError> {
    decrypt_phone(&legacy_derive_key(passphrase, salt, iterations), blob)
}

// ---------------------------------------------------------------- 恢复码

/// 生成恢复码（32 个 base32 字符，首次启动强制展示一次）。
pub fn new_recovery_code() -> Result<String, CoreError> {
    Ok(BASE32_NOPAD.encode(&random_bytes::<20>()?))
}

/// 规范化用户输入的恢复码：去空格/连字符、转大写。
pub fn normalize_recovery_code(input: &str) -> String {
    input
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .collect::<String>()
        .to_uppercase()
}

fn derive_kek(code: &str, salt: &[u8]) -> Result<[u8; KEY_LEN], CoreError> {
    let params = Params::new(19 * 1024, 2, 1, Some(KEY_LEN))
        .map_err(|_| CoreError::new(ErrorCode::InvalidParam))?;
    let mut kek = [0u8; KEY_LEN];
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(normalize_recovery_code(code).as_bytes(), salt, &mut kek)
        .map_err(|_| CoreError::new(ErrorCode::RecoveryCodeBad))?;
    Ok(kek)
}

/// 用恢复码包裹主密钥：返回 `salt(16) || nonce(12) || ciphertext || tag(16)`，仅此密文形态入库。
pub fn wrap_master_key(code: &str, key: &MasterKey) -> Result<Vec<u8>, CoreError> {
    let salt = random_bytes::<SALT_LEN>()?;
    let kek = derive_kek(code, &salt)?;
    let sealed = seal(&kek, key)?;
    let mut out = Vec::with_capacity(SALT_LEN + sealed.len());
    out.extend_from_slice(&salt);
    out.extend_from_slice(&sealed);
    Ok(out)
}

/// 用恢复码解出主密钥；恢复码错误/数据损坏统一返回 E5007。
pub fn unwrap_master_key(code: &str, wrapped: &[u8]) -> Result<MasterKey, CoreError> {
    let bad = || CoreError::new(ErrorCode::RecoveryCodeBad);
    if wrapped.len() < SALT_LEN + NONCE_LEN + TAG_LEN {
        return Err(bad());
    }
    let (salt, sealed) = wrapped.split_at(SALT_LEN);
    let kek = derive_kek(code, salt)?;
    let plain = open(&kek, sealed).map_err(|_| bad())?;
    plain.try_into().map_err(|_| bad())
}

// ---------------------------------------------------------------- 备份文件加密（§15.3、backup_create encrypt）

const BACKUP_MAGIC: &[u8; 6] = b"LRSBK1";

/// 判断字节流是否为本系统的加密备份（魔数头）。
pub fn is_encrypted_backup(data: &[u8]) -> bool {
    data.starts_with(BACKUP_MAGIC)
}

/// 用口令加密备份：`"LRSBK1" || salt(16) || nonce(12) || ciphertext || tag(16)`。
/// 口令区分大小写，经 argon2id（m=19MiB,t=2,p=1）派生密钥；口令本身不落盘、不进日志。
pub fn seal_backup(passphrase: &str, data: &[u8]) -> Result<Vec<u8>, CoreError> {
    if passphrase.chars().count() < 8 {
        return Err(CoreError::with_msg(
            ErrorCode::InvalidParam,
            "备份口令至少 8 个字符，请重新设置。",
        ));
    }
    let salt = random_bytes::<SALT_LEN>()?;
    let key = derive_from_secret(passphrase.as_bytes(), &salt)?;
    let sealed = seal(&key, data)?;
    let mut out = Vec::with_capacity(BACKUP_MAGIC.len() + SALT_LEN + sealed.len());
    out.extend_from_slice(BACKUP_MAGIC);
    out.extend_from_slice(&salt);
    out.extend_from_slice(&sealed);
    Ok(out)
}

/// 解密备份；口令错误与文件被篡改无法区分，统一给出“口令不正确或文件已损坏”（E5001）。
pub fn open_backup(passphrase: &str, data: &[u8]) -> Result<Vec<u8>, CoreError> {
    let bad = || {
        CoreError::with_msg(
            ErrorCode::BackupCorrupt,
            "备份口令不正确，或备份文件已损坏。请核对口令，或更换备份文件后重试。",
        )
    };
    let min = BACKUP_MAGIC.len() + SALT_LEN + NONCE_LEN + TAG_LEN;
    if data.len() < min || !is_encrypted_backup(data) {
        return Err(bad());
    }
    let (salt, sealed) = data[BACKUP_MAGIC.len()..].split_at(SALT_LEN);
    let key = derive_from_secret(passphrase.as_bytes(), salt)?;
    open(&key, sealed).map_err(|_| bad())
}

fn derive_from_secret(secret: &[u8], salt: &[u8]) -> Result<[u8; KEY_LEN], CoreError> {
    let params = Params::new(19 * 1024, 2, 1, Some(KEY_LEN))
        .map_err(|_| CoreError::new(ErrorCode::InvalidParam))?;
    let mut k = [0u8; KEY_LEN];
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(secret, salt, &mut k)
        .map_err(|_| CoreError::new(ErrorCode::BackupCorrupt))?;
    Ok(k)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phone_roundtrip_and_fresh_nonce() {
        let k = generate_master_key().unwrap();
        let a = encrypt_phone(&k, "13812345678").unwrap();
        let b = encrypt_phone(&k, "13812345678").unwrap();
        assert_ne!(a, b, "每次加密必须使用新 nonce");
        assert_eq!(a.len(), NONCE_LEN + 11 + TAG_LEN);
        assert_eq!(decrypt_phone(&k, &a).unwrap(), "13812345678");
        assert!(
            !a.windows(11).any(|w| w == b"13812345678"),
            "密文中不得出现明文"
        );
    }

    #[test]
    fn wrong_key_or_tampered_blob_fails_with_e5004() {
        let k = generate_master_key().unwrap();
        let other = generate_master_key().unwrap();
        let mut blob = encrypt_phone(&k, "13812345678").unwrap();
        assert_eq!(
            decrypt_phone(&other, &blob).unwrap_err().code,
            ErrorCode::DecryptFailed
        );
        let last = blob.len() - 1;
        blob[last] ^= 1;
        assert_eq!(
            decrypt_phone(&k, &blob).unwrap_err().code,
            ErrorCode::DecryptFailed
        );
        assert_eq!(
            decrypt_phone(&k, &[1, 2, 3]).unwrap_err().code,
            ErrorCode::DecryptFailed
        );
    }

    #[test]
    fn backup_seal_roundtrip_and_failures() {
        let data = b"SQLite format 3\0 some bytes".repeat(10);
        let sealed = seal_backup("S3cret-pass", &data).unwrap();
        assert!(is_encrypted_backup(&sealed) && !is_encrypted_backup(&data));
        assert!(!sealed.windows(15).any(|w| w == b"SQLite format 3"));
        assert_eq!(open_backup("S3cret-pass", &sealed).unwrap(), data);
        assert_eq!(
            open_backup("s3cret-pass", &sealed).unwrap_err().code,
            ErrorCode::BackupCorrupt
        );
        let mut t = sealed.clone();
        let n = t.len() - 1;
        t[n] ^= 1;
        assert_eq!(
            open_backup("S3cret-pass", &t).unwrap_err().code,
            ErrorCode::BackupCorrupt
        );
        assert_eq!(
            open_backup("S3cret-pass", &[1, 2]).unwrap_err().code,
            ErrorCode::BackupCorrupt
        );
        assert_eq!(
            seal_backup("short", &data).unwrap_err().code,
            ErrorCode::InvalidParam
        );
        assert_ne!(
            seal_backup("S3cret-pass", &data).unwrap(),
            sealed,
            "每次使用新盐/nonce"
        );
    }

    #[test]
    fn mask_rules() {
        assert_eq!(mask_phone("13812345678"), "138****5678");
        assert_eq!(mask_phone("138 1234 5678"), "138****5678");
        assert_eq!(mask_phone("12345678"), "123*5678");
        assert_eq!(mask_phone("1234567"), "*******");
        assert_eq!(mask_phone(""), "");
        // 掩码结果不得包含中间位明文
        assert!(!mask_phone("13812345678").contains("1234"));
    }

    #[test]
    fn recovery_code_wraps_and_unwraps() {
        let key = generate_master_key().unwrap();
        let code = new_recovery_code().unwrap();
        assert_eq!(code.len(), 32);
        let wrapped = wrap_master_key(&code, &key).unwrap();
        assert_eq!(unwrap_master_key(&code, &wrapped).unwrap(), key);
        // 用户输入容错：小写、空格、连字符
        let typed = format!("{}-{} ", code[..8].to_lowercase(), &code[8..]);
        assert_eq!(unwrap_master_key(&typed, &wrapped).unwrap(), key);
        // 不含明文密钥
        assert!(!wrapped.windows(KEY_LEN).any(|w| w == key));
    }

    #[test]
    fn wrong_recovery_code_is_e5007() {
        let key = generate_master_key().unwrap();
        let wrapped = wrap_master_key(&new_recovery_code().unwrap(), &key).unwrap();
        let e = unwrap_master_key(&new_recovery_code().unwrap(), &wrapped).unwrap_err();
        assert_eq!(e.code, ErrorCode::RecoveryCodeBad);
        assert_eq!(
            unwrap_master_key("X", &[0; 5]).unwrap_err().code,
            ErrorCode::RecoveryCodeBad
        );
    }

    #[test]
    fn key_check_is_stable_and_key_dependent() {
        let a = generate_master_key().unwrap();
        let b = generate_master_key().unwrap();
        assert_eq!(key_check(&a), key_check(&a));
        assert_ne!(key_check(&a), key_check(&b));
        assert_eq!(key_check(&a).len(), 64);
    }

    #[test]
    fn random_below_is_in_range_and_covers_values() {
        let mut seen = [false; 7];
        for _ in 0..500 {
            let v = random_below(7).unwrap();
            assert!(v < 7);
            seen[v as usize] = true;
        }
        assert!(seen.iter().all(|s| *s));
        assert!(random_below(0).is_err());
    }
}
