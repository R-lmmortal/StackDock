//! Transactional import of a portable project bundle.

use super::*;

impl Database {
    /// Atomically inserts an imported project, its services, and its validated workflow JSON.
    pub fn import_project_bundle_tx(
        &self,
        project_input: ProjectCreateIn,
        service_inputs: Vec<ServiceCreateIn>,
        build_workflow: impl FnOnce(&str, &[Service]) -> AppResult<Option<String>>,
    ) -> AppResult<(Project, Vec<Service>)> {
        let name = project_input.name.trim().to_string();
        if name.is_empty() {
            return Err(AppError::BadRequest(
                crate::i18n::tr("项目组名称不能为空", "Project name cannot be empty").into(),
            ));
        }
        let now = utc_now_iso();
        let project = Project {
            id: Uuid::new_v4().to_string(),
            name,
            root_dir: project_input.root_dir.trim().to_string(),
            default_jdk_id: normalize_opt_id(project_input.default_jdk_id),
            default_maven_id: normalize_opt_id(project_input.default_maven_id),
            default_gradle_id: normalize_opt_id(project_input.default_gradle_id),
            wait_for_port_ready: project_input.wait_for_port_ready,
            notes: project_input.notes,
            sort_order: project_input.sort_order,
            created_at: now.clone(),
            updated_at: now,
        };

        let mut records = Vec::with_capacity(service_inputs.len());
        for mut inp in service_inputs {
            inp.project_id = project.id.clone();
            records.push(Self::build_service_record(inp)?);
        }

        let workflow_json = build_workflow(&project.id, &records)?;

        let mut conn = self.lock_conn();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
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
        if let Some(wf) = workflow_json {
            let wf_key = crate::workflow::key(&project.id);
            tx.execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![wf_key, wf],
            )?;
        }
        tx.commit()?;
        Ok((project, records))
    }
}
