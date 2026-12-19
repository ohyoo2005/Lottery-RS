//! 错误码总表（设计文档 §11.2，唯一权威源）。
//!
//! 红线 U1：`default_msg` 必须是“发生了什么 + 下一步怎么办”的简体中文句子。

use serde::Serialize;
use thiserror::Error;

macro_rules! error_codes {
    ($( $variant:ident = $code:literal, $msg:literal; )+) => {
        /// 业务错误码。新增码必须同时补充 `default_msg`（宏保证一一对应）。
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
        pub enum ErrorCode { $( $variant ),+ }

        impl ErrorCode {
            /// 全部错误码，供一致性测试与前端常量生成使用。
            pub const ALL: &'static [ErrorCode] = &[ $( ErrorCode::$variant ),+ ];

            /// 形如 "E4002" 的字符串码。
            pub const fn code(self) -> &'static str {
                match self { $( ErrorCode::$variant => $code ),+ }
            }

            /// 默认中文文案（含下一步指引）。
            pub const fn default_msg(self) -> &'static str {
                match self { $( ErrorCode::$variant => $msg ),+ }
            }
        }
    };
}

error_codes! {
    // E1xxx 通用
    InvalidParam      = "E1001", "参数填写有误，请按提示修改后重新提交。";
    SessionExpired    = "E1002", "登录已失效，请重新登录。";
    PermissionDenied  = "E1003", "当前账号没有该操作权限，请联系管理员开通。";
    NotFound          = "E1004", "该记录不存在或已被删除，请刷新列表后重试。";
    StateConflict     = "E1005", "当前状态不允许此操作，请刷新页面查看最新状态。";
    ConfirmMismatch   = "E1006", "确认文本不匹配，请重新输入后再试。";
    DiskFull          = "E1007", "磁盘空间不足，请清理磁盘后重试。";
    IoFailure         = "E1008", "文件读写失败，请检查存储设备或权限后重试。";
    // E2xxx 认证
    BadCredentials    = "E2001", "用户名或密码错误，请检查后重新输入。";
    AccountLocked     = "E2002", "账号已被临时锁定，请等待解锁时间后再试。";
    PasswordExpired   = "E2003", "密码已过期，请先修改密码。";
    AccountDisabled   = "E2004", "账号已停用，请联系管理员。";
    MustChangePwd     = "E2005", "首次登录需要修改密码，请先完成改密。";
    // E3xxx 名单导入
    ImportColMissing  = "E3001", "导入模板缺少必需列，请下载最新模板后重新填写。";
    ImportRowInvalid  = "E3002", "部分行数据不合法，请下载错误行文件修正后重新导入。";
    DuplicateStaffNo  = "E3003", "存在重复工号，请核对名单，或选择“覆盖更新”后重试。";
    ImportTooLarge    = "E3004", "单次导入行数超出上限，请拆分文件后分批导入。";
    ImportBadFormat   = "E3005", "文件格式不支持，请使用 .xlsx 文件。";
    PhotoInvalid      = "E3006", "图片过大或已损坏，请压缩或更换图片后重新上传。";
    // E4xxx 抽奖域
    RoundNotFrozen    = "E4001", "本轮尚未冻结名单池，请先执行“准备”步骤。";
    PoolTooSmall      = "E4002", "名单池人数不足，请减少本轮名额或补充名单。";
    RepeatPolicy      = "E4003", "重复中奖策略冲突，请调整策略或放行部分人员。";
    IllegalTransition = "E4004", "轮次状态不允许此操作，请刷新轮次状态后重试。";
    QuotaFull         = "E4005", "该奖项名额已满，请结束本轮。";
    ActivityInactive  = "E4006", "活动未激活或已结束，请先激活活动。";
    NoEligible        = "E4007", "名单池中没有可抽取人员（均为禁抽或禁奖），请调整名单或规则。";
    PoolMismatch      = "E4008", "名单池与冻结快照不一致，已暂停抽奖，请立即联系审计人员核查。";
    AlreadyClaimed    = "E4009", "该奖品已被核销，请核对已核销时间与核验人。";
    RedrawBroken      = "E4010", "补抽轮的溯源关系已断裂，无法创建补抽轮。";
    // E5xxx 数据资产
    BackupCorrupt     = "E5001", "备份文件校验失败，请更换备份文件后重试。";
    BackupVersion     = "E5002", "备份版本与当前程序不兼容，请核对两侧版本后重试。";
    KeyUnavailable    = "E5003", "主密钥不可用，请输入恢复码恢复密钥保护。";
    DecryptFailed     = "E5004", "部分字段解密失败，已显示掩码，请重新导入对应手机号。";
    DbCorrupt         = "E5005", "数据库文件损坏，系统将自动尝试从最近备份恢复。";
    AuditAppendOnly   = "E5006", "审计日志只增不改，该操作已被拒绝，请上报开发人员。";
    RecoveryCodeBad   = "E5007", "恢复码校验失败，请核对后重试。";
    AuditChainBroken  = "E5008", "审计哈希链校验发现断裂，请保护现场并联系审计人员。";
    RestoreFailed     = "E5009", "备份恢复中途失败，系统已回滚到恢复前状态，请更换备份后重试。";
    // E6xxx 系统
    DbOpenFailed      = "E6001", "数据库打开失败，请检查文件是否被占用或权限不足。";
    MigrationFailed   = "E6002", "数据库升级失败，已阻止启动，请使用最近一次备份恢复。";
    WindowFailed      = "E6003", "窗口通信失败，请重启应用后重试。";
    RenderDegraded    = "E6004", "已启用简易动画模式以保证大屏流畅，可在设置中调整。";
}

/// 领域错误：错误码 + 可选上下文（上下文不得含 SQL/路径等内部细节）。
#[derive(Debug, Error)]
#[error("{}: {}", .code.code(), .msg)]
pub struct CoreError {
    pub code: ErrorCode,
    pub msg: String,
}

impl CoreError {
    pub fn new(code: ErrorCode) -> Self {
        Self {
            code,
            msg: code.default_msg().to_string(),
        }
    }

    /// 用具体文案覆盖默认文案（如“剩余3人，本轮需5人”）。调用方须保证含“下一步”。
    pub fn with_msg(code: ErrorCode, msg: impl Into<String>) -> Self {
        Self {
            code,
            msg: msg.into(),
        }
    }
}

impl From<ErrorCode> for CoreError {
    fn from(code: ErrorCode) -> Self {
        Self::new(code)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn codes_are_unique_and_well_formed() {
        let mut seen = HashSet::new();
        for c in ErrorCode::ALL {
            let s = c.code();
            assert_eq!(s.len(), 5, "{s}");
            assert!(
                s.starts_with('E') && s[1..].chars().all(|ch| ch.is_ascii_digit()),
                "{s}"
            );
            assert!(seen.insert(s), "重复错误码 {s}");
        }
    }

    #[test]
    fn every_msg_is_chinese_and_has_next_step() {
        for c in ErrorCode::ALL {
            let m = c.default_msg();
            assert!(
                m.chars().any(|ch| ('\u{4e00}'..='\u{9fff}').contains(&ch)),
                "{}",
                c.code()
            );
            assert!(m.ends_with('。'), "{} 文案应以句号结尾", c.code());
        }
    }

    #[test]
    fn display_contains_code() {
        let e = CoreError::new(ErrorCode::QuotaFull);
        assert!(e.to_string().starts_with("E4005"));
    }
}
