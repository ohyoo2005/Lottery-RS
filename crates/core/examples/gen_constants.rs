//! 生成前端常量（设计文档 §12.1 “单源机制”）。
//!
//! 用法：
//!   cargo run -p lottery-core --example gen_constants          # 写入 ui/src/gen/
//!   cargo run -p lottery-core --example gen_constants -- --check  # CI：与现有文件比对，不一致则非零退出
//!
//! 输出（禁止手改）：`ui/src/gen/constants.json`、`ui/src/gen/constants.ts`。
//! 偏离说明（PV-09）：设计文档写作 build.rs 生成；build script 无法依赖本 crate 自身，
//! 故改用 example + CI diff 校验，效果等价（前端常量与 Rust 源 diff = 0）。

use lottery_core::constants as c;
use lottery_core::permission::{ALL_PERMISSIONS, NON_INHERITABLE};
use lottery_core::ErrorCode;
use serde::Serialize;
use std::path::PathBuf;

#[derive(Serialize)]
struct ErrEntry {
    code: &'static str,
    name: String,
    msg: &'static str,
}

#[derive(Serialize)]
struct Limits {
    max_import_rows: usize,
    max_photo_kb: usize,
    max_batch: u32,
    weight_min: u32,
    weight_max: u32,
    pwd_min_length: usize,
    login_fail_lock_count: u32,
    login_fail_lock_secs: u64,
    session_ttl_ms: i64,
    claim_code_len: usize,
    claim_code_alphabet: &'static str,
    algo_ver: &'static str,
}

#[derive(Serialize)]
struct Constants {
    errors: Vec<ErrEntry>,
    permissions: &'static [&'static str],
    non_inheritable_permissions: &'static [&'static str],
    limits: Limits,
}

fn build() -> Constants {
    Constants {
        errors: ErrorCode::ALL
            .iter()
            .map(|e| ErrEntry {
                code: e.code(),
                name: format!("{e:?}"),
                msg: e.default_msg(),
            })
            .collect(),
        permissions: ALL_PERMISSIONS,
        non_inheritable_permissions: NON_INHERITABLE,
        limits: Limits {
            max_import_rows: c::MAX_IMPORT_ROWS,
            max_photo_kb: c::MAX_PHOTO_KB,
            max_batch: c::MAX_BATCH,
            weight_min: c::WEIGHT_MIN,
            weight_max: c::WEIGHT_MAX,
            pwd_min_length: c::PWD_MIN_LENGTH,
            login_fail_lock_count: c::LOGIN_FAIL_LOCK_COUNT,
            login_fail_lock_secs: c::LOGIN_FAIL_LOCK_SECS,
            session_ttl_ms: c::SESSION_TTL_MS,
            claim_code_len: c::CLAIM_CODE_LEN,
            claim_code_alphabet: c::CLAIM_CODE_ALPHABET,
            algo_ver: c::ALGO_VER,
        },
    }
}

fn json_str(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_default()
}

fn render_ts(k: &Constants) -> String {
    let mut o = String::new();
    o.push_str("// 由 `cargo run -p lottery-core --example gen_constants` 生成，禁止手改。\n");
    o.push_str("// 权威源：crates/core/src/{error,permission,constants}.rs\n\n");
    o.push_str("export const ERROR_MESSAGES = {\n");
    for e in &k.errors {
        o.push_str(&format!("  {}: {},\n", json_str(e.code), json_str(e.msg)));
    }
    o.push_str("} as const;\n");
    o.push_str("export type ErrorCode = keyof typeof ERROR_MESSAGES;\n\n");
    o.push_str("export const PERMISSIONS = [\n");
    for p in k.permissions {
        o.push_str(&format!("  {},\n", json_str(p)));
    }
    o.push_str("] as const;\nexport type Permission = (typeof PERMISSIONS)[number];\n\n");
    o.push_str("export const PERMISSION_LABELS: Record<string, string> = {\n");
    for p in k.permissions {
        o.push_str(&format!(
            "  {}: {},\n",
            json_str(p),
            json_str(lottery_core::permission::permission_label(p))
        ));
    }
    o.push_str("};\n\n");
    o.push_str("export const RESERVED_PERMISSIONS: readonly string[] = [\n");
    for p in lottery_core::permission::RESERVED_PERMISSIONS {
        o.push_str(&format!("  {},\n", json_str(p)));
    }
    o.push_str("];\n\n");
    o.push_str("export const NON_INHERITABLE_PERMISSIONS = [\n");
    for p in k.non_inheritable_permissions {
        o.push_str(&format!("  {},\n", json_str(p)));
    }
    o.push_str("] as const;\n\n");
    let l = &k.limits;
    o.push_str("export const LIMITS = {\n");
    o.push_str(&format!(
        "  maxImportRows: {},\n  maxPhotoKb: {},\n  maxBatch: {},\n",
        l.max_import_rows, l.max_photo_kb, l.max_batch
    ));
    o.push_str(&format!(
        "  weightMin: {},\n  weightMax: {},\n  pwdMinLength: {},\n",
        l.weight_min, l.weight_max, l.pwd_min_length
    ));
    o.push_str(&format!(
        "  loginFailLockCount: {},\n  loginFailLockSecs: {},\n  sessionTtlMs: {},\n",
        l.login_fail_lock_count, l.login_fail_lock_secs, l.session_ttl_ms
    ));
    o.push_str(&format!(
        "  claimCodeLen: {},\n  claimCodeAlphabet: {},\n  algoVer: {},\n",
        l.claim_code_len,
        json_str(l.claim_code_alphabet),
        json_str(l.algo_ver)
    ));
    o.push_str("} as const;\n");
    o
}

fn main() {
    let check = std::env::args().any(|a| a == "--check");
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../ui/src/gen");
    let k = build();
    let json = serde_json::to_string_pretty(&k).unwrap_or_default() + "\n";
    let files = [("constants.json", json), ("constants.ts", render_ts(&k))];

    let mut stale = false;
    for (name, content) in &files {
        let path = dir.join(name);
        if check {
            if std::fs::read_to_string(&path).ok().as_deref() != Some(content.as_str()) {
                eprintln!("✗ {name} 与 Rust 源不一致，请运行 gen_constants 重新生成并提交");
                stale = true;
            }
        } else if std::fs::create_dir_all(&dir)
            .and_then(|_| std::fs::write(&path, content))
            .is_err()
        {
            eprintln!("写入 {name} 失败");
            std::process::exit(1);
        }
    }
    if stale {
        std::process::exit(1);
    }
    println!(
        "{}",
        if check {
            "✓ 前端常量与 Rust 源一致"
        } else {
            "✓ 已生成 ui/src/gen/"
        }
    );
}
