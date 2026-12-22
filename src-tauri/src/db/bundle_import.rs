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
            default_node_id: normalize_opt_id(project_input.default_node_id),
            default_python_id: normalize_opt_id(project_input.default_python_id),
            default_go_id: normalize_opt_id(project_input.default_go_id),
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
        insert_project(&tx, &project)?;
        for svc in &records {
            insert_service(&tx, svc)?;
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
