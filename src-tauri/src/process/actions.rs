use super::*;

impl ProcessManager {
    pub async fn start_service(
        self: &Arc<Self>,
        db: &Arc<Database>,
        secrets: &Arc<dyn SecretStore>,
        service_id: &str,
    ) -> AppResult<ServiceRuntimeSnapshot> {
        let service = db.get_service(service_id)?.ok_or_else(|| {
            AppError::NotFound(crate::tf!(
                "未找到服务：{service_id}",
                "Service not found: {service_id}"
            ))
        })?;
        let flow = crate::workflow::Workflow::load(db, &service.project_id)?;
        if flow
            .requires
            .get(service_id)
            .is_some_and(|deps| !deps.is_empty())
        {
            self.start_batch(Batch {
                db,
                secrets,
                project: &service.project_id,
                subset: Some(std::slice::from_ref(&service.id)),
                wait: None,
                emit_failure: false,
            })
            .await?;
            return Ok(self.get_snapshot(service_id));
        }
        let result = self.start_single(db, secrets, service_id).await;
        if let Err(err) = &result {
            self.append_log_line(
                service_id,
                "system",
                crate::tf!("✖ 启动失败：{err}", "✖ Launch failed: {err}"),
            );
        }
        result
    }

    pub(super) async fn start_single(
        self: &Arc<Self>,
        db: &Arc<Database>,
        secrets: &Arc<dyn SecretStore>,
        service_id: &str,
    ) -> AppResult<ServiceRuntimeSnapshot> {
        self.ensure_flusher_running();

        let service = db.get_service(service_id)?.ok_or_else(|| {
            AppError::NotFound(crate::tf!(
                "未找到服务：{service_id}",
                "Service not found: {service_id}"
            ))
        })?;
        if service.auto_build_before_start {
            return self
                .run_service_build_action(db, secrets, service_id, "build_and_start")
                .await;
        }
        let project = db.get_project(&service.project_id)?;
        let toolchains = db.list_toolchains(None)?;
        let java_utf8 = db.get_java_default_utf8();

        let launch = ChainStartContext {
            service,
            project,
            toolchains,
            secrets: secrets.clone(),
            java_utf8,
        };
        self.spawn_internal(launch, LaunchStep::Run, db)
    }

    pub async fn run_service_prebuild(
        self: &Arc<Self>,
        db: &Arc<Database>,
        secrets: &Arc<dyn SecretStore>,
        service_id: &str,
    ) -> AppResult<ServiceRuntimeSnapshot> {
        self.run_service_build_action(db, secrets, service_id, "prebuild")
            .await
    }

    /// Executes a build action (`prebuild`, `clean`, `refresh_deps`, `package`) or a chained
    /// 2-stage compile -> start flow (`build_and_start`, `build_and_restart`, `refresh_and_restart`).
    pub async fn run_service_build_action(
        self: &Arc<Self>,
        db: &Arc<Database>,
        secrets: &Arc<dyn SecretStore>,
        service_id: &str,
        action: &str,
    ) -> AppResult<ServiceRuntimeSnapshot> {
        self.ensure_flusher_running();

        let service = db.get_service(service_id)?.ok_or_else(|| {
            AppError::NotFound(crate::tf!(
                "未找到服务：{service_id}",
                "Service not found: {service_id}"
            ))
        })?;

        let (needs_stop, build_kind, chain_start_after) = match action {
            "prebuild" => (false, "prebuild", false),
            "clean" => (false, "clean", false),
            "refresh_deps" => (false, "refresh_deps", false),
            "package" => (false, "package", false),
            "build_and_start" => (false, "prebuild", true),
            "build_and_restart" => (true, "prebuild", true),
            "refresh_and_restart" => (true, "refresh_deps", true),
            other => {
                return Err(AppError::BadRequest(crate::tf!(
                    "不支持的构建操作：{other}",
                    "Unsupported build action: {other}"
                )));
            }
        };

        if needs_stop {
            let _ = self.stop_service(db, service_id).await?;
        }

        let build_cmd = derive_build_command(&service, build_kind).ok_or_else(|| {
            AppError::BadRequest(crate::tf!(
                "服务「{}」不支持此构建操作或未配置预构建命令",
                "Service \"{}\" does not support this build action or has no pre-build command",
                service.name
            ))
        })?;

        let project = db.get_project(&service.project_id)?;
        let toolchains = db.list_toolchains(None)?;
        let java_utf8 = db.get_java_default_utf8();

        let launch = ChainStartContext {
            service,
            project,
            toolchains,
            secrets: secrets.clone(),
            java_utf8,
        };
        let step = LaunchStep::Build(build_cmd, build_action_label(build_kind), chain_start_after);
        self.spawn_internal(launch, step, db)
    }
}
