//! 系统设置的键白名单与取值校验（FR-20）。
//! `setting.value` 一律存 JSON 文本；未知键、类型/范围不符一律 E1001（红线：不信任前端）。

use crate::{CoreError, ErrorCode};
use serde_json::{json, Value};

/// 取值约束。
enum Rule {
    Bool,
    IntRange(i64, i64),
    Enum(&'static [&'static str]),
    /// 最长字符数的字符串（可为空）。
    Text(usize),
    /// `#RRGGBB`。
    Color,
}

struct Def {
    key: &'static str,
    rule: Rule,
    default: fn() -> Value,
}

macro_rules! def {
    ($k:literal, $r:expr, $d:expr) => {
        Def {
            key: $k,
            rule: $r,
            default: || $d,
        }
    };
}

/// 内置合成音效风格（无自定义音频时使用）。
const SFX_THEMES: &[&str] = &["classic", "electronic", "drum"];
const THEMES: &[&str] = &["festive", "business", "dark", "custom"];
const STYLE_PRESETS: &[&str] = &["classic", "elegant", "lively"];

const DEFS: &[Def] = &[
    // 外观
    def!("appearance.theme", Rule::Enum(THEMES), json!("festive")),
    def!("appearance.primary_color", Rule::Color, json!("#C8161D")),
    // 大屏显示
    def!("display.title", Rule::Text(60), json!("年会抽奖")),
    def!("display.show_department", Rule::Bool, json!(true)),
    def!("display.show_photo", Rule::Bool, json!(true)),
    def!("display.show_prize_remaining", Rule::Bool, json!(true)),
    def!("display.show_round_info", Rule::Bool, json!(true)),
    def!("display.music_enabled", Rule::Bool, json!(false)),
    def!("display.music_volume", Rule::IntRange(0, 100), json!(60)),
    def!("display.sfx_enabled", Rule::Bool, json!(true)),
    def!(
        "display.sfx_theme",
        Rule::Enum(SFX_THEMES),
        json!("classic")
    ),
    // 抽奖样式预设
    def!("style.preset", Rule::Enum(STYLE_PRESETS), json!("classic")),
    def!("draw.spin_min_secs", Rule::IntRange(2, 10), json!(4)),
    def!("draw.spin_max_secs", Rule::IntRange(2, 12), json!(6)),
    // 安全策略（密码策略的强制执行见 pending-validation PV-17）
    def!("security.pwd_min_length", Rule::IntRange(8, 32), json!(8)),
    def!("security.pwd_require_upper", Rule::Bool, json!(false)),
    def!("security.pwd_require_symbol", Rule::Bool, json!(false)),
    def!("security.pwd_expire_days", Rule::IntRange(0, 365), json!(0)),
    def!(
        "security.idle_lock_minutes",
        Rule::IntRange(0, 240),
        json!(30)
    ),
    // 数据策略
    def!("data.recycle_keep_days", Rule::IntRange(1, 365), json!(30)),
    def!("data.auto_backup_on_start", Rule::Bool, json!(true)),
    // 备份冗余：每次备份后再复制一份到此目录（建议另一块磁盘/U 盘/网络盘），空=不启用
    def!("data.backup_mirror_dir", Rule::Text(260), json!("")),
];

/// 全部合法键与其默认值（按声明顺序）。
pub fn defaults() -> Vec<(&'static str, Value)> {
    DEFS.iter().map(|d| (d.key, (d.default)())).collect()
}

/// 键所属的作用域（点号前缀）。
pub fn scope_of(key: &str) -> Option<&str> {
    key.split_once('.').map(|(s, _)| s)
}

pub fn is_valid_scope(scope: &str) -> bool {
    DEFS.iter().any(|d| scope_of(d.key) == Some(scope))
}

fn bad(key: &str, why: &str) -> CoreError {
    CoreError::with_msg(
        ErrorCode::InvalidParam,
        format!("设置项「{key}」{why}，请按提示修改后重新保存。"),
    )
}

/// 校验并返回规范化后的值；未知键 → E1001。
pub fn validate(key: &str, value: &Value) -> Result<Value, CoreError> {
    let def = DEFS
        .iter()
        .find(|d| d.key == key)
        .ok_or_else(|| bad(key, "不存在"))?;
    match (&def.rule, value) {
        (Rule::Bool, Value::Bool(_)) => Ok(value.clone()),
        (Rule::IntRange(lo, hi), Value::Number(n)) => match n.as_i64() {
            Some(v) if (*lo..=*hi).contains(&v) => Ok(json!(v)),
            _ => Err(bad(key, &format!("应为 {lo}–{hi} 的整数"))),
        },
        (Rule::Enum(opts), Value::String(s)) if opts.contains(&s.as_str()) => Ok(value.clone()),
        (Rule::Enum(opts), _) => Err(bad(key, &format!("可选值：{}", opts.join(" / ")))),
        (Rule::Text(max), Value::String(s)) => {
            let t = s.trim();
            if t.chars().count() > *max || t.chars().any(|c| c.is_control()) {
                Err(bad(key, &format!("长度不能超过 {max} 字且不含控制字符")))
            } else {
                Ok(json!(t))
            }
        }
        (Rule::Color, Value::String(s)) => {
            let ok =
                s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit());
            if ok {
                Ok(json!(s.to_uppercase()))
            } else {
                Err(bad(key, "应为 #RRGGBB 形式的颜色"))
            }
        }
        _ => Err(bad(key, "类型不正确")),
    }
}

/// 跨键一致性：旋转时长下限不得大于上限。
pub fn check_spin_range(min: i64, max: i64) -> Result<(), CoreError> {
    if min > max {
        Err(bad("draw.spin_min_secs", "不能大于最长时长"))
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_default_passes_its_own_validation() {
        for (k, v) in defaults() {
            assert_eq!(validate(k, &v).unwrap(), v, "{k}");
        }
    }

    #[test]
    fn unknown_key_and_bad_types_rejected() {
        assert!(validate("nope.x", &json!(1)).is_err());
        assert!(validate("display.music_volume", &json!(101)).is_err());
        assert!(validate("display.music_volume", &json!("5")).is_err());
        assert!(validate("appearance.theme", &json!("neon")).is_err());
        assert!(validate("display.show_photo", &json!(1)).is_err());
        assert!(validate("appearance.primary_color", &json!("red")).is_err());
        assert!(validate("display.title", &json!("a\u{0}b")).is_err());
    }

    #[test]
    fn values_are_normalized() {
        assert_eq!(
            validate("appearance.primary_color", &json!("#c8161d")).unwrap(),
            json!("#C8161D")
        );
        assert_eq!(
            validate("display.title", &json!("  年会 ")).unwrap(),
            json!("年会")
        );
    }

    #[test]
    fn scopes() {
        assert!(is_valid_scope("security") && is_valid_scope("display"));
        assert!(!is_valid_scope("secret"));
        assert_eq!(scope_of("data.recycle_keep_days"), Some("data"));
    }

    #[test]
    fn spin_range_cross_check() {
        assert!(check_spin_range(4, 6).is_ok());
        assert!(check_spin_range(7, 6).is_err());
    }
}
