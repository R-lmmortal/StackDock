//! Project CRUD.

use super::*;

impl Database {
    pub fn list_projects(&self) -> AppResult<Vec<Project>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT id, name, root_dir, default_jdk_id, default_maven_id, default_gradle_id,
                    wait_for_port_ready, notes, sort_order, created_at, updated_at
             FROM projects
             ORDER BY sort_order ASC, created_at ASC",
        )?;
        let rows = stmt
            .query_map([], row_to_project)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn get_project(&self, id: &str) -> AppResult<Option<Project>> {
        let conn = self.lock_conn();
        let row = conn
            .query_row(
                "SELECT id, name, root_dir, default_jdk_id, default_maven_id, default_gradle_id,
                        wait_for_port_ready, notes, sort_order, created_at, updated_at
                 FROM projects WHERE id = ?1",
                params![id],
                row_to_project,
            )
            .optional()?;
        Ok(row)
    }

    pub fn create_project(&self, input: ProjectCreateIn) -> AppResult<Project> {
        let name = input.name.trim().to_string();
        if name.is_empty() {
            return Err(AppError::BadRequest(
                crate::i18n::tr("项目组名称不能为空", "Project name cannot be empty").into(),
            ));
        }
        let now = utc_now_iso();
        let project = Project {
            id: Uuid::new_v4().to_string(),
            name,
            root_dir: input.root_dir.trim().to_string(),
            default_jdk_id: normalize_opt_id(input.default_jdk_id),
            default_maven_id: normalize_opt_id(input.default_maven_id),
            default_gradle_id: normalize_opt_id(input.default_gradle_id),
            wait_for_port_ready: input.wait_for_port_ready,
            notes: input.notes,
            sort_order: input.sort_order,
            created_at: now.clone(),
            updated_at: now,
        };
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO projects (
                id, name, root_dir, default_jdk_id, default_maven_id, default_gradle_id,
                wait_for_port_ready, notes, sort_order, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                project.id,
                project.name,
                project.root_dir,
                project.default_jdk_id,
                project.default_maven_id,
                project.default_gradle_id,
                if project.wait_for_port_ready { 1 } else { 0 },
                project.notes,
                project.sort_order,
                project.created_at,
                project.updated_at
            ],
        )?;
        Ok(project)
    }

    pub fn update_project(&self, id: &str, input: ProjectUpdateIn) -> AppResult<Project> {
        let conn = self.lock_conn();
        let mut existing = conn
            .query_row(
                "SELECT id, name, root_dir, default_jdk_id, default_maven_id, default_gradle_id,
                        wait_for_port_ready, notes, sort_order, created_at, updated_at
                 FROM projects WHERE id = ?1",
                params![id],
                row_to_project,
            )
            .optional()?
            .ok_or_else(|| {
                AppError::NotFound(crate::tf!("未找到项目组：{id}", "Project not found: {id}"))
            })?;

        if let Some(name) = input.name {
            let trimmed = name.trim().to_string();
            if trimmed.is_empty() {
                return Err(AppError::BadRequest(
                    crate::i18n::tr("项目组名称不能为空", "Project name cannot be empty").into(),
                ));
            }
            existing.name = trimmed;
        }
        if let Some(root_dir) = input.root_dir {
            existing.root_dir = root_dir.trim().to_string();
        }
        if let Some(jdk_id) = input.default_jdk_id {
            existing.default_jdk_id = normalize_opt_id(jdk_id);
        }
        if let Some(maven_id) = input.default_maven_id {
            existing.default_maven_id = normalize_opt_id(maven_id);
        }
        if let Some(gradle_id) = input.default_gradle_id {
            existing.default_gradle_id = normalize_opt_id(gradle_id);
        }
        if let Some(wait) = input.wait_for_port_ready {
            existing.wait_for_port_ready = wait;
        }
        if let Some(notes) = input.notes {
            existing.notes = notes;
        }
        if let Some(sort_order) = input.sort_order {
            existing.sort_order = sort_order;
        }
        existing.updated_at = utc_now_iso();

        conn.execute(
            "UPDATE projects
             SET name = ?1, root_dir = ?2, default_jdk_id = ?3, default_maven_id = ?4,
                 default_gradle_id = ?5, wait_for_port_ready = ?6, notes = ?7,
                 sort_order = ?8, updated_at = ?9
             WHERE id = ?10",
            params![
                existing.name,
                existing.root_dir,
                existing.default_jdk_id,
                existing.default_maven_id,
                existing.default_gradle_id,
                if existing.wait_for_port_ready { 1 } else { 0 },
                existing.notes,
                existing.sort_order,
                existing.updated_at,
                existing.id
            ],
        )?;
        Ok(existing)
    }

    pub fn delete_project(&self, id: &str) -> AppResult<()> {
        let mut conn = self.lock_conn();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let affected = tx.execute("DELETE FROM projects WHERE id = ?1", params![id])?;
        tx.execute(
            "DELETE FROM settings WHERE key=?1",
            params![crate::workflow::key(id)],
        )?;
        tx.commit()?;
        if affected == 0 {
            return Err(AppError::NotFound(crate::tf!(
                "未找到项目组：{id}",
                "Project not found: {id}"
            )));
        }
        Ok(())
    }
}
