//! Actualización atómica de un JSON almacenado en SQLite.

use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};

/// Lee, edita y guarda un texto JSON dentro de una transacción `IMMEDIATE`.
///
/// La transacción se abre antes de leer, de modo que dos conexiones no pueden
/// intercalar lectura y escritura. `edit` se llama una vez tras leer correctamente con el
/// valor anterior (o `None` si no hay fila) y devuelve el
/// nuevo texto junto con un valor `T` que se retorna solo tras el commit.
///
/// `select_sql` y `upsert_sql` deben ser constantes estáticas de confianza del
/// llamante, nunca entradas de usuario. `select_sql` recibe un parámetro (la
/// clave) y devuelve como máximo una fila con una columna TEXT; `upsert_sql`
/// recibe dos parámetros (clave, JSON).
///
/// No modifica PRAGMAs ni `busy_timeout`, y no reintenta.
///
/// # Errors
///
/// Devuelve error si no se puede abrir la transacción, si falla la consulta
/// (cualquier error distinto de ausencia de fila), si `edit` falla, si falla
/// el upsert o si falla el commit. En todos los casos se hace rollback.
pub fn update_json<T>(
    conn: &mut Connection,
    key: &str,
    select_sql: &str,
    upsert_sql: &str,
    edit: impl FnOnce(Option<String>) -> anyhow::Result<(String, T)>,
) -> anyhow::Result<T> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let previous: Option<String> = tx
        .query_row(select_sql, [key], |row| row.get::<_, String>(0))
        .optional()?;
    let (json, out) = edit(previous)?;
    anyhow::ensure!(
        tx.execute(upsert_sql, params![key, json])? == 1,
        "La escritura debe afectar exactamente a una fila"
    );
    tx.commit()?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::update_json;
    use rusqlite::{Connection, OptionalExtension};
    use std::path::Path;
    use std::sync::Barrier;
    use std::time::Duration;

    const SELECT: &str = "SELECT value FROM settings WHERE key = ?1";
    const UPSERT: &str = "INSERT INTO settings(key, value) VALUES (?1, ?2) \
                          ON CONFLICT(key) DO UPDATE SET value = excluded.value";

    fn setup(conn: &Connection) {
        conn.execute_batch(
            "CREATE TABLE settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL CHECK (length(value) <= 64)
            );",
        )
        .expect("schema");
    }

    fn get(conn: &Connection, key: &str) -> Option<String> {
        conn.query_row(SELECT, [key], |r| r.get(0))
            .optional()
            .expect("select")
    }

    #[test]
    fn insert_then_update() {
        let mut conn = Connection::open_in_memory().expect("open");
        setup(&conn);
        conn.execute("INSERT INTO settings VALUES ('other', 'keep')", [])
            .expect("seed");

        let out = update_json(&mut conn, "k", SELECT, UPSERT, |prev| {
            assert_eq!(prev, None);
            Ok(("v1".to_owned(), 1))
        })
        .expect("insert");
        assert_eq!(out, 1);
        assert_eq!(get(&conn, "k").as_deref(), Some("v1"));

        let out = update_json(&mut conn, "k", SELECT, UPSERT, |prev| {
            assert_eq!(prev.as_deref(), Some("v1"));
            Ok(("v2".to_owned(), "done"))
        })
        .expect("update");
        assert_eq!(out, "done");
        assert_eq!(get(&conn, "k").as_deref(), Some("v2"));
        assert_eq!(get(&conn, "other").as_deref(), Some("keep"));
    }

    #[test]
    fn rollback_when_edit_fails() {
        let mut conn = Connection::open_in_memory().expect("open");
        setup(&conn);
        update_json(&mut conn, "k", SELECT, UPSERT, |_| {
            Ok(("old".to_owned(), ()))
        })
        .expect("seed");

        let res: anyhow::Result<()> = update_json(&mut conn, "k", SELECT, UPSERT, |_| {
            Err(anyhow::anyhow!("boom"))
        });
        assert!(res.is_err());
        assert!(conn.is_autocommit());
        assert_eq!(get(&conn, "k").as_deref(), Some("old"));

        update_json(&mut conn, "k", SELECT, UPSERT, |_| {
            Ok(("new".to_owned(), ()))
        })
        .expect("reuse");
        assert_eq!(get(&conn, "k").as_deref(), Some("new"));
    }

    #[test]
    fn rollback_when_upsert_fails() {
        let mut conn = Connection::open_in_memory().expect("open");
        setup(&conn);
        update_json(&mut conn, "k", SELECT, UPSERT, |_| {
            Ok(("old".to_owned(), ()))
        })
        .expect("seed");

        let res = update_json(&mut conn, "k", SELECT, UPSERT, |_| Ok(("x".repeat(100), 7)));
        assert!(res.is_err());
        assert!(conn.is_autocommit());
        assert_eq!(get(&conn, "k").as_deref(), Some("old"));
    }

    #[test]
    fn select_error_is_propagated() {
        let mut conn = Connection::open_in_memory().expect("open");
        setup(&conn);
        let mut called = false;
        let res = update_json(
            &mut conn,
            "k",
            "SELECT value FROM missing_table WHERE key = ?1",
            UPSERT,
            |_| {
                called = true;
                Ok((String::new(), ()))
            },
        );
        assert!(res.is_err());
        assert!(!called);
    }

    #[test]
    fn deferred_constraint_failure_rolls_back_at_commit() -> anyhow::Result<()> {
        let mut conn = Connection::open_in_memory()?;
        conn.execute_batch("PRAGMA foreign_keys=ON;
          CREATE TABLE allowed (name TEXT PRIMARY KEY);
          CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL REFERENCES allowed(name) DEFERRABLE INITIALLY DEFERRED);
          INSERT INTO allowed VALUES ('valid');
          INSERT INTO settings VALUES ('k','valid');")?;
        let err = update_json(&mut conn, "k", SELECT, UPSERT, |_| {
            Ok(("invalid".into(), ()))
        })
        .unwrap_err();
        assert_eq!(
            err.downcast_ref::<rusqlite::Error>()
                .and_then(|e| e.sqlite_error_code()),
            Some(rusqlite::ErrorCode::ConstraintViolation)
        );
        assert!(conn.is_autocommit());
        assert_eq!(get(&conn, "k").as_deref(), Some("valid"));
        Ok(())
    }

    #[test]
    fn rejects_silent_no_op() -> anyhow::Result<()> {
        let mut conn = Connection::open_in_memory()?;
        setup(&conn);
        let skipped = update_json(
            &mut conn,
            "missing",
            SELECT,
            "UPDATE settings SET value=?2 WHERE key=?1",
            |_| Ok(("x".into(), ())),
        );
        assert!(skipped.is_err());
        assert!(conn.is_autocommit());
        assert!(get(&conn, "missing").is_none());
        Ok(())
    }

    /// Valor de prueba "a:b"; incrementa el contador indicado por `idx`.
    fn bump(prev: Option<String>, idx: usize) -> anyhow::Result<(String, ())> {
        let text = prev.ok_or_else(|| anyhow::anyhow!("missing row"))?;
        let (a, b) = text
            .split_once(':')
            .ok_or_else(|| anyhow::anyhow!("bad format"))?;
        let mut counters = [a.parse::<u32>()?, b.parse::<u32>()?];
        counters[idx] += 1;
        Ok((format!("{}:{}", counters[0], counters[1]), ()))
    }

    fn open_shared(path: &Path) -> Connection {
        let conn = Connection::open(path).expect("open");
        conn.busy_timeout(Duration::from_secs(60)).expect("timeout");
        conn
    }

    #[test]
    fn concurrent_connections_keep_all_changes() {
        const ITERS: u32 = 50;
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("db.sqlite");
        {
            let conn = open_shared(&path);
            setup(&conn);
            conn.execute("INSERT INTO settings VALUES ('k', '0:0')", [])
                .expect("seed");
        }

        let connections = [open_shared(&path), open_shared(&path)];
        let barrier = Barrier::new(2);
        let results: Vec<anyhow::Result<()>> = std::thread::scope(|s| {
            let handles: Vec<_> = connections
                .into_iter()
                .enumerate()
                .map(|(idx, mut conn)| {
                    let barrier = &barrier;
                    s.spawn(move || {
                        let mut first_err = Ok(());
                        for _ in 0..ITERS {
                            barrier.wait();
                            let r =
                                update_json(&mut conn, "k", SELECT, UPSERT, |prev| bump(prev, idx));
                            if first_err.is_ok() {
                                first_err = r;
                            }
                        }
                        first_err
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().expect("thread panicked"))
                .collect()
        });
        for r in results {
            r.expect("update_json failed");
        }

        let conn = open_shared(&path);
        assert_eq!(get(&conn, "k"), Some(format!("{ITERS}:{ITERS}")));
    }
}
