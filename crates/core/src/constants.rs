//! 常量与枚举的权威源（设计文档 §12）。
//! M0 先放数值常量；枚举与权限码随 M1 补齐，并由 build.rs 生成前端 JSON。

/// 单次 Excel 导入上限。
pub const MAX_IMPORT_ROWS: usize = 20_000;
/// 头像压缩上限（KiB）。
pub const MAX_PHOTO_KB: usize = 64;
/// 单轮单批抽取上限。
pub const MAX_BATCH: u32 = 100;
/// 中奖权重范围。
pub const WEIGHT_MIN: u32 = 1;
pub const WEIGHT_MAX: u32 = 10;
/// 默认密码最小长度。
pub const PWD_MIN_LENGTH: usize = 8;
/// 登录失败锁定：次数 / 秒。
pub const LOGIN_FAIL_LOCK_COUNT: u32 = 5;
pub const LOGIN_FAIL_LOCK_SECS: u64 = 600;
/// 会话有效期（毫秒）：12 小时。
pub const SESSION_TTL_MS: i64 = 12 * 60 * 60 * 1000;
/// 备份保留份数。
pub const BACKUP_KEEP_MANUAL: usize = 30;
pub const BACKUP_KEEP_AUTO: usize = 10;
/// 确认码长度与字母表（去除易混淆字符）。
pub const CLAIM_CODE_LEN: usize = 8;
pub const CLAIM_CODE_ALPHABET: &str = "ABCDEFHJKLMNPQRSTUVWXY23456789";
/// 磁盘剩余下限（字节）：500MB，低于则阻断写操作（D2）。
pub const MIN_FREE_DISK_BYTES: u64 = 500 * 1024 * 1024;
/// 抽奖算法版本（写进公平性报告）。
pub const ALGO_VER: &str = "v1-fisher-yates-chacha20";

// 编译期断言：权重范围合法
const _: () = assert!(WEIGHT_MIN < WEIGHT_MAX);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claim_alphabet_has_no_confusing_chars() {
        for c in ['I', 'O', '0', '1', 'Z'] {
            assert!(!CLAIM_CODE_ALPHABET.contains(c), "含易混淆字符 {c}");
        }
    }

    #[test]
    fn alphabet_length_supports_code_len() {
        assert!(CLAIM_CODE_ALPHABET.len() > CLAIM_CODE_LEN);
    }
}
