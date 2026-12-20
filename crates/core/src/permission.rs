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
    ("backup:manage", &["backup:export", "backup:restore"]),
    ("dict:manage", &["dict:edit"]),
    ("sensitive:manage", &["sensitive:edit"]),
    ("system:setting", &["setting:edit"]),
];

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
            3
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
