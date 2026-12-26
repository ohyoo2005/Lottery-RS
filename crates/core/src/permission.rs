//! 权限码与继承规则（设计文档 §12.2，FR-02）。共 53 个。
//!
//! 继承：页面级（`*:manage` / `system:setting`）自动涵盖其按钮级权限；
//! 敏感权限**不参与继承**，必须显式授予。

/// 全部权限码（权威清单；前端常量由此生成，禁止手写）。
pub const ALL_PERMISSIONS: &[&str] = &[
    // 抽奖
    "lottery:draw",
    "lottery:control",
    "display:control",
    // 奖项
    "prize:manage",
    "prize:create",
    "prize:edit",
    "prize:delete",
    // 名单
    "participant:manage",
    "participant:create",
    "participant:edit",
    "participant:delete",
    "participant:import",
    "participant:export",
    // 记录与核验
    "record:view",
    "record:export",
    "record:claim",
    "record:void",
    "record:forfeit",
    // 活动
    "activity:create",
    "activity:edit",
    "activity:delete",
    "activity:draw",
    "activity:export",
    "activity:archive",
    // 策略
    "strategy:config",
    "strategy:edit",
    "strategy:fixed",
    // 用户角色
    "user:manage",
    "user:create",
    "user:edit",
    "user:delete",
    "user:reset",
    "role:manage",
    "role:view",
    // 备份重置
    "backup:manage",
    "backup:export",
    "backup:restore",
    "backup:clear",
    "system:reset",
    // 设置配置
    "system:setting",
    "setting:edit",
    "dict:manage",
    "dict:edit",
    "sensitive:manage",
    "sensitive:edit",
    "help:edit",
    "menu:manage",
    // 审计运维
    "log:view",
    "audit:verify",
    "ops:view",
    "ops:operate",
    // 资产与迁移
    "export:plain_phone",
    "migrate:run",
];

/// 不参与继承、必须显式授予的敏感权限。
pub const NON_INHERITABLE: &[&str] = &[
    "record:claim",
    "record:void",
    "record:forfeit",
    "export:plain_phone",
    "strategy:fixed",
    "system:reset",
    "backup:clear",
    "backup:restore",
];

/// 页面级权限 → 其涵盖的按钮级权限。
const INHERITS: &[(&str, &[&str])] = &[
    (
        "prize:manage",
        &["prize:create", "prize:edit", "prize:delete"],
    ),
    (
        "participant:manage",
        &[
            "participant:create",
            "participant:edit",
            "participant:delete",
            "participant:import",
            "participant:export",
        ],
    ),
    (
        "user:manage",
        &["user:create", "user:edit", "user:delete", "user:reset"],
    ),
    ("role:manage", &["role:view"]),
    ("backup:manage", &["backup:export"]),
    ("dict:manage", &["dict:edit"]),
    ("sensitive:manage", &["sensitive:edit"]),
    ("system:setting", &["setting:edit"]),
];

/// 权限码的中文名称（用于“权限不足”提示与角色配置页，PV-08）。
/// 保留但当前没有任何功能使用的权限码：权限清单仍完整（设计 §12.2），
/// 角色编辑界面不列出它们，免得管理员勾了却没有任何效果。
pub const RESERVED_PERMISSIONS: &[&str] = &[
    "display:control",
    "activity:export",
    "strategy:edit",
    "backup:clear",
    "menu:manage",
    "ops:operate",
];

pub fn permission_label(code: &str) -> &'static str {
    match code {
        "lottery:draw" => "执行抽奖",
        "lottery:control" => "抽奖控制台",
        "display:control" => "大屏控制",
        "prize:manage" => "奖项管理",
        "prize:create" => "新增奖项",
        "prize:edit" => "编辑奖项",
        "prize:delete" => "删除奖项",
        "participant:manage" => "名单管理",
        "participant:create" => "新增人员",
        "participant:edit" => "编辑人员",
        "participant:delete" => "删除人员",
        "participant:import" => "导入名单",
        "participant:export" => "导出名单",
        "record:view" => "查看中奖记录",
        "record:export" => "导出中奖记录",
        "record:claim" => "核销领奖",
        "record:void" => "作废中奖记录",
        "record:forfeit" => "登记弃奖",
        "activity:create" => "新建活动",
        "activity:edit" => "编辑活动",
        "activity:delete" => "删除活动",
        "activity:draw" => "激活/结束活动",
        "activity:export" => "导出活动结果",
        "activity:archive" => "归档活动",
        "strategy:config" => "抽奖策略配置",
        "strategy:edit" => "编辑抽奖策略",
        "strategy:fixed" => "设置内定",
        "user:manage" => "用户管理",
        "user:create" => "新增用户",
        "user:edit" => "编辑用户",
        "user:delete" => "删除用户",
        "user:reset" => "重置用户密码",
        "role:manage" => "角色管理",
        "role:view" => "查看角色",
        "backup:manage" => "备份管理",
        "backup:export" => "导出备份",
        "backup:restore" => "恢复备份",
        "backup:clear" => "清理备份",
        "system:reset" => "重置系统数据",
        "system:setting" => "系统设置",
        "setting:edit" => "修改设置",
        "dict:manage" => "字典管理",
        "dict:edit" => "编辑字典",
        "sensitive:manage" => "敏感词管理",
        "sensitive:edit" => "编辑敏感词",
        "help:edit" => "编辑使用说明",
        "menu:manage" => "菜单管理",
        "log:view" => "查看操作日志",
        "audit:verify" => "校验审计链",
        "ops:view" => "查看运维信息",
        "ops:operate" => "运维操作",
        "export:plain_phone" => "导出明文手机号",
        "migrate:run" => "数据迁移",
        _ => "该操作",
    }
}

/// 校验权限码是否合法（防止角色表里混入拼写错误的码）。
pub fn is_valid_permission(code: &str) -> bool {
    ALL_PERMISSIONS.contains(&code)
}

/// `granted` 是否满足 `required`（含继承；敏感权限须显式授予）。
pub fn has_permission<S: AsRef<str>>(granted: &[S], required: &str) -> bool {
    if granted.iter().any(|g| g.as_ref() == required) {
        return true;
    }
    if NON_INHERITABLE.contains(&required) {
        return false;
    }
    INHERITS.iter().any(|(page, children)| {
        children.contains(&required) && granted.iter().any(|g| g.as_ref() == *page)
    })
}

/// 展开继承后的**有效权限**（去重、按权威清单顺序）。前端按钮显隐只用它，
/// 从而不必在前端重复实现继承规则。未知权限码被丢弃（fail closed）。
pub fn effective_permissions<S: AsRef<str>>(granted: &[S]) -> Vec<&'static str> {
    ALL_PERMISSIONS
        .iter()
        .copied()
        .filter(|p| has_permission(granted, p))
        .collect()
}

/// 内置角色的默认权限集（`is_system=1`，不可删）。
pub fn builtin_role_permissions(code: &str) -> Option<Vec<&'static str>> {
    match code {
        "admin" => Some(ALL_PERMISSIONS.to_vec()),
        // 操作员：筹备/现场/领奖全流程；缺省无内定、无审计链校验、无重置/恢复/迁移、无用户角色管理
        "operator" => {
            const DENY: &[&str] = &[
                "strategy:fixed",
                "audit:verify",
                "system:reset",
                "backup:clear",
                "backup:restore",
                "export:plain_phone",
                "migrate:run",
                "menu:manage",
                "user:manage",
                "user:create",
                "user:edit",
                "user:delete",
                "user:reset",
                "role:manage",
                "role:view",
                "system:setting",
                // 页面权限之下的“修改设置”一并收回：操作员误改安全/备份设置会影响整机运行
                "setting:edit",
                "ops:operate",
            ];
            Some(
                ALL_PERMISSIONS
                    .iter()
                    .copied()
                    .filter(|p| !DENY.contains(p))
                    .collect(),
            )
        }
        // 审计员：只读 + 审计链校验，不能改任何数据
        "auditor" => Some(vec![
            "record:view",
            "log:view",
            "audit:verify",
            "ops:view",
            "role:view",
        ]),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn there_are_53_unique_permissions() {
        assert_eq!(ALL_PERMISSIONS.len(), 53);
        let set: HashSet<_> = ALL_PERMISSIONS.iter().collect();
        assert_eq!(set.len(), 53);
    }

    #[test]
    fn every_permission_has_a_chinese_label() {
        for p in ALL_PERMISSIONS {
            let l = permission_label(p);
            assert_ne!(l, "该操作", "{p} 缺少中文名称");
            assert!(
                l.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)),
                "{p}"
            );
        }
        assert_eq!(permission_label("bogus"), "该操作");
    }

    #[test]
    fn page_permission_covers_buttons() {
        let g = ["participant:manage"];
        assert!(has_permission(&g, "participant:import"));
        assert!(has_permission(&g, "participant:delete"));
        assert!(!has_permission(&g, "prize:create"));
    }

    #[test]
    fn sensitive_permissions_never_inherit() {
        // 即便拥有最高页面级权限，也不得隐式获得敏感权限
        let g = [
            "backup:manage",
            "participant:manage",
            "system:setting",
            "lottery:control",
        ];
        for p in NON_INHERITABLE {
            assert!(!has_permission(&g, p), "{p} 不应被继承");
        }
        assert!(has_permission(&["strategy:fixed"], "strategy:fixed"));
    }

    #[test]
    fn button_permission_does_not_grant_page() {
        assert!(!has_permission(&["prize:create"], "prize:manage"));
    }

    #[test]
    fn inheritance_tables_only_reference_valid_codes() {
        for p in NON_INHERITABLE {
            assert!(is_valid_permission(p), "{p}");
        }
        for (page, kids) in INHERITS {
            assert!(is_valid_permission(page), "{page}");
            for k in *kids {
                assert!(is_valid_permission(k), "{k}");
                assert!(!NON_INHERITABLE.contains(k), "{k} 敏感权限不得出现在继承表");
            }
        }
    }

    #[test]
    fn effective_permissions_expand_inheritance_but_not_sensitive() {
        let eff = effective_permissions(&["participant:manage", "record:claim", "bogus:code"]);
        assert!(eff.contains(&"participant:manage") && eff.contains(&"participant:import"));
        assert!(eff.contains(&"record:claim"), "显式授予的敏感权限保留");
        assert!(!eff.contains(&"record:void") && !eff.contains(&"bogus:code"));
        assert_eq!(
            effective_permissions(&["backup:manage"])
                .iter()
                .filter(|p| p.starts_with("backup:"))
                .count(),
            2,
            "backup:manage 只涵盖 manage+export，恢复需显式授予"
        );
        assert!(effective_permissions::<&str>(&[]).is_empty());
    }

    #[test]
    fn builtin_roles_are_valid_and_scoped() {
        for role in ["admin", "operator", "auditor"] {
            let ps = builtin_role_permissions(role).unwrap();
            assert!(ps.iter().all(|p| is_valid_permission(p)), "{role}");
        }
        let op = builtin_role_permissions("operator").unwrap();
        assert!(!op.contains(&"strategy:fixed") && !op.contains(&"audit:verify"));
        let au = builtin_role_permissions("auditor").unwrap();
        assert!(au.contains(&"audit:verify") && !au.iter().any(|p| p.contains("edit")));
        assert!(builtin_role_permissions("nobody").is_none());
    }
}
