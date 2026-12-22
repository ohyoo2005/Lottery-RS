//! 密码哈希（argon2id，FR-01 / NFR-04，根除旧版 P4）。
//! 参数取 RFC 9106 推荐的低内存档：m=19 MiB, t=2, p=1。

use crate::constants::PWD_MIN_LENGTH;
use crate::crypto::random_below;
use crate::error::{CoreError, ErrorCode};
use argon2::password_hash::{
    rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString,
};
use argon2::{Algorithm, Argon2, Params, Version};

fn hasher() -> Result<Argon2<'static>, CoreError> {
    let params =
        Params::new(19 * 1024, 2, 1, None).map_err(|_| CoreError::new(ErrorCode::InvalidParam))?;
    Ok(Argon2::new(Algorithm::Argon2id, Version::V0x13, params))
}

/// 默认密码策略：长度 ≥ 8，且须同时含字母与数字。
pub fn validate_policy(password: &str) -> Result<(), CoreError> {
    let long_enough = password.chars().count() >= PWD_MIN_LENGTH;
    let has_alpha = password.chars().any(|c| c.is_alphabetic());
    let has_digit = password.chars().any(|c| c.is_ascii_digit());
    if long_enough && has_alpha && has_digit {
        Ok(())
    } else {
        Err(CoreError::with_msg(
            ErrorCode::InvalidParam,
            format!("密码至少 {PWD_MIN_LENGTH} 位，且需同时包含字母和数字，请修改后重新提交。"),
        ))
    }
}

/// 可配置密码策略（设置项 security.pwd_*，PV-17）。
#[derive(Debug, Clone, Copy)]
pub struct Policy {
    pub min_len: usize,
    pub require_upper: bool,
    pub require_symbol: bool,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            min_len: PWD_MIN_LENGTH,
            require_upper: false,
            require_symbol: false,
        }
    }
}

/// 按策略校验：长度 ≥ min_len、同时含字母和数字，可选要求大写字母 / 符号。
pub fn validate_with(password: &str, p: &Policy) -> Result<(), CoreError> {
    let min = p.min_len.max(PWD_MIN_LENGTH);
    let ok = password.chars().count() >= min
        && password.chars().any(|c| c.is_alphabetic())
        && password.chars().any(|c| c.is_ascii_digit())
        && (!p.require_upper || password.chars().any(|c| c.is_uppercase()))
        && (!p.require_symbol
            || password
                .chars()
                .any(|c| !c.is_alphanumeric() && !c.is_whitespace()));
    if ok {
        return Ok(());
    }
    let mut need = format!("密码至少 {min} 位，且需同时包含字母和数字");
    if p.require_upper {
        need.push_str("、大写字母");
    }
    if p.require_symbol {
        need.push_str("、符号");
    }
    Err(CoreError::with_msg(
        ErrorCode::InvalidParam,
        format!("{need}，请修改后重新提交。"),
    ))
}

const PWD_LETTERS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
const PWD_DIGITS: &[u8] = b"23456789";

fn pick(set: &[u8]) -> Result<char, CoreError> {
    let i = random_below(set.len() as u32)? as usize;
    Ok(set.get(i).copied().map(char::from).unwrap_or('A'))
}

/// 生成首次运行的随机初始密码（14 位，去易混字符，保证同时含字母与数字，满足默认策略）。
pub fn generate_initial_password() -> Result<String, CoreError> {
    let all: Vec<u8> = [PWD_LETTERS, PWD_DIGITS].concat();
    let mut chars: Vec<char> = vec![pick(PWD_LETTERS)?, pick(PWD_DIGITS)?];
    while chars.len() < 14 {
        chars.push(pick(&all)?);
    }
    // Fisher-Yates 洗牌，避免“前两位固定为字母+数字”的规律
    for i in (1..chars.len()).rev() {
        let j = random_below(i as u32 + 1)? as usize;
        chars.swap(i, j);
    }
    Ok(chars.into_iter().collect())
}

/// 生成 PHC 格式的 argon2id 哈希串（含随机盐）。
pub fn hash_password(password: &str) -> Result<String, CoreError> {
    let salt = SaltString::generate(&mut OsRng);
    hasher()?
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|_| CoreError::new(ErrorCode::InvalidParam))
}

/// 校验密码。哈希串损坏时按“校验失败”处理，不 panic、不泄露原因。
pub fn verify_password(password: &str, phc: &str) -> bool {
    match PasswordHash::new(phc) {
        Ok(parsed) => Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok(),
        Err(_) => false,
    }
}

#[cfg(test)]
mod policy_tests {
    use super::*;

    #[test]
    fn configurable_policy() {
        let p = Policy {
            min_len: 12,
            require_upper: true,
            require_symbol: true,
        };
        assert!(validate_with("abcdefgh1234", &p).is_err());
        assert!(validate_with("Abcdefgh123!", &p).is_ok());
        assert!(validate_with("Abc1!", &Policy::default()).is_err());
        assert!(validate_with("Abcdefg1", &Policy::default()).is_ok());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_format() {
        let h = hash_password("Passw0rd!x").unwrap();
        assert!(h.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"), "{h}");
        assert!(verify_password("Passw0rd!x", &h));
        assert!(!verify_password("Passw0rd!y", &h));
    }

    #[test]
    fn same_password_gets_different_salt() {
        assert_ne!(
            hash_password("abc12345").unwrap(),
            hash_password("abc12345").unwrap()
        );
    }

    #[test]
    fn corrupt_hash_is_rejected_not_panicking() {
        assert!(!verify_password("x", "not-a-phc-string"));
        assert!(!verify_password("x", ""));
    }

    #[test]
    fn initial_password_meets_policy_and_is_random() {
        let mut seen = std::collections::HashSet::new();
        for _ in 0..200 {
            let p = generate_initial_password().unwrap();
            assert_eq!(p.chars().count(), 14);
            assert!(validate_policy(&p).is_ok(), "{p}");
            assert!(seen.insert(p));
        }
    }

    #[test]
    fn policy_enforced() {
        assert!(validate_policy("abc12345").is_ok());
        for bad in ["short1", "onlyletters", "12345678"] {
            let e = validate_policy(bad).unwrap_err();
            assert_eq!(e.code, ErrorCode::InvalidParam);
            assert!(e.msg.contains("请"));
        }
    }
}
