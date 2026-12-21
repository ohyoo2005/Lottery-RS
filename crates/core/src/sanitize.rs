//! 帮助文章富文本清洗（§10.2-K：入库前 sanitize，防 XSS）。
//! 采用 ammonia 白名单：保留基础排版标签，剥离脚本、事件属性与 javascript: 链接。

use ammonia::Builder;
use std::collections::HashSet;

/// 清洗 HTML。输出只含白名单标签；链接强制 `rel="noopener noreferrer"`，且仅允许 http/https/mailto。
pub fn sanitize_html(input: &str) -> String {
    let tags: HashSet<&str> = [
        "p",
        "br",
        "b",
        "strong",
        "i",
        "em",
        "u",
        "ul",
        "ol",
        "li",
        "h1",
        "h2",
        "h3",
        "h4",
        "blockquote",
        "code",
        "pre",
        "a",
        "table",
        "thead",
        "tbody",
        "tr",
        "th",
        "td",
        "hr",
        "span",
    ]
    .into_iter()
    .collect();
    let schemes: HashSet<&str> = ["http", "https", "mailto"].into_iter().collect();
    Builder::default()
        .tags(tags)
        .url_schemes(schemes)
        .link_rel(Some("noopener noreferrer"))
        .clean(input)
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_scripts_handlers_and_js_urls() {
        let dirty = r#"<p onclick="x()">hi</p><script>alert(1)</script><a href="javascript:alert(1)">l</a><img src=x onerror=alert(1)>"#;
        let clean = sanitize_html(dirty);
        for bad in ["script", "onclick", "javascript:", "onerror", "<img"] {
            assert!(!clean.contains(bad), "{bad} 残留：{clean}");
        }
        assert!(clean.contains("hi"));
    }

    #[test]
    fn keeps_basic_formatting_and_safe_links() {
        let clean = sanitize_html(
            r#"<h2>标题</h2><ul><li><b>粗</b></li></ul><a href="https://example.com">x</a>"#,
        );
        assert!(clean.contains("<h2>标题</h2>") && clean.contains("<b>粗</b>"));
        assert!(clean.contains("https://example.com") && clean.contains("noopener"));
    }
}
