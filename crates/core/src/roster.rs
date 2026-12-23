//! 名单域的纯校验规则（FR-03）：工号/姓名/手机号/权重/标签 + 敏感词命中。
//! 无任何 IO；导入与单条保存共用同一套规则，保证口径一致。

use crate::constants::{WEIGHT_MAX, WEIGHT_MIN};
use crate::{CoreError, ErrorCode};

pub const STAFF_NO_MAX: usize = 32;
pub const NAME_MAX: usize = 50;
pub const DEPT_MAX: usize = 50;
pub const TAG_MAX_COUNT: usize = 10;
pub const TAG_MAX_LEN: usize = 20;

/// 名单状态：0 正常 / 1 禁抽 / 2 已删除（回收站）。
pub const STATUS_NORMAL: i64 = 0;
pub const STATUS_BANNED: i64 = 1;
pub const STATUS_DELETED: i64 = 2;

/// 通过校验、已规范化的一条名单数据（手机号为规范化后的 11 位明文，仅在内存中短暂存在，红线 A2）。
#[derive(Clone, PartialEq, Eq)]
pub struct CleanRow {
    pub staff_no: String,
    pub name: String,
    pub department: String,
    pub phone: Option<String>,
    pub weight: i64,
    pub tags: Vec<String>,
}

// 手写 Debug：手机号不得出现在日志/断言输出里（红线 A2）
impl std::fmt::Debug for CleanRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CleanRow")
            .field("staff_no", &self.staff_no)
            .field("name", &self.name)
            .field("phone", &self.phone.as_ref().map(|_| "***"))
            .finish()
    }
}

/// 未经校验的原始字段（来自表格或表单）。
#[derive(Clone, Default)]
pub struct RawRow<'a> {
    pub staff_no: &'a str,
    pub name: &'a str,
    pub department: &'a str,
    pub phone: &'a str,
    pub weight: &'a str,
    pub tags: &'a str,
}

fn has_control(s: &str) -> bool {
    s.chars().any(|c| c.is_control())
}

/// 姓名、部门、标题类文字里不允许出现的符号：正常内容用不到，且常见于脚本/语句拼接。
pub const FORBIDDEN_TEXT_CHARS: &str = "<>;\"`\\{}=";

/// 是否含不允许的符号或控制字符。
pub fn has_forbidden_chars(s: &str) -> bool {
    s.chars()
        .any(|c| c.is_control() || FORBIDDEN_TEXT_CHARS.contains(c))
}

/// 工号只允许字母、数字、下划线、短横线和点。
pub fn is_valid_staff_no(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= STAFF_NO_MAX
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

/// 手机号规范化：去空格/横线，去掉 +86/86 前缀，必须是 1[3-9] 开头的 11 位数字。
pub fn normalize_phone(raw: &str) -> Result<String, String> {
    let mut s: String = raw
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-' && *c != '—')
        .collect();
    if let Some(rest) = s.strip_prefix("+86") {
        s = rest.to_string();
    } else if s.len() == 13 && s.starts_with("86") {
        s = s[2..].to_string();
    }
    let ok = s.len() == 11
        && s.chars().all(|c| c.is_ascii_digit())
        && s.starts_with('1')
        && matches!(s.as_bytes()[1], b'3'..=b'9');
    if ok {
        Ok(s)
    } else {
        Err("手机号应为 11 位大陆手机号，请修正后重试".to_string())
    }
}

/// 标签：中英文逗号/顿号/分号分隔，去重去空；≤10 个、每个 ≤20 字。
pub fn parse_tags(raw: &str) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for t in raw.split([',', '，', '、', ';', '；']) {
        let t = t.trim();
        if t.is_empty() || out.iter().any(|x| x == t) {
            continue;
        }
        if t.chars().count() > TAG_MAX_LEN || has_control(t) {
            return Err(format!("标签「{t}」过长或含非法字符（≤{TAG_MAX_LEN} 字）"));
        }
        out.push(t.to_string());
    }
    if out.len() > TAG_MAX_COUNT {
        return Err(format!("标签最多 {TAG_MAX_COUNT} 个，请精简后重试"));
    }
    Ok(out)
}

/// 权重：空 → 1；整数且 1–10。接受 Excel 数值单元格带来的 "3.0"。
pub fn parse_weight(raw: &str) -> Result<i64, String> {
    let t = raw.trim();
    if t.is_empty() {
        return Ok(1);
    }
    let v = t
        .parse::<i64>()
        .ok()
        .or_else(|| {
            t.parse::<f64>()
                .ok()
                .filter(|f| f.fract() == 0.0)
                .map(|f| f as i64)
        })
        .ok_or_else(|| format!("权重须为 {WEIGHT_MIN}–{WEIGHT_MAX} 的整数"))?;
    if (WEIGHT_MIN as i64..=WEIGHT_MAX as i64).contains(&v) {
        Ok(v)
    } else {
        Err(format!("权重须在 {WEIGHT_MIN}–{WEIGHT_MAX} 之间"))
    }
}

/// 校验并规范化一行。成功返回 `CleanRow`；失败返回面向用户的中文原因（含下一步）。
pub fn validate_row(raw: &RawRow<'_>) -> Result<CleanRow, String> {
    let staff_no = raw.staff_no.trim();
    if staff_no.is_empty() {
        return Err("工号不能为空，请补充".into());
    }
    if !is_valid_staff_no(staff_no) {
        return Err(format!(
            "工号只能包含字母、数字、“_ - .”，且不超过 {STAFF_NO_MAX} 位"
        ));
    }
    let name = raw.name.trim();
    if name.is_empty() {
        return Err("姓名不能为空，请补充".into());
    }
    if name.chars().count() > NAME_MAX || has_forbidden_chars(name) {
        return Err(format!(
            "姓名过长或含非法字符（≤{NAME_MAX} 字，不能含 < > ; \" = 等符号）"
        ));
    }
    let department = raw.department.trim();
    if department.chars().count() > DEPT_MAX || has_forbidden_chars(department) {
        return Err(format!(
            "部门过长或含非法字符（≤{DEPT_MAX} 字，不能含 < > ; \" = 等符号）"
        ));
    }
    let phone = match raw.phone.trim() {
        "" => None,
        p => Some(normalize_phone(p)?),
    };
    Ok(CleanRow {
        staff_no: staff_no.to_string(),
        name: name.to_string(),
        department: department.to_string(),
        phone,
        weight: parse_weight(raw.weight)?,
        tags: parse_tags(raw.tags)?,
    })
}

/// 敏感词命中检测：忽略大小写与空白；返回第一个命中的词。
pub fn find_sensitive<'a>(text: &str, words: &'a [String]) -> Option<&'a str> {
    let norm = |s: &str| -> String {
        s.chars()
            .filter(|c| !c.is_whitespace())
            .flat_map(char::to_lowercase)
            .collect()
    };
    let hay = norm(text);
    words
        .iter()
        .find(|w| {
            let n = norm(w);
            !n.is_empty() && hay.contains(&n)
        })
        .map(String::as_str)
}

/// 单条保存时的字段错误（E1001，指明字段）。
pub fn field_error(field: &str, reason: &str) -> CoreError {
    CoreError::with_msg(ErrorCode::InvalidParam, format!("「{field}」{reason}"))
}

/// 头像校验：≤ 64KB，且是完整的 JPEG 或 PNG（E3006）。前端负责压缩，这里只做边界校验。
/// 返回 MIME。
pub fn validate_photo(bytes: &[u8]) -> Result<&'static str, CoreError> {
    let bad = || CoreError::new(ErrorCode::PhotoInvalid);
    if bytes.is_empty() || bytes.len() > crate::constants::MAX_PHOTO_KB * 1024 {
        return Err(bad());
    }
    const PNG: &[u8] = &[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) && bytes.ends_with(&[0xFF, 0xD9]) {
        Ok("image/jpeg")
    } else if bytes.starts_with(PNG) && bytes.windows(4).rev().take(16).any(|w| w == b"IEND") {
        Ok("image/png")
    } else {
        Err(bad())
    }
}

/// 通用 LIKE 转义（配合 `ESCAPE '\'`），防止用户输入的 % _ 改变匹配语义。
pub fn like_escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw<'a>(no: &'a str, name: &'a str) -> RawRow<'a> {
        RawRow {
            staff_no: no,
            name,
            ..Default::default()
        }
    }

    #[test]
    fn phone_normalization() {
        assert_eq!(normalize_phone("138 0013-8000").unwrap(), "13800138000");
        assert_eq!(normalize_phone("+8613800138000").unwrap(), "13800138000");
        assert_eq!(normalize_phone("8613800138000").unwrap(), "13800138000");
        for bad in ["1380013800", "23800138000", "12800138000", "1380013800a"] {
            assert!(normalize_phone(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn weight_rules() {
        assert_eq!(parse_weight("").unwrap(), 1);
        assert_eq!(parse_weight("3.0").unwrap(), 3);
        assert_eq!(parse_weight(" 10 ").unwrap(), 10);
        for bad in ["0", "11", "2.5", "x", "-1"] {
            assert!(parse_weight(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn tags_are_split_deduped_and_limited() {
        assert_eq!(parse_tags("a,b，a、c;d").unwrap(), ["a", "b", "c", "d"]);
        assert!(parse_tags(&"x".repeat(21)).is_err());
        let many: Vec<String> = (0..11).map(|i| format!("t{i}")).collect();
        assert!(parse_tags(&many.join(",")).is_err());
        assert!(parse_tags("").unwrap().is_empty());
    }

    #[test]
    fn row_validation_requires_staff_no_and_name() {
        assert!(validate_row(&raw("", "张三")).unwrap_err().contains("工号"));
        assert!(validate_row(&raw("E1", " ")).unwrap_err().contains("姓名"));
        let ok = validate_row(&raw(" E1 ", " 张三 ")).unwrap();
        assert_eq!((ok.staff_no.as_str(), ok.name.as_str()), ("E1", "张三"));
        assert_eq!(ok.weight, 1);
        assert!(validate_row(&raw("E\u{0}1", "x")).is_err(), "控制字符拒绝");
    }

    #[test]
    fn debug_never_prints_phone() {
        let mut r = raw("E1", "张三");
        r.phone = "13800138000";
        let c = validate_row(&r).unwrap();
        assert!(!format!("{c:?}").contains("13800138000"));
    }

    #[test]
    fn sensitive_match_ignores_case_and_spaces() {
        let words = vec!["Bad Word".to_string(), "".to_string()];
        assert_eq!(
            find_sensitive("this is a badword!", &words),
            Some("Bad Word")
        );
        assert_eq!(find_sensitive("clean", &words), None);
    }

    #[test]
    fn photo_validation() {
        let mut jpg = vec![0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3];
        jpg.extend([0xFF, 0xD9]);
        assert_eq!(validate_photo(&jpg).unwrap(), "image/jpeg");
        assert!(
            validate_photo(&jpg[..jpg.len() - 1]).is_err(),
            "截断的 JPEG"
        );
        let mut png = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 9];
        png.extend(b"\0\0\0\0IEND\xAEB`\x82");
        assert_eq!(validate_photo(&png).unwrap(), "image/png");
        assert!(validate_photo(b"GIF89a").is_err());
        assert!(validate_photo(&[]).is_err());
        let mut big = vec![0xFF, 0xD8, 0xFF];
        big.resize(64 * 1024 + 1, 0);
        assert!(validate_photo(&big).is_err());
    }

    #[test]
    fn like_escape_neutralizes_wildcards() {
        assert_eq!(like_escape("a%b_c\\"), "a\\%b\\_c\\\\");
    }
}
