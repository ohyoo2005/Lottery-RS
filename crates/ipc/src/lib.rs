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

/// M0 连通性命令：返回应用版本，用于验证 IPC 通路。
pub fn app_hello() -> ApiResponse<HelloDto> {
    ApiResponse::ok(HelloDto {
        name: "Lottery-RS".into(),
        version: env!("CARGO_PKG_VERSION").into(),
    })
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct HelloDto {
    pub name: String,
    pub version: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hello_returns_ok_envelope() {
        let v = serde_json::to_value(app_hello()).unwrap();
        assert_eq!(v["ok"], true);
        assert_eq!(v["data"]["name"], "Lottery-RS");
    }
}
