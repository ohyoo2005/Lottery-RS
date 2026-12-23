//! 活动域规则：状态机（§9.1）、字段校验、策略规则类型（§12.4）。纯函数，无 IO。

use crate::{CoreError, ErrorCode};

pub const ACT_DRAFT: i64 = 0;
pub const ACT_ACTIVE: i64 = 1;
pub const ACT_PAUSED: i64 = 2;
pub const ACT_COMPLETED: i64 = 3;
pub const ACT_ARCHIVED: i64 = 4;

pub const RULE_FIXED: i64 = 1;
pub const RULE_BAN: i64 = 2;

pub const NAME_MAX: usize = 60;
pub const DESC_MAX: usize = 500;
pub const REASON_MAX: usize = 200;

/// 状态迁移动作（`activity_set_status` 的 action）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// 激活（草稿 → 进行中）或恢复（暂停 → 进行中）。
    Activate,
    Pause,
    Complete,
    Archive,
}

impl Action {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "activate" | "resume" => Some(Self::Activate),
            "pause" => Some(Self::Pause),
            "complete" => Some(Self::Complete),
            "archive" => Some(Self::Archive),
            _ => None,
        }
    }

    /// 所需权限码（§9.1：激活/暂停/结束 activity:draw，归档 activity:archive，见 PV-16）。
    pub fn permission(self) -> &'static str {
        match self {
            Self::Archive => "activity:archive",
            _ => "activity:draw",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Activate => "激活/恢复",
            Self::Pause => "暂停",
            Self::Complete => "结束",
            Self::Archive => "归档",
        }
    }
}

pub fn status_label(s: i64) -> &'static str {
    match s {
        ACT_DRAFT => "草稿",
        ACT_ACTIVE => "进行中",
        ACT_PAUSED => "已暂停",
        ACT_COMPLETED => "已结束",
        ACT_ARCHIVED => "已归档",
        _ => "未知",
    }
}

/// 状态机：返回目标状态；非法迁移 → E1005（含当前状态与操作名）。
/// 守卫（至少绑定一个奖项、无进行中轮次）依赖数据，由 repo 在调用前后检查。
pub fn next_status(cur: i64, action: Action) -> Result<i64, CoreError> {
    let to = match (cur, action) {
        (ACT_DRAFT | ACT_PAUSED, Action::Activate) => ACT_ACTIVE,
        (ACT_ACTIVE, Action::Pause) => ACT_PAUSED,
        (ACT_ACTIVE, Action::Complete) => ACT_COMPLETED,
        (ACT_COMPLETED, Action::Archive) => ACT_ARCHIVED,
        _ => {
            return Err(CoreError::with_msg(
                ErrorCode::StateConflict,
                format!(
                    "活动当前为「{}」，不能执行「{}」，请刷新页面查看最新状态。",
                    status_label(cur),
                    action.label()
                ),
            ))
        }
    };
    Ok(to)
}

/// 活动是否还允许编辑名单池/奖项绑定（已结束/归档后只读）。
pub fn is_editable(status: i64) -> bool {
    matches!(status, ACT_DRAFT | ACT_ACTIVE | ACT_PAUSED)
}

fn bad(field: &str, why: &str) -> CoreError {
    CoreError::with_msg(ErrorCode::InvalidParam, format!("「{field}」{why}"))
}

/// 校验活动基本字段，返回去空白后的 (name, description)。
pub fn validate_activity(
    name: &str,
    desc: &str,
    draw_mode: i64,
    plan_start: Option<i64>,
    plan_end: Option<i64>,
) -> Result<(String, String), CoreError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(bad("活动名称", "不能为空，请填写后保存"));
    }
    if name.chars().count() > NAME_MAX || crate::roster::has_forbidden_chars(name) {
        return Err(bad(
            "活动名称",
            &format!("不能超过 {NAME_MAX} 字，且不能含 < > ; \" = 等符号"),
        ));
    }
    let desc = desc.trim();
    if desc.chars().count() > DESC_MAX {
        return Err(bad("活动说明", &format!("不能超过 {DESC_MAX} 字")));
    }
    if !(0..=3).contains(&draw_mode) {
        return Err(bad("抽奖模式", "取值应为 0–3，请重新选择"));
    }
    if let (Some(s), Some(e)) = (plan_start, plan_end) {
        if s > e {
            return Err(bad("计划时间", "开始时间不能晚于结束时间"));
        }
    }
    Ok((name.to_string(), desc.to_string()))
}

/// 奖项字段校验：名称、等级、备注。
pub fn validate_prize(name: &str, level: i64, remark: &str) -> Result<(String, String), CoreError> {
    let name = name.trim();
    if name.is_empty()
        || name.chars().count() > NAME_MAX
        || crate::roster::has_forbidden_chars(name)
    {
        return Err(bad("奖项名称", &format!("必填且不超过 {NAME_MAX} 字")));
    }
    if !(0..=99).contains(&level) {
        return Err(bad("奖项等级", "取值应为 0–99"));
    }
    let remark = remark.trim();
    if remark.chars().count() > DESC_MAX {
        return Err(bad("备注", &format!("不能超过 {DESC_MAX} 字")));
    }
    Ok((name.to_string(), remark.to_string()))
}

/// 策略规则校验：类型合法；内定必须有理由（红线 F3）。
pub fn validate_rule(rule_type: i64, reason: &str) -> Result<String, CoreError> {
    if !matches!(rule_type, RULE_FIXED | RULE_BAN) {
        return Err(bad("规则类型", "应为 1（内定）或 2（禁止中此奖）"));
    }
    let reason = reason.trim();
    if rule_type == RULE_FIXED && reason.is_empty() {
        return Err(bad(
            "内定理由",
            "必须填写（公平性报告将向公众披露），请补充后保存",
        ));
    }
    if reason.chars().count() > REASON_MAX {
        return Err(bad("理由", &format!("不能超过 {REASON_MAX} 字")));
    }
    Ok(reason.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legal_transitions_follow_the_state_diagram() {
        assert_eq!(
            next_status(ACT_DRAFT, Action::Activate).unwrap(),
            ACT_ACTIVE
        );
        assert_eq!(next_status(ACT_ACTIVE, Action::Pause).unwrap(), ACT_PAUSED);
        assert_eq!(
            next_status(ACT_PAUSED, Action::Activate).unwrap(),
            ACT_ACTIVE
        );
        assert_eq!(
            next_status(ACT_ACTIVE, Action::Complete).unwrap(),
            ACT_COMPLETED
        );
        assert_eq!(
            next_status(ACT_COMPLETED, Action::Archive).unwrap(),
            ACT_ARCHIVED
        );
    }

    #[test]
    fn every_other_combination_is_rejected_with_e1005() {
        let acts = [
            Action::Activate,
            Action::Pause,
            Action::Complete,
            Action::Archive,
        ];
        let legal = [
            (ACT_DRAFT, Action::Activate),
            (ACT_ACTIVE, Action::Pause),
            (ACT_PAUSED, Action::Activate),
            (ACT_ACTIVE, Action::Complete),
            (ACT_COMPLETED, Action::Archive),
        ];
        for cur in 0..=4 {
            for a in acts {
                let ok = next_status(cur, a).is_ok();
                assert_eq!(ok, legal.contains(&(cur, a)), "{cur} {a:?}");
                if !ok {
                    let e = next_status(cur, a).unwrap_err();
                    assert_eq!(e.code, ErrorCode::StateConflict);
                    assert!(e.msg.contains(status_label(cur)));
                }
            }
        }
    }

    #[test]
    fn action_parse_and_permission() {
        assert_eq!(Action::parse("resume"), Some(Action::Activate));
        assert_eq!(Action::parse("boom"), None);
        assert_eq!(Action::Archive.permission(), "activity:archive");
        assert_eq!(Action::Complete.permission(), "activity:draw");
    }

    #[test]
    fn activity_validation() {
        assert!(validate_activity(" ", "", 0, None, None).is_err());
        assert!(validate_activity("年会", "", 4, None, None).is_err());
        assert!(validate_activity("年会", "", 1, Some(5), Some(1)).is_err());
        let (n, _) = validate_activity(" 年会 ", " d ", 1, Some(1), Some(5)).unwrap();
        assert_eq!(n, "年会");
    }

    #[test]
    fn fixed_rule_requires_reason_ban_does_not() {
        assert!(validate_rule(RULE_FIXED, "  ").is_err());
        assert_eq!(
            validate_rule(RULE_FIXED, " 特别贡献奖 ").unwrap(),
            "特别贡献奖"
        );
        assert!(validate_rule(RULE_BAN, "").is_ok());
        assert!(validate_rule(9, "x").is_err());
        assert!(validate_rule(RULE_BAN, &"字".repeat(201)).is_err());
    }

    #[test]
    fn prize_validation() {
        assert!(validate_prize("", 0, "").is_err());
        assert!(validate_prize("一等奖", 100, "").is_err());
        assert!(validate_prize("一等奖", 1, "").is_ok());
    }

    #[test]
    fn editable_states() {
        assert!(is_editable(ACT_DRAFT) && is_editable(ACT_PAUSED));
        assert!(!is_editable(ACT_COMPLETED) && !is_editable(ACT_ARCHIVED));
    }
}
