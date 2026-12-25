//! 首次运行的默认字典与使用说明（幂等；已有数据不覆盖，避免冲掉管理员的修改）。

use lottery_core::sanitize::sanitize_html;
use rusqlite::{params, Connection, OptionalExtension};

const PTYPES: &[(&str, &str)] = &[("0", "员工"), ("1", "嘉宾")];

/// 内置使用说明版本。内容随功能变化时必须 +1，老库才会更新未被人改过的内置文章。
const HELP_VERSION: i64 = 4;
const HELP_VERSION_KEY: &str = "help.builtin_version";
/// 版本 1 就有的标题：老库里缺少这些标题说明被管理员删掉了，升级时不再塞回去。
const HELP_V1_TITLES: &[&str] = &[
    "第一次使用：筹备流程总览",
    "名单导入与回收站",
    "手机号保护",
    "奖项库与活动",
    "禁止中奖与内定",
    "系统设置与字典",
];

const HELP: &[(&str, &str, &str)] = &[
    ("快速开始", "第一次使用：筹备流程总览",
     "<p>推荐直接打开左侧菜单的<b>抽奖配置</b>，按页面顶部的 8 个步骤从头到尾做一遍，每一步都可以点“上一步 / 下一步”来回修改。前五步是必填项，没完成时不能往后走；第 6、7 步有默认设置，可以直接跳过：</p><ol><li>导入名单</li><li>建立奖项</li><li>创建活动</li><li>奖项名额（把奖项绑定到活动并填数量）</li><li>名单池（哪些人参加本场抽奖）</li><li>中奖规则（可选）</li><li>大屏与声音</li><li>开始抽奖</li></ol><p>也可以分别从“名单管理”“奖项管理”“活动管理”菜单里做同样的事。第 8 步和“抽奖控制台”是同一个页面。</p>"),
    ("快速开始", "开始抽奖：现场操作步骤",
     "<p>进入<b>抽奖控制台</b>（或抽奖配置第 8 步），选择活动。页面顶部的<b>下一步提示</b>会告诉你现在该点哪个按钮：</p><ol><li><b>激活活动</b>（只需一次）。</li><li><b>新建轮次</b>：选奖项和每批抽取人数。一个奖项只建一个轮次，建过的奖项不会再出现在下拉框里。</li><li><b>开始本轮</b>：固定参与名单、公示公平码并投屏。</li><li><b>抽取一批</b>：每点一次抽一批。</li><li><b>公布完毕</b>：系统先自动复算校验，通过后结果生效。要提前结束或作废，在下方表格先点<b>收束本轮</b>，再确认或作废。</li></ol><p><b>投屏</b>：检测到第二块屏幕（系统设为“扩展”）时，大屏自动在第二块屏幕全屏打开；只有一块屏幕时会先询问是否在本屏放映（空格抽取、Esc 退出）。“复制”模式算一块屏幕，观众看到的就是本屏。</p><p><b>中奖榜单</b>：点“大屏显示中奖榜单”，按奖项轮播全场已确认的中奖人。</p><p>有人弃奖或提前结束留下名额时，回到控制台对已结束的轮次点<b>补抽</b>。</p><p>异常退出后再次打开控制台，会提示仍在“开奖中”的轮次，由你决定继续抽取还是收束；已经抽出的结果不会丢失。</p>"),
    ("快速开始", "抽奖品玩法（含“谢谢参与”）",
     "<p>让上场的人自己抽：签里是奖项和“谢谢参与”，每人一次，抽走的签不放回。</p><ol><li>控制台点<b>开始“抽奖品”</b>：勾选奖项（已建过轮次的不能选），填空签数量。例如 50 人上场、10 个奖品，空签填 40；填 0 表示人人有奖直到抽完。</li><li>向现场说明规则和张数。</li><li>选上场的人（输入工号或姓名），点<b>让他抽奖</b>。</li><li>抽完或要停止时点<b>结束本场</b>，结果生效后即可领奖；现场需要重来时点<b>作废本场</b>并填写理由。</li></ol><p>盘面样式跟随活动的抽奖模式（大转盘、九宫格、老虎机）。扇区和格子按剩余签数分配。开场时公示公平码，结束后公开种子可复算。本玩法不支持指定中奖人；已经中过奖的人默认不能参加。</p>"),
    ("快速开始", "中奖核验、复算与报告",
     "<p><b>中奖核验</b>：扫码或输入确认码查到中奖记录后核销领奖；弃奖、作废需要填写理由；可导出中奖台账和未领取清单。</p><p><b>复算验证</b>：在抽奖控制台对已抽取的轮次点“复算验证”，系统用种子和名单池快照重新计算一遍，与落库记录逐次比对。“整场复算校验”一次检查本活动所有轮次。</p><p>“中奖核验”和“抽奖回看”都可以按活动<b>导出公平性报告</b>（HTML），对外公示开奖规则与验证方法；“审计日志”记录了关键操作，并带防篡改校验链。</p>"),
    ("名单", "名单导入与回收站",
     "<h2>导入名单</h2><p>仅支持 .xlsx，请先下载模板。工号、姓名必填，工号全库唯一。单次最多 2 万行。</p><p>导入后若有错误行，可下载错误行文件，按其中的“原文件行号”回到原文件修正，再重新导入。</p><p>现场临时来人可用“现场登记”。</p><h2>回收站</h2><p>删除的人员先进入回收站，可恢复。曾有中奖、名单快照或策略记录的人员不能彻底删除。</p><h2>禁抽</h2><p>被设为“禁抽”的人员即使在名单池里，冻结名单池时也会自动排除。</p>"),
    ("名单", "手机号保护",
     "<p>手机号加密保存，界面只显示 138****5678 形式。导出默认也是掩码；导出明文需要额外权限，并且每次都会写入审计日志。</p>"),
    ("奖项与活动", "奖项库与活动",
     "<p>奖项库是全局的；活动通过“绑定”选用奖项并设置数量。已有有效中奖记录的奖项不能解绑。活动状态：草稿 → 进行中 ⇄ 暂停 → 已结束 → 已归档。只有“进行中”的活动可以开奖。</p>"),
    ("策略", "禁止中奖与内定",
     "<p><b>禁止中此奖</b>：指定人员不会抽中该奖项。<b>内定</b>：需要专用权限并必须填写理由；所有内定都会写入审计日志并在公平性报告中披露，无法隐藏。内定人员必须在本活动名单池里；如果按轮次的重复中奖策略抽不到他（例如“活动内唯一”而他已中过别的奖），冻结名单池时会提示，不会悄悄跳过。同一奖项每位内定人员只指定一次。</p>"),
    ("系统", "系统设置与字典",
     "<p>设置页可调整主题、大屏显示、声音与背景图、安全与数据策略；修改设置仅限管理员。关闭主窗口时可选择最小化到托盘或退出。字典用于维护人员类型等下拉选项；敏感词命中的姓名、部门、标签将无法保存或导入。</p>"),
    ("系统", "账号、角色与权限",
     "<p>在“用户与角色”里新建账号。内置角色：管理员（全部权限）、操作员（筹备和现场抽奖，不能改系统设置、管理账号、恢复备份或重置数据）、审计员（只读与复算校验）。内置角色的权限随软件版本更新，不能手工修改；需要不同组合时请新建自定义角色。</p><p>连续输错密码 5 次（含修改密码时输错旧密码）账号锁定 10 分钟。</p>"),
    ("系统", "备份、恢复与数据重置",
     "<p>在“运维与备份”里可以创建备份（可加密，请牢记口令，丢失无法找回）、从备份恢复、导出诊断包。恢复和重置之前系统会自动先做一份保护备份。</p><p><b>数据重置</b>需要管理员密码；还有轮次处于开奖中或待确认时不能重置。</p><p>出现问题需要找维护人员时，请导出诊断包交给对方。</p>"),
];

pub fn ensure_defaults(conn: &Connection, now: i64) -> crate::error::Result<()> {
    for (i, (code, name)) in PTYPES.iter().enumerate() {
        conn.execute(
            "INSERT OR IGNORE INTO dict_item(dtype, code, name, sort_order, is_enabled) VALUES ('ptype',?1,?2,?3,1)",
            params![code, name, i as i64],
        )?;
    }
    ensure_help(conn, now)
}

/// 空库写入全部内置说明；旧版本的库只更新 `updated_by='system'`（没人改过）的文章并补充新增文章。
fn ensure_help(conn: &Connection, now: i64) -> crate::error::Result<()> {
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM help_article", [], |r| r.get(0))?;
    let seen: i64 = conn
        .query_row(
            "SELECT CAST(value AS INTEGER) FROM setting WHERE key=?1",
            params![HELP_VERSION_KEY],
            |r| r.get(0),
        )
        .optional()?
        .unwrap_or(1);
    if n > 0 && seen >= HELP_VERSION {
        return Ok(());
    }
    for (i, (cat, title, html)) in HELP.iter().enumerate() {
        let content = sanitize_html(html);
        let exists: Option<i64> = conn
            .query_row(
                "SELECT id FROM help_article WHERE title=?1 LIMIT 1",
                params![title],
                |r| r.get(0),
            )
            .optional()?;
        if exists.is_some() {
            conn.execute(
                "UPDATE help_article SET category=?1, content=?2, sort_order=?3, updated_at=?4
                 WHERE title=?5 AND updated_by='system'",
                params![cat, content, i as i64, now, title],
            )?;
        } else if n == 0 || !HELP_V1_TITLES.contains(title) {
            conn.execute(
                "INSERT INTO help_article(category, title, content, sort_order, updated_by, updated_at)
                 VALUES (?1,?2,?3,?4,'system',?5)",
                params![cat, title, content, i as i64, now],
            )?;
        }
    }
    conn.execute(
        "INSERT INTO setting(key, value, updated_by, updated_at) VALUES (?1,?2,'system',?3)
         ON CONFLICT(key) DO UPDATE SET value=excluded.value, updated_at=excluded.updated_at",
        params![HELP_VERSION_KEY, HELP_VERSION.to_string(), now],
    )?;
    Ok(())
}
