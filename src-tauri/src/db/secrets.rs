//! Secret metadata (values live in the secret store, not SQLite).

use super::*;

impl Database {
    pub(crate) fn secret_backend(&self, key: &str) -> AppResult<Option<String>> {
        Ok(self
            .lock_conn()
            .query_row(
                "SELECT backend FROM secret_entries WHERE key = ?1",
                [key],
                |row| row.get(0),
            )
            .optional()?)
    }

    pub fn upsert_secret_meta(
        &self,
        key: &str,
        label: &str,
        backend: &str,
    ) -> AppResult<SecretEntryMeta> {
        let now = utc_now_iso();
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO secret_entries (key, label, backend, updated_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(key) DO UPDATE SET
                label = excluded.label,
                backend = excluded.backend,
                updated_at = excluded.updated_at",
            params![key, label, backend, now],
        )?;
        Ok(SecretEntryMeta {
            key: key.to_string(),
            label: label.to_string(),
            updated_at: now,
            backend: backend.to_string(),
        })
    }

    pub fn list_secret_metas(&self) -> AppResult<Vec<SecretEntryMeta>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT key, label, updated_at, backend FROM secret_entries ORDER BY updated_at DESC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(SecretEntryMeta {
                    key: r.get(0)?,
                    label: r.get(1)?,
                    updated_at: r.get(2)?,
                    backend: r.get(3)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn delete_secret_meta(&self, key: &str) -> AppResult<()> {
        let conn = self.lock_conn();
        conn.execute("DELETE FROM secret_entries WHERE key = ?1", params![key])?;
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn execute_batch_for_test(&self, sql: &str) {
        self.lock_conn()
            .execute_batch(sql)
            .expect("test SQL should succeed");
    }
}
