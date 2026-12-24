//! 首次运行种子数据：内置角色（admin / operator / auditor，`is_system=1` 不可删）。

use crate::error::Result;
use lottery_core::permission::builtin_role_permissions;
use rusqlite::{params, Connection};

const BUILTIN_ROLES: &[(&str, &str, &str)] = &[
    ("admin", "超级管理员", "拥有全部权限"),
    ("operator", "操作员", "筹备、现场抽奖与领奖核验"),
    (
        "auditor",
        "审计员",
        "只读查看与审计链校验，不能修改任何数据",
    ),
];

/// 幂等。内置角色的权限不允许在界面修改（`users` 层拒绝），因此每次启动按当前版本同步，
/// 使升级后的权限收紧/新增权限能落到已有库上；自定义角色不受影响。返回新插入的角色数。
pub fn ensure_builtin_roles(conn: &Connection) -> Result<usize> {
    let mut inserted = 0;
    for (code, name, remark) in BUILTIN_ROLES {
        let perms = builtin_role_permissions(code).unwrap_or_default();
        let json = serde_json::to_string(&perms).unwrap_or_else(|_| "[]".to_string());
        inserted += conn.execute(
            "INSERT OR IGNORE INTO role(code, name, permissions, remark, is_system)
             VALUES (?1, ?2, ?3, ?4, 1)",
            params![code, name, json, remark],
        )?;
        conn.execute(
            "UPDATE role SET permissions=?2 WHERE code=?1 AND is_system=1 AND permissions<>?2",
            params![code, json],
        )?;
    }
    Ok(inserted)
}
