//! 大屏样式 Schema 与三层优先级（设计文档 §17.2.3，PV-21/PV-29）：活动样式 > 预设 > 默认。
//!
//! 写入时在 Rust 侧做字段级校验（未知字段、非法颜色、过长标题、对比度不足都会被拒），
//! 读取给大屏时由 Rust 解析成完整样式，前端只负责渲染。

use crate::error::{CoreError, ErrorCode};
use serde_json::{json, Map, Value};

const KEYS: &[&str] = &[
    "preset",
    "background",
    "textColor",
    "accent",
    "title",
    "showSeedHash",
];

/// 内置预设：(名称, 背景, 文字, 强调色)。
pub const PRESETS: &[(&str, &str, &str, &str)] = &[
    ("festive", "#7a0c0c", "#ffe9b0", "#ffc53d"),
    ("tech", "#0b1d3a", "#e6f4ff", "#40a9ff"),
    ("minimal", "#fafafa", "#262626", "#1677ff"),
];

const DEFAULT: (&str, &str, &str) = ("#7a0c0c", "#ffe9b0", "#ffc53d");

fn bad(msg: impl Into<String>) -> CoreError {
    CoreError::with_msg(ErrorCode::InvalidParam, msg)
}

fn is_color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit())
}

fn lum(hex: &str) -> f64 {
    let c = |i: usize| {
        let v = u8::from_str_radix(&hex[i..i + 2], 16).unwrap_or(0) as f64 / 255.0;
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * c(1) + 0.7152 * c(3) + 0.0722 * c(5)
}

/// WCAG 对比度。
pub fn contrast(a: &str, b: &str) -> f64 {
    let (x, y) = (lum(a), lum(b));
    let (hi, lo) = if x > y { (x, y) } else { (y, x) };
    (hi + 0.05) / (lo + 0.05)
}

/// 校验活动样式（写入前调用）。空对象合法（全部用预设/默认）。
pub fn validate(v: &Value) -> Result<(), CoreError> {
    let o = v
        .as_object()
        .ok_or_else(|| bad("样式必须是对象，请刷新页面后重试。"))?;
    for (k, val) in o {
        if !KEYS.contains(&k.as_str()) {
            return Err(bad(format!("样式里有不支持的项「{k}」，请删除后重试。")));
        }
        match (k.as_str(), val) {
            ("background" | "textColor" | "accent", Value::String(s)) if is_color(s) => {}
            ("background" | "textColor" | "accent", _) => {
                return Err(bad(format!(
                    "「{k}」需要是 #RRGGBB 格式的颜色，如 #7a0c0c。"
                )))
            }
            ("title", Value::String(s)) if s.chars().count() <= 60 => {}
            ("title", _) => return Err(bad("标题需为 60 字以内的文字。")),
            ("showSeedHash", Value::Bool(_)) => {}
            ("showSeedHash", _) => return Err(bad("“显示种子哈希”只能是开或关。")),
            ("preset", Value::String(s)) if PRESETS.iter().any(|p| p.0 == s) => {}
            ("preset", _) => return Err(bad("预设不存在，请从列表中选择。")),
            _ => {}
        }
    }
    let r = resolve(v);
    let (bg, fg) = (
        r["background"].as_str().unwrap_or(DEFAULT.0),
        r["textColor"].as_str().unwrap_or(DEFAULT.1),
    );
    if contrast(bg, fg) < 3.0 {
        return Err(bad(
            "文字与背景颜色太接近，大屏上会看不清，请拉开明暗差距（对比度至少 3:1）。",
        ));
    }
    Ok(())
}

/// 解析成完整样式：活动值 > 预设 > 默认。输入已通过 `validate`；未通过校验的字段回落默认，绝不信任。
pub fn resolve(v: &Value) -> Value {
    let empty = Map::new();
    let o = v.as_object().unwrap_or(&empty);
    let preset = o
        .get("preset")
        .and_then(|p| p.as_str())
        .and_then(|n| PRESETS.iter().find(|p| p.0 == n));
    let pick = |k: &str, idx: usize, d: &'static str| -> String {
        o.get(k)
            .and_then(|x| x.as_str())
            .filter(|s| is_color(s))
            .map(str::to_string)
            .unwrap_or_else(|| {
                preset
                    .map(|p| match idx {
                        1 => p.1,
                        2 => p.2,
                        _ => p.3,
                    })
                    .unwrap_or(d)
                    .to_string()
            })
    };
    json!({
        "preset": preset.map(|p| p.0).unwrap_or(""),
        "background": pick("background", 1, DEFAULT.0),
        "textColor": pick("textColor", 2, DEFAULT.1),
        "accent": pick("accent", 3, DEFAULT.2),
        "title": o.get("title").and_then(|x| x.as_str()).map(|s| s.chars().take(60).collect::<String>()).unwrap_or_default(),
        "showSeedHash": o.get("showSeedHash").and_then(|x| x.as_bool()).unwrap_or(true),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_layer_priority() {
        let r = resolve(&json!({"preset": "tech", "accent": "#112233"}));
        assert_eq!(r["background"], "#0b1d3a"); // 预设
        assert_eq!(r["accent"], "#112233"); // 活动覆盖预设
        assert_eq!(resolve(&json!({}))["background"], DEFAULT.0); // 默认
        assert_eq!(
            resolve(&json!({"background": "red"}))["background"],
            DEFAULT.0
        );
    }

    #[test]
    fn validation_rules() {
        assert!(validate(&json!({})).is_ok());
        assert!(validate(&json!({"preset": "minimal"})).is_ok());
        assert!(validate(&json!({"foo": 1})).is_err());
        assert!(validate(&json!({"accent": "blue"})).is_err());
        assert!(validate(&json!({"title": "字".repeat(61)})).is_err());
        assert!(validate(&json!({"preset": "none"})).is_err());
        // 对比度不足
        assert!(validate(&json!({"background": "#101010", "textColor": "#151515"})).is_err());
        assert!(validate(&json!([1])).is_err());
    }
}
