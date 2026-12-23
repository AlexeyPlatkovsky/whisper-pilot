//! The app's one SQLite file and what its three stores have in common.
//!
//! Every store opens its own connection. Write-ahead logging lets the others
//! read during a write, and writers wait for each other.

use crate::error::{AppError, Result};
use rusqlite::{Connection, OptionalExtension, Params, Row, Transaction, TransactionBehavior};
use std::fmt::Display;
use std::path::{Path, PathBuf};
use std::time::Duration;

const FILE_NAME: &str = "whisperpilot.sqlite3";
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

/// Raise it with every change of a table.
const SCHEMA_VERSION: i64 = 1;

impl From<rusqlite::Error> for AppError {
    fn from(error: rusqlite::Error) -> Self {
        AppError::Store(error.to_string())
    }
}

pub(crate) fn path(app_support_dir: &Path) -> PathBuf {
    app_support_dir.join(FILE_NAME)
}

pub(crate) fn open(app_support_dir: &Path) -> Result<Connection> {
    std::fs::create_dir_all(app_support_dir)?;
    let connection = Connection::open(path(app_support_dir))?;
    connection.busy_timeout(BUSY_TIMEOUT)?;
    connection.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;")?;
    if schema_version(&connection)? < SCHEMA_VERSION {
        let transaction = write(&connection)?;
        // Another connection may have done it while this one waited.
        if schema_version(&transaction)? < SCHEMA_VERSION {
            migrate(&transaction)?;
        }
        transaction.commit()?;
    }
    Ok(connection)
}

/// Every file from before the version was kept says 0, however old it is, so
/// the steps up to version 1 look at the tables themselves.
fn migrate(connection: &Connection) -> Result<()> {
    crate::store::migrate(connection)?;
    crate::streaming_store::migrate(connection)?;
    crate::recorder_store::migrate(connection)?;
    connection.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    Ok(())
}

fn schema_version(connection: &Connection) -> rusqlite::Result<i64> {
    connection.query_row("PRAGMA user_version", [], |row| row.get(0))
}

/// Takes the write lock at once. A transaction that reads first and writes
/// later fails without waiting when another connection has written in between.
pub(crate) fn write(connection: &Connection) -> Result<Transaction<'_>> {
    Ok(Transaction::new_unchecked(
        connection,
        TransactionBehavior::Immediate,
    )?)
}

pub(crate) fn rows<T>(
    connection: &Connection,
    sql: &str,
    params: impl Params,
    from_row: impl FnMut(&Row<'_>) -> rusqlite::Result<T>,
) -> Result<Vec<T>> {
    let mut statement = connection.prepare(sql)?;
    let rows = statement.query_map(params, from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub(crate) fn row<T>(
    connection: &Connection,
    sql: &str,
    params: impl Params,
    from_row: impl FnOnce(&Row<'_>) -> rusqlite::Result<T>,
) -> Result<Option<T>> {
    Ok(connection.query_row(sql, params, from_row).optional()?)
}

/// Runs a statement that has to change something; `item` is what is missing
/// when it does not.
pub(crate) fn change(
    connection: &Connection,
    item: impl Display,
    sql: &str,
    params: impl Params,
) -> Result<()> {
    match connection.execute(sql, params)? {
        0 => Err(not_found(item)),
        _ => Ok(()),
    }
}

pub(crate) fn not_found(item: impl Display) -> AppError {
    AppError::Store(format!("{item} was not found"))
}

/// Renames a table of an older version, or moves its rows when the new one
/// exists as well. Rows whose `owner` is gone are dropped.
pub(crate) fn rename_mfu_table(
    connection: &Connection,
    from: &str,
    to: &str,
    owner: &str,
    owner_id: &str,
) -> Result<()> {
    if !table_exists(connection, from)? {
        return Ok(());
    }
    if !table_exists(connection, to)? {
        connection.execute_batch(&format!("ALTER TABLE {from} RENAME TO {to};"))?;
        return Ok(());
    }
    let columns =
        format!("{owner_id}, summary, decisions, action_items, open_questions, participants");
    connection.execute_batch(&format!(
        "INSERT INTO {to} ({columns})
         SELECT {columns} FROM {from}
         WHERE {owner_id} IN (SELECT id FROM {owner})
           AND {owner_id} NOT IN (SELECT {owner_id} FROM {to});
         DROP TABLE {from};"
    ))?;
    Ok(())
}

/// Adds a column to a table that an older version made without it.
pub(crate) fn add_column(
    connection: &Connection,
    table: &str,
    column: &str,
    definition: &str,
) -> Result<bool> {
    let is_missing = !column_exists(connection, table, column)?;
    if is_missing {
        connection.execute_batch(&format!(
            "ALTER TABLE {table} ADD COLUMN {column} {definition};"
        ))?;
    }
    Ok(is_missing)
}

pub(crate) fn table_exists(connection: &Connection, table: &str) -> Result<bool> {
    Ok(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
        [table],
        |row| row.get(0),
    )?)
}

pub(crate) fn column_exists(connection: &Connection, table: &str, column: &str) -> Result<bool> {
    Ok(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM pragma_table_info(?1) WHERE name = ?2)",
        [table, column],
        |row| row.get(0),
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_file_has_every_table_and_the_current_version() {
        let dir = tempfile::tempdir().unwrap();

        let connection = open(dir.path()).unwrap();

        assert_eq!(schema_version(&connection).unwrap(), SCHEMA_VERSION);
        for table in ["meetings", "streaming_sessions", "recorder_sessions"] {
            assert!(table_exists(&connection, table).unwrap(), "{table}");
        }
        let settings = |pragma: &str| {
            connection
                .query_row(&format!("PRAGMA {pragma}"), [], |row| row.get::<_, i64>(0))
                .unwrap()
        };
        assert_eq!(settings("busy_timeout"), 5_000);
        assert_eq!(settings("foreign_keys"), 1);
    }

    #[test]
    fn an_up_to_date_file_is_opened_without_writing_to_it() {
        let dir = tempfile::tempdir().unwrap();
        let first = open(dir.path()).unwrap();
        let _writer = write(&first).unwrap();

        // A write would wait for the first connection and then fail.
        assert!(open(dir.path()).is_ok());
    }

    #[test]
    fn a_writer_waits_for_another_one_and_keeps_what_it_wrote() {
        let dir = tempfile::tempdir().unwrap();
        let first = open(dir.path()).unwrap();
        first
            .execute_batch("CREATE TABLE counter (n INTEGER); INSERT INTO counter VALUES (0);")
            .unwrap();
        let add_one = |connection: &Connection| -> Result<()> {
            let transaction = write(connection)?;
            let n: i64 = transaction.query_row("SELECT n FROM counter", [], |row| row.get(0))?;
            std::thread::sleep(Duration::from_millis(20));
            transaction.execute("UPDATE counter SET n = ?1", [n + 1])?;
            Ok(transaction.commit()?)
        };

        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| add_one(&open(dir.path()).unwrap()).unwrap());
            }
        });

        let n: i64 = first
            .query_row("SELECT n FROM counter", [], |row| row.get(0))
            .unwrap();
        assert_eq!(n, 4);
    }
}
