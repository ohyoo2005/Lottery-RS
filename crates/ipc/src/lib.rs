//! Lottery-RS IPC 层（设计文档 §10）。
//!
//! 只做：参数校验 → 权限守卫 → 调 core → DTO 返回。禁止在此写业务逻辑。
//! 红线 T4：出入参全部是 serde 纯 JSON。

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod admin_cmds;
pub mod auth_cmds;
pub mod boot;
pub mod diag;
pub mod envelope;
pub mod guard;
pub mod m5_cmds;
pub mod media_cmds;
pub mod ops_cmds;
pub mod prep_cmds;
pub mod round_cmds;
pub mod runlog;

pub use auth_cmds::AppState;
pub use envelope::ApiResponse;
