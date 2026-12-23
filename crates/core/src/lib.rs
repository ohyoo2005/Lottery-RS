//! Lottery-RS 领域层。
//!
//! 约束（设计文档 §7.3）：本 crate 不依赖 Tauri、不依赖 rusqlite，
//! 通过 trait 注入仓储，保证可全速单测。

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod activity;
pub mod audit;
pub mod constants;
pub mod crypto;
pub mod draw;
pub mod error;
pub mod keystore;
pub mod password;
pub mod permission;
pub mod roster;
pub mod sanitize;
pub mod session;
pub mod settings;
pub mod style;
pub mod xlsx;

pub use error::{CoreError, ErrorCode};
