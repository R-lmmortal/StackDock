//! Toolchain registry CRUD and global defaults.

use super::*;

impl Database {
    pub fn list_toolchains(&self, kind: Option<&str>) -> AppResult<Vec<Toolchain>> {
        let conn = self.lock_conn();
        if let Some(k) = kind {
            let valid = validate_toolchain_kind(k)?;
            let mut stmt = conn.prepare(
                "SELECT id, kind, name, version, home_path, is_default, created_at, updated_at
                 FROM toolchains WHERE kind = ?1
                 ORDER BY is_default DESC, name ASC",
            )?;
            let rows = stmt
                .query_map(params![valid], row_to_toolchain)?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        } else {
            let mut stmt = conn.prepare(
                "SELECT id, kind, name, version, home_path, is_default, created_at, updated_at
                 FROM toolchains
                 ORDER BY kind ASC, is_default DESC, name ASC",
            )?;
            let rows = stmt
                .query_map([], row_to_toolchain)?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        }
    }

    pub fn get_toolchain(&self, id: &str) -> AppResult<Option<Toolchain>> {
        let conn = self.lock_conn();
        let row = conn
            .query_row(
                "SELECT id, kind, name, version, home_path, is_default, created_at, updated_at
                 FROM toolchains WHERE id = ?1",
                params![id],
                row_to_toolchain,
            )
            .optional()?;
        Ok(row)
    }

    pub fn get_default_toolchain(&self, kind: &str) -> AppResult<Option<Toolchain>> {
        let valid = validate_toolchain_kind(kind)?;
        let conn = self.lock_conn();
        let row = conn
            .query_row(
                "SELECT id, kind, name, version, home_path, is_default, created_at, updated_at
                 FROM toolchains WHERE kind = ?1 AND is_default = 1 LIMIT 1",
                params![valid],
                row_to_toolchain,
            )
            .optional()?;
        Ok(row)
    }

    pub fn upsert_toolchain(&self, input: ToolchainUpsertIn) -> AppResult<Toolchain> {
        let kind = validate_toolchain_kind(&input.kind)?;
        let name = input.name.trim().to_string();
        if name.is_empty() {
            return Err(AppError::BadRequest(
                crate::i18n::tr("工具链名称不能为空", "Toolchain name cannot be empty").into(),
            ));
        }
        let home_path = input.home_path.trim().to_string();
        if home_path.is_empty() {
            return Err(AppError::BadRequest(
                crate::i18n::tr("工具链路径不能为空", "Toolchain path cannot be empty").into(),
            ));
        }
        let version = input.version.trim().to_string();
        let now = utc_now_iso();

        let mut conn = self.lock_conn();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;

        // Check existing by id first, otherwise by (kind, home_path) case-insensitive on Windows
        let existing: Option<Toolchain> = if let Some(ref id) = normalize_opt_id(input.id.clone()) {
            tx.query_row(
                "SELECT id, kind, name, version, home_path, is_default, created_at, updated_at
                 FROM toolchains WHERE id = ?1",
                params![id],
                row_to_toolchain,
            )
            .optional()?
        } else {
            let mut stmt = tx.prepare(
                "SELECT id, kind, name, version, home_path, is_default, created_at, updated_at
                 FROM toolchains WHERE kind = ?1",
            )?;
            let candidates = stmt
                .query_map(params![&kind], row_to_toolchain)?
                .collect::<Result<Vec<_>, _>>()?;
            candidates.into_iter().find(|t| {
                #[cfg(windows)]
                {
                    t.home_path.eq_ignore_ascii_case(&home_path)
                }
                #[cfg(not(windows))]
                {
                    t.home_path == home_path
                }
            })
        };

        let has_any_default: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM toolchains WHERE kind = ?1 AND is_default = 1)",
            params![&kind],
            |r| r.get::<_, i64>(0),
        )? != 0;

        let effective_default = match input.is_default {
            Some(flag) => flag,
            None => existing
                .as_ref()
                .map(|e| e.is_default)
                .unwrap_or(!has_any_default),
        };

        if effective_default {
            tx.execute(
                "UPDATE toolchains SET is_default = 0 WHERE kind = ?1",
                params![&kind],
            )?;
        }

        let saved = if let Some(mut prev) = existing {
            prev.kind = kind;
            prev.name = name;
            prev.version = version;
            prev.home_path = home_path;
            prev.is_default = effective_default;
            prev.updated_at = now;
            tx.execute(
                "UPDATE toolchains
                 SET kind = ?1, name = ?2, version = ?3, home_path = ?4, is_default = ?5, updated_at = ?6
                 WHERE id = ?7",
                params![
                    prev.kind,
                    prev.name,
                    prev.version,
                    prev.home_path,
                    if prev.is_default { 1 } else { 0 },
                    prev.updated_at,
                    prev.id
                ],
            )?;
            prev
        } else {
            let item = Toolchain {
                id: normalize_opt_id(input.id).unwrap_or_else(|| Uuid::new_v4().to_string()),
                kind,
                name,
                version,
                home_path,
                is_default: effective_default,
                created_at: now.clone(),
                updated_at: now,
            };
            tx.execute(
                "INSERT INTO toolchains (id, kind, name, version, home_path, is_default, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    item.id,
                    item.kind,
                    item.name,
                    item.version,
                    item.home_path,
                    if item.is_default { 1 } else { 0 },
                    item.created_at,
                    item.updated_at
                ],
            )?;
            item
        };

        tx.commit()?;
        Ok(saved)
    }

    pub fn set_default_toolchain(&self, id: &str) -> AppResult<Toolchain> {
        let mut conn = self.lock_conn();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut target = tx
            .query_row(
                "SELECT id, kind, name, version, home_path, is_default, created_at, updated_at
                 FROM toolchains WHERE id = ?1",
                params![id],
                row_to_toolchain,
            )
            .optional()?
            .ok_or_else(|| {
                AppError::NotFound(crate::tf!(
                    "未找到工具链：{id}",
                    "Toolchain not found: {id}"
                ))
            })?;

        let now = utc_now_iso();
        tx.execute(
            "UPDATE toolchains SET is_default = 0 WHERE kind = ?1",
            params![&target.kind],
        )?;
        tx.execute(
            "UPDATE toolchains SET is_default = 1, updated_at = ?1 WHERE id = ?2",
            params![&now, &target.id],
        )?;
        tx.commit()?;

        target.is_default = true;
        target.updated_at = now;
        Ok(target)
    }

    pub fn delete_toolchain(&self, id: &str) -> AppResult<()> {
        let conn = self.lock_conn();
        let affected = conn.execute("DELETE FROM toolchains WHERE id = ?1", params![id])?;
        if affected == 0 {
            return Err(AppError::NotFound(crate::tf!(
                "未找到工具链：{id}",
                "Toolchain not found: {id}"
            )));
        }
        Ok(())
    }
}
