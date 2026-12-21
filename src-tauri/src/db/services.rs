//! Service CRUD, batch creation and ordering.

use super::*;

impl Database {
    pub fn list_services(&self, project_id: Option<&str>) -> AppResult<Vec<Service>> {
        let conn = self.lock_conn();
        if let Some(pid) = project_id {
            let mut stmt = conn.prepare(
                "SELECT id, project_id, name, kind, root_dir, working_dir, module_name,
                        command, pre_command, jdk_id, jvm_args, spring_profile, env_json,
                        expected_port, auto_start_order, auto_build_before_start, sort_order,
                        created_at, updated_at
                 FROM services WHERE project_id = ?1
                 ORDER BY sort_order ASC, auto_start_order ASC, created_at ASC",
            )?;
            let rows = stmt
                .query_map(params![pid], row_to_service)?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        } else {
            let mut stmt = conn.prepare(
                "SELECT id, project_id, name, kind, root_dir, working_dir, module_name,
                        command, pre_command, jdk_id, jvm_args, spring_profile, env_json,
                        expected_port, auto_start_order, auto_build_before_start, sort_order,
                        created_at, updated_at
                 FROM services
                 ORDER BY project_id ASC, sort_order ASC, auto_start_order ASC, created_at ASC",
            )?;
            let rows = stmt
                .query_map([], row_to_service)?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        }
    }

    pub fn get_service(&self, id: &str) -> AppResult<Option<Service>> {
        let conn = self.lock_conn();
        let row = conn
            .query_row(
                "SELECT id, project_id, name, kind, root_dir, working_dir, module_name,
                        command, pre_command, jdk_id, jvm_args, spring_profile, env_json,
                        expected_port, auto_start_order, auto_build_before_start, sort_order,
                        created_at, updated_at
                 FROM services WHERE id = ?1",
                params![id],
                row_to_service,
            )
            .optional()?;
        Ok(row)
    }

    pub(super) fn build_service_record(input: ServiceCreateIn) -> AppResult<Service> {
        let project_id = input.project_id.trim().to_string();
        if project_id.is_empty() {
            return Err(AppError::BadRequest(
                crate::i18n::tr("所属项目组不能为空", "Project ID cannot be empty").into(),
            ));
        }
        let name = input.name.trim().to_string();
        if name.is_empty() {
            return Err(AppError::BadRequest(
                crate::i18n::tr("服务名称不能为空", "Service name cannot be empty").into(),
            ));
        }
        let kind = validate_service_kind(&input.kind)?;
        let root_dir = input.root_dir.trim().to_string();
        if root_dir.is_empty() {
            return Err(AppError::BadRequest(
                crate::i18n::tr("工程根目录不能为空", "Root directory cannot be empty").into(),
            ));
        }
        let working_dir = {
            let w = input.working_dir.trim().to_string();
            if w.is_empty() {
                root_dir.clone()
            } else {
                w
            }
        };
        let command = input.command.trim().to_string();
        if command.is_empty() {
            return Err(AppError::BadRequest(
                crate::i18n::tr("启动命令不能为空", "Start command cannot be empty").into(),
            ));
        }
        let env_json = normalize_env_json(&input.env_json)?;
        let expected_port = validate_port(input.expected_port)?;
        let now = utc_now_iso();

        Ok(Service {
            id: Uuid::new_v4().to_string(),
            project_id,
            name,
            kind,
            root_dir,
            working_dir,
            module_name: input.module_name.trim().to_string(),
            command,
            pre_command: input.pre_command.trim().to_string(),
            jdk_id: normalize_opt_id(input.jdk_id),
            jvm_args: input.jvm_args.trim().to_string(),
            spring_profile: input.spring_profile.trim().to_string(),
            env_json,
            expected_port,
            auto_start_order: input.auto_start_order,
            auto_build_before_start: input.auto_build_before_start,
            sort_order: input.sort_order,
            created_at: now.clone(),
            updated_at: now,
        })
    }

    pub fn create_service(&self, input: ServiceCreateIn) -> AppResult<Service> {
        let svc = Self::build_service_record(input)?;
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO services (
                id, project_id, name, kind, root_dir, working_dir, module_name,
                command, pre_command, jdk_id, jvm_args, spring_profile, env_json,
                expected_port, auto_start_order, auto_build_before_start, sort_order,
                created_at, updated_at
             ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7,
                ?8, ?9, ?10, ?11, ?12, ?13,
                ?14, ?15, ?16, ?17, ?18, ?19
             )",
            params![
                svc.id,
                svc.project_id,
                svc.name,
                svc.kind,
                svc.root_dir,
                svc.working_dir,
                svc.module_name,
                svc.command,
                svc.pre_command,
                svc.jdk_id,
                svc.jvm_args,
                svc.spring_profile,
                svc.env_json,
                svc.expected_port.map(i64::from),
                svc.auto_start_order,
                if svc.auto_build_before_start { 1 } else { 0 },
                svc.sort_order,
                svc.created_at,
                svc.updated_at,
            ],
        )?;
        Ok(svc)
    }

    pub fn batch_create_services(&self, inputs: Vec<ServiceCreateIn>) -> AppResult<Vec<Service>> {
        if inputs.is_empty() {
            return Ok(Vec::new());
        }
        let mut records = Vec::with_capacity(inputs.len());
        for inp in inputs {
            records.push(Self::build_service_record(inp)?);
        }

        let mut conn = self.lock_conn();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        for svc in &records {
            tx.execute(
                "INSERT INTO services (
                    id, project_id, name, kind, root_dir, working_dir, module_name,
                    command, pre_command, jdk_id, jvm_args, spring_profile, env_json,
                    expected_port, auto_start_order, auto_build_before_start, sort_order,
                    created_at, updated_at
                 ) VALUES (
                    ?1, ?2, ?3, ?4, ?5, ?6, ?7,
                    ?8, ?9, ?10, ?11, ?12, ?13,
                    ?14, ?15, ?16, ?17, ?18, ?19
                 )",
                params![
                    svc.id,
                    svc.project_id,
                    svc.name,
                    svc.kind,
                    svc.root_dir,
                    svc.working_dir,
                    svc.module_name,
                    svc.command,
                    svc.pre_command,
                    svc.jdk_id,
                    svc.jvm_args,
                    svc.spring_profile,
                    svc.env_json,
                    svc.expected_port.map(i64::from),
                    svc.auto_start_order,
                    if svc.auto_build_before_start { 1 } else { 0 },
                    svc.sort_order,
                    svc.created_at,
                    svc.updated_at,
                ],
            )?;
        }
        tx.commit()?;
        Ok(records)
    }

    pub fn update_service(&self, id: &str, input: ServiceUpdateIn) -> AppResult<Service> {
        let conn = self.lock_conn();
        let mut existing = conn
            .query_row(
                "SELECT id, project_id, name, kind, root_dir, working_dir, module_name,
                        command, pre_command, jdk_id, jvm_args, spring_profile, env_json,
                        expected_port, auto_start_order, auto_build_before_start, sort_order,
                        created_at, updated_at
                 FROM services WHERE id = ?1",
                params![id],
                row_to_service,
            )
            .optional()?
            .ok_or_else(|| {
                AppError::NotFound(crate::tf!("未找到服务：{id}", "Service not found: {id}"))
            })?;

        if let Some(pid) = input.project_id {
            let trimmed = pid.trim().to_string();
            if trimmed.is_empty() {
                return Err(AppError::BadRequest(
                    crate::i18n::tr("所属项目组不能为空", "Project ID cannot be empty").into(),
                ));
            }
            existing.project_id = trimmed;
        }
        if let Some(name) = input.name {
            let trimmed = name.trim().to_string();
            if trimmed.is_empty() {
                return Err(AppError::BadRequest(
                    crate::i18n::tr("服务名称不能为空", "Service name cannot be empty").into(),
                ));
            }
            existing.name = trimmed;
        }
        if let Some(kind) = input.kind {
            existing.kind = validate_service_kind(&kind)?;
        }
        if let Some(root_dir) = input.root_dir {
            let trimmed = root_dir.trim().to_string();
            if trimmed.is_empty() {
                return Err(AppError::BadRequest(
                    crate::i18n::tr("工程根目录不能为空", "Root directory cannot be empty").into(),
                ));
            }
            existing.root_dir = trimmed;
        }
        if let Some(working_dir) = input.working_dir {
            let trimmed = working_dir.trim().to_string();
            existing.working_dir = if trimmed.is_empty() {
                existing.root_dir.clone()
            } else {
                trimmed
            };
        }
        if let Some(module_name) = input.module_name {
            existing.module_name = module_name.trim().to_string();
        }
        if let Some(command) = input.command {
            let trimmed = command.trim().to_string();
            if trimmed.is_empty() {
                return Err(AppError::BadRequest(
                    crate::i18n::tr("启动命令不能为空", "Start command cannot be empty").into(),
                ));
            }
            existing.command = trimmed;
        }
        if let Some(pre_command) = input.pre_command {
            existing.pre_command = pre_command.trim().to_string();
        }
        if let Some(jdk_id) = input.jdk_id {
            existing.jdk_id = normalize_opt_id(jdk_id);
        }
        if let Some(jvm_args) = input.jvm_args {
            existing.jvm_args = jvm_args.trim().to_string();
        }
        if let Some(spring_profile) = input.spring_profile {
            existing.spring_profile = spring_profile.trim().to_string();
        }
        if let Some(env_json) = input.env_json {
            existing.env_json = normalize_env_json(&env_json)?;
        }
        if let Some(port_opt) = input.expected_port {
            existing.expected_port = validate_port(port_opt)?;
        }
        if let Some(order) = input.auto_start_order {
            existing.auto_start_order = order;
        }
        if let Some(auto_build) = input.auto_build_before_start {
            existing.auto_build_before_start = auto_build;
        }
        if let Some(sort_order) = input.sort_order {
            existing.sort_order = sort_order;
        }
        existing.updated_at = utc_now_iso();

        conn.execute(
            "UPDATE services
             SET project_id = ?1, name = ?2, kind = ?3, root_dir = ?4, working_dir = ?5,
                 module_name = ?6, command = ?7, pre_command = ?8, jdk_id = ?9, jvm_args = ?10,
                 spring_profile = ?11, env_json = ?12, expected_port = ?13,
                 auto_start_order = ?14, auto_build_before_start = ?15, sort_order = ?16,
                 updated_at = ?17
             WHERE id = ?18",
            params![
                existing.project_id,
                existing.name,
                existing.kind,
                existing.root_dir,
                existing.working_dir,
                existing.module_name,
                existing.command,
                existing.pre_command,
                existing.jdk_id,
                existing.jvm_args,
                existing.spring_profile,
                existing.env_json,
                existing.expected_port.map(i64::from),
                existing.auto_start_order,
                if existing.auto_build_before_start {
                    1
                } else {
                    0
                },
                existing.sort_order,
                existing.updated_at,
                existing.id,
            ],
        )?;
        Ok(existing)
    }

    pub fn delete_service(&self, id: &str) -> AppResult<()> {
        let mut conn = self.lock_conn();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let project: Option<String> = tx
            .query_row(
                "SELECT project_id FROM services WHERE id=?1",
                params![id],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(project) = project {
            let key = crate::workflow::key(&project);
            let raw: Option<String> = tx
                .query_row(
                    "SELECT value FROM settings WHERE key=?1",
                    params![key],
                    |r| r.get(0),
                )
                .optional()?;
            if let Some(raw) = raw {
                match serde_json::from_str::<crate::workflow::Workflow>(&raw) {
                    Ok(mut flow) => {
                        flow.remove_service(id);
                        tx.execute(
                            "UPDATE settings SET value=?1 WHERE key=?2",
                            params![serde_json::to_string(&flow)?, key],
                        )?;
                    }
                    Err(err) => {
                        tracing::warn!(
                            project_id = %project,
                            error = %err,
                            "corrupted workflow JSON encountered while deleting service; clearing key"
                        );
                        tx.execute("DELETE FROM settings WHERE key=?1", params![key])?;
                    }
                }
            }
        }
        let affected = tx.execute("DELETE FROM services WHERE id = ?1", params![id])?;
        tx.commit()?;
        if affected == 0 {
            return Err(AppError::NotFound(crate::tf!(
                "未找到服务：{id}",
                "Service not found: {id}"
            )));
        }
        Ok(())
    }

    pub fn update_service_orders(&self, orders: &[ServiceOrderItem]) -> AppResult<()> {
        if orders.is_empty() {
            return Ok(());
        }
        let now = utc_now_iso();
        let mut conn = self.lock_conn();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        for item in orders {
            tx.execute(
                "UPDATE services SET auto_start_order = ?1, updated_at = ?2 WHERE id = ?3",
                params![item.auto_start_order, &now, &item.service_id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
}
