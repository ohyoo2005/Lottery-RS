//! 连接建立与 PRAGMA 基线（§8.1）。

use rusqlite::Connection;
use std::path::Path;

/// 连接建立时统一执行的 PRAGMA 基线。
pub fn apply_pragmas(conn: &Connection) -> rusqlite::Result<()> {
    // journal_mode 会返回一行结果，需用 query_row 读取
    let _mode: String = conn.query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0))?;
    conn.execute_batch(
        "PRAGMA synchronous = FULL;
         PRAGMA foreign_keys = ON;
         PRAGMA busy_timeout = 3000;
         PRAGMA trusted_schema = OFF;",
    )
}

/// 打开（或创建）磁盘数据库并应用基线。
pub fn open_path(path: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open(path)?;
    apply_pragmas(&conn)?;
    Ok(conn)
}

/// 内存库，供单测使用。
pub fn open_in_memory() -> rusqlite::Result<Connection> {
    let conn = Connection::open_in_memory()?;
    apply_pragmas(&conn)?;
    Ok(conn)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pragmas_are_applied() {
        let conn = open_in_memory().unwrap();
        let fk: i64 = conn
            .query_row("PRAGMA foreign_keys", [], |r| r.get(0))
            .unwrap();
        assert_eq!(fk, 1);
        let ts: i64 = conn
            .query_row("PRAGMA trusted_schema", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ts, 0);
    }
}
