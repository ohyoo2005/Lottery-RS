//! Lottery-RS 数据层（设计文档 §8）。
//!
//! 红线 T5：数据库变更只经迁移器；T6：所有 SQL 参数绑定。

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod db;
pub mod migrate;

pub use db::{apply_pragmas, open_in_memory, open_path};
pub use migrate::{migrate, Migration, MigrationError};
