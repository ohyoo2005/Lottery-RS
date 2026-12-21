//! 首次运行的默认字典与使用说明（幂等；已有数据不覆盖，避免冲掉管理员的修改）。

use lottery_core::sanitize::sanitize_html;
use rusqlite::{params, Connection};

const PTYPES: &[(&str, &str)] = &[("0", "员工"), ("1", "嘉宾")];

const HELP: &[(&str, &str, &str)] = &[
    ("快速开始", "第一次使用：筹备流程总览",
     "<h2>筹备流程</h2><ol><li>在「名单」导入参与人员（先下载模板）。</li><li>在「奖项」建立奖品库。</li><li>在「活动」创建活动，绑定奖项与数量，并把名单加入活动。</li><li>需要时在「策略」设置禁止中奖或内定（内定会在公平性报告中公开）。</li><li>检查无误后激活活动。</li></ol>"),
    ("名单", "名单导入与回收站",
     "<h2>导入名单</h2><p>仅支持 .xlsx。工号、姓名必填，工号全库唯一。单次最多 2 万行。</p><p>导入后若有错误行，可下载错误行文件，按其中的“原文件行号”回到原文件修正，再重新导入。</p><h2>回收站</h2><p>删除的人员先进入回收站，可恢复。曾有中奖、名单快照或策略记录的人员不能彻底删除。</p>"),
    ("名单", "手机号保护",
     "<p>手机号加密保存，界面只显示 138****5678 形式。导出默认也是掩码；导出明文需要额外权限，并且每次都会写入审计日志。</p>"),
    ("奖项与活动", "奖项库与活动",
     "<p>奖项库是全局的；活动通过“绑定”选用奖项并设置数量。已有有效中奖记录的奖项不能解绑。活动状态：草稿 → 进行中 ⇄ 暂停 → 已结束 → 已归档。</p>"),
    ("策略", "禁止中奖与内定",
     "<p><b>禁止中此奖</b>：指定人员不会抽中该奖项。<b>内定</b>：需要专用权限并必须填写理由；所有内定都会写入审计日志并在公平性报告中披露，无法隐藏。</p>"),
    ("系统", "系统设置与字典",
     "<p>设置页可调整主题、大屏显示、安全与数据策略。字典用于维护人员类型等下拉选项；敏感词命中的姓名、部门、标签将无法保存或导入。</p>"),
];

pub fn ensure_defaults(conn: &Connection, now: i64) -> crate::error::Result<()> {
    for (i, (code, name)) in PTYPES.iter().enumerate() {
        conn.execute(
            "INSERT OR IGNORE INTO dict_item(dtype, code, name, sort_order, is_enabled) VALUES ('ptype',?1,?2,?3,1)",
            params![code, name, i as i64],
        )?;
    }
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM help_article", [], |r| r.get(0))?;
    if n == 0 {
        for (i, (cat, title, html)) in HELP.iter().enumerate() {
            conn.execute(
                "INSERT INTO help_article(category, title, content, sort_order, updated_by, updated_at)
                 VALUES (?1,?2,?3,?4,'system',?5)",
                params![cat, title, sanitize_html(html), i as i64, now],
            )?;
        }
    }
    Ok(())
}
