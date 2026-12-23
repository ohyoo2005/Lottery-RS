//! Excel 读写（FR-03：解析在 Rust 侧，calamine 读 / rust_xlsxwriter 写）。
//! 纯字节进出，不碰文件系统；只支持 .xlsx（E3005）。

use crate::constants::MAX_IMPORT_ROWS;
use crate::{CoreError, ErrorCode};
use calamine::{Data, Reader, Xlsx};
use rust_xlsxwriter::{Format, Workbook};
use std::io::Cursor;

/// 名单模板表头（顺序即导出列顺序）。
pub const HEADER_STAFF_NO: &str = "工号";
pub const HEADER_NAME: &str = "姓名";
pub const HEADER_DEPT: &str = "部门";
pub const HEADER_PHONE: &str = "手机号";
pub const HEADER_WEIGHT: &str = "权重";
pub const HEADER_TAGS: &str = "标签";
pub const TEMPLATE_HEADERS: [&str; 6] = [
    HEADER_STAFF_NO,
    HEADER_NAME,
    HEADER_DEPT,
    HEADER_PHONE,
    HEADER_WEIGHT,
    HEADER_TAGS,
];

/// 解析出的一行（全部转成文本，校验交给 `roster::validate_row`）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SheetRow {
    /// Excel 中的行号（表头为第 1 行，首个数据行为 2），用于错误定位。
    pub line: usize,
    pub staff_no: String,
    pub name: String,
    pub department: String,
    pub phone: String,
    pub weight: String,
    pub tags: String,
}

fn cell_text(d: &Data) -> String {
    match d {
        Data::Empty | Data::Error(_) => String::new(),
        Data::String(s) => s.trim().to_string(),
        // 工号/手机号常被 Excel 存成数值：整数不带 ".0"
        Data::Float(f) if f.fract() == 0.0 && f.abs() < 1e15 => format!("{}", *f as i64),
        Data::Float(f) => f.to_string(),
        Data::Int(i) => i.to_string(),
        Data::Bool(b) => b.to_string(),
        other => other.to_string(),
    }
}

fn bad_format() -> CoreError {
    CoreError::new(ErrorCode::ImportBadFormat)
}

/// 解析名单 xlsx 的第一个工作表。
/// - 非 xlsx / 损坏 → E3005；缺必需列（工号、姓名）→ E3001（附缺失列名）；
/// - 数据行（跳过整行为空的行）超过 [`MAX_IMPORT_ROWS`] → E3004。
pub fn parse_roster(bytes: &[u8]) -> Result<Vec<SheetRow>, CoreError> {
    let mut wb: Xlsx<_> = Xlsx::new(Cursor::new(bytes)).map_err(|_| bad_format())?;
    let name = wb.sheet_names().first().cloned().ok_or_else(bad_format)?;
    let range = wb.worksheet_range(&name).map_err(|_| bad_format())?;
    let mut rows = range.rows();
    let header: Vec<String> = rows
        .next()
        .map(|r| r.iter().map(cell_text).collect())
        .unwrap_or_default();
    let col = |h: &str| header.iter().position(|x| x == h);
    let missing: Vec<&str> = [HEADER_STAFF_NO, HEADER_NAME]
        .into_iter()
        .filter(|h| col(h).is_none())
        .collect();
    if !missing.is_empty() {
        return Err(CoreError::with_msg(
            ErrorCode::ImportColMissing,
            format!(
                "导入文件缺少必需列：{}。请下载最新模板，按模板表头重新填写。",
                missing.join("、")
            ),
        ));
    }
    let (c_no, c_name) = (col(HEADER_STAFF_NO), col(HEADER_NAME));
    let (c_dept, c_phone, c_weight, c_tags) = (
        col(HEADER_DEPT),
        col(HEADER_PHONE),
        col(HEADER_WEIGHT),
        col(HEADER_TAGS),
    );
    let get = |r: &[Data], c: Option<usize>| -> String {
        c.and_then(|i| r.get(i)).map(cell_text).unwrap_or_default()
    };
    let mut out = Vec::new();
    // calamine 的 range 从首个非空单元格起算；表头在 range 第 0 行，对应 Excel 行号需加起始偏移
    let base = range.start().map(|(r, _)| r as usize).unwrap_or(0) + 1;
    for (i, r) in rows.enumerate() {
        let row = SheetRow {
            line: base + 1 + i,
            staff_no: get(r, c_no),
            name: get(r, c_name),
            department: get(r, c_dept),
            phone: get(r, c_phone),
            weight: get(r, c_weight),
            tags: get(r, c_tags),
        };
        if row.staff_no.is_empty()
            && row.name.is_empty()
            && row.department.is_empty()
            && row.phone.is_empty()
            && row.weight.is_empty()
            && row.tags.is_empty()
        {
            continue;
        }
        out.push(row);
        if out.len() > MAX_IMPORT_ROWS {
            return Err(CoreError::with_msg(
                ErrorCode::ImportTooLarge,
                format!("单次最多导入 {MAX_IMPORT_ROWS} 行，请拆分文件后分批导入。"),
            ));
        }
    }
    Ok(out)
}

/// 防公式注入：以 = + - @ 制表符/回车开头的文本前置单引号，避免在 Excel 中被当作公式执行。
pub fn safe_text(s: &str) -> String {
    match s.chars().next() {
        Some('=' | '+' | '-' | '@' | '\t' | '\r') => format!("'{s}"),
        _ => s.to_string(),
    }
}

fn xerr<E>(_: E) -> CoreError {
    CoreError::new(ErrorCode::IoFailure)
}

/// 写一张单工作表 xlsx：首行表头加粗，其余全部按**文本**写入（手机号/工号不丢前导零），
/// 文本统一经过 [`safe_text`]。
pub fn write_table(
    sheet_name: &str,
    headers: &[&str],
    rows: &[Vec<String>],
    notes: Option<(&str, &[String])>,
) -> Result<Vec<u8>, CoreError> {
    let mut wb = Workbook::new();
    let bold = Format::new().set_bold();
    {
        let ws = wb.add_worksheet();
        ws.set_name(sheet_name).map_err(xerr)?;
        for (c, h) in headers.iter().enumerate() {
            ws.write_string_with_format(0, c as u16, *h, &bold)
                .map_err(xerr)?;
            ws.set_column_width(c as u16, 16).map_err(xerr)?;
        }
        for (r, row) in rows.iter().enumerate() {
            for (c, v) in row.iter().enumerate() {
                ws.write_string((r + 1) as u32, c as u16, safe_text(v))
                    .map_err(xerr)?;
            }
        }
    }
    if let Some((title, lines)) = notes {
        let ws = wb.add_worksheet();
        ws.set_name(title).map_err(xerr)?;
        for (i, l) in lines.iter().enumerate() {
            ws.write_string(i as u32, 0, l).map_err(xerr)?;
        }
        ws.set_column_width(0, 80).map_err(xerr)?;
    }
    wb.save_to_buffer().map_err(xerr)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(rows: &[[&str; 6]]) -> Vec<u8> {
        let data: Vec<Vec<String>> = rows
            .iter()
            .map(|r| r.iter().map(|s| s.to_string()).collect())
            .collect();
        write_table("名单", &TEMPLATE_HEADERS, &data, None).unwrap()
    }

    #[test]
    fn roundtrip_and_line_numbers() {
        let b = sample(&[
            ["E001", "张三", "研发部", "13800138000", "2", "骨干,新人"],
            ["", "", "", "", "", ""],
            ["E002", "李四", "", "", "", ""],
        ]);
        let rows = parse_roster(&b).unwrap();
        assert_eq!(rows.len(), 2, "整行空白被跳过");
        assert_eq!(rows[0].line, 2);
        assert_eq!(rows[1].line, 4);
        assert_eq!(rows[0].phone, "13800138000");
        assert_eq!(rows[1].staff_no, "E002");
    }

    #[test]
    fn non_xlsx_is_e3005() {
        for bad in [&b"hello"[..], &[][..], &b"PK\x03\x04junk"[..]] {
            assert_eq!(
                parse_roster(bad).unwrap_err().code,
                ErrorCode::ImportBadFormat
            );
        }
    }

    #[test]
    fn missing_required_columns_is_e3001_and_names_them() {
        let b = write_table("x", &["姓名", "部门"], &[], None).unwrap();
        let e = parse_roster(&b).unwrap_err();
        assert_eq!(e.code, ErrorCode::ImportColMissing);
        assert!(e.msg.contains("工号") && !e.msg.contains("姓名、"));
    }

    #[test]
    fn column_order_is_free_and_optional_columns_may_be_absent() {
        let b = write_table(
            "x",
            &["姓名", "工号"],
            &[vec!["张三".into(), "E1".into()]],
            None,
        )
        .unwrap();
        let r = parse_roster(&b).unwrap();
        assert_eq!((r[0].staff_no.as_str(), r[0].name.as_str()), ("E1", "张三"));
        assert!(r[0].phone.is_empty());
    }

    #[test]
    fn over_limit_is_e3004() {
        let rows: Vec<Vec<String>> = (0..MAX_IMPORT_ROWS + 1)
            .map(|i| vec![format!("E{i}"), "n".into()])
            .collect();
        let b = write_table("x", &["工号", "姓名"], &rows, None).unwrap();
        assert_eq!(
            parse_roster(&b).unwrap_err().code,
            ErrorCode::ImportTooLarge
        );
    }

    #[test]
    fn formula_injection_is_neutralized_on_write() {
        assert_eq!(safe_text("=1+1"), "'=1+1");
        assert_eq!(safe_text("@SUM"), "'@SUM");
        assert_eq!(safe_text("张三"), "张三");
        let b = write_table(
            "x",
            &["工号", "姓名"],
            &[vec!["E1".into(), "=cmd".into()]],
            None,
        )
        .unwrap();
        assert_eq!(parse_roster(&b).unwrap()[0].name, "'=cmd");
    }

    #[test]
    fn notes_sheet_is_not_parsed_as_data() {
        let notes = vec!["说明".to_string()];
        let b = write_table("名单", &TEMPLATE_HEADERS, &[], Some(("填写说明", &notes))).unwrap();
        assert!(parse_roster(&b).unwrap().is_empty());
    }
}
