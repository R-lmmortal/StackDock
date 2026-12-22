use crate::db::Database;
use crate::error::{AppError, AppResult};
use crate::models::Service;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct ReadinessProbe {
    pub http_path: String,
    pub log_pattern: String,
}

pub const MAX_PROBE_LEN: usize = 256;
const PROBE_REGEX_SIZE_LIMIT: usize = 1 << 18;

impl ReadinessProbe {
    pub fn is_empty(&self) -> bool {
        self.http_path.trim().is_empty() && self.log_pattern.trim().is_empty()
    }

    pub fn normalized(&self) -> Self {
        Self {
            http_path: self.http_path.trim().to_string(),
            log_pattern: self.log_pattern.trim().to_string(),
        }
    }

    pub fn validate(&self) -> AppResult<()> {
        let http = self.http_path.trim();
        if !http.is_empty()
            && (!http.starts_with('/')
                || http.len() > MAX_PROBE_LEN
                || http.chars().any(|c| c.is_whitespace() || c.is_control()))
        {
            return Err(invalid(
                "HTTP 就绪路径必须以 / 开头，长度不超过 256，且不能包含空白或控制字符",
                "HTTP readiness path must start with /, be at most 256 chars, and contain no whitespace or control characters",
            ));
        }
        let _ = self.compile_log_regex()?;
        Ok(())
    }

    pub fn compile_log_regex(&self) -> AppResult<Option<regex::Regex>> {
        let pat = self.log_pattern.trim();
        if pat.is_empty() {
            return Ok(None);
        }
        if pat.len() > MAX_PROBE_LEN {
            return Err(invalid(
                "日志就绪正则不能超过 256 个字符",
                "Log readiness regex cannot exceed 256 characters",
            ));
        }
        regex::RegexBuilder::new(pat)
            .size_limit(PROBE_REGEX_SIZE_LIMIT)
            .build()
            .map(Some)
            .map_err(|e| {
                AppError::BadRequest(crate::tf!(
                    "日志就绪正则无效：{e}",
                    "Invalid log readiness regex: {e}"
                ))
            })
    }
}

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
#[serde(default)]
pub struct Workflow {
    pub sets: BTreeMap<String, Vec<String>>,
    pub requires: BTreeMap<String, Vec<String>>,
    pub external: Vec<String>,
    pub environments: BTreeMap<String, BTreeMap<String, String>>,
    pub active: String,
    pub retries: BTreeMap<String, u8>,
    pub probes: BTreeMap<String, ReadinessProbe>,
}

pub const MAX_RETRIES: u8 = 3;
pub fn key(project: &str) -> String {
    format!("workflow:{project}")
}

fn invalid(zh: &str, en: &str) -> AppError {
    AppError::BadRequest(crate::i18n::tr(zh, en).into())
}

impl Workflow {
    pub fn load(db: &Database, project: &str) -> AppResult<Self> {
        Ok(serde_json::from_str(&db.get_setting(&key(project), "{}"))?)
    }

    pub(crate) fn cleaned(&self) -> Self {
        let mut cleaned = self.clone();
        cleaned.probes = cleaned
            .probes
            .into_iter()
            .map(|(k, v)| (k, v.normalized()))
            .filter(|(_, v)| !v.is_empty())
            .collect();
        cleaned
    }

    pub fn save(&self, db: &Database, project: &str) -> AppResult<()> {
        if db.get_project(project)?.is_none() {
            return Err(invalid("项目不存在", "Project does not exist"));
        }
        let services = db.list_services(Some(project))?;
        let cleaned = self.cleaned();
        cleaned.validate(&services)?;
        db.set_setting(&key(project), &serde_json::to_string(&cleaned)?)
    }

    pub(crate) fn validate(&self, services: &[Service]) -> AppResult<()> {
        let ids: HashSet<_> = services.iter().map(|s| &s.id).collect();
        let mut refs = self
            .requires
            .keys()
            .chain(self.requires.values().flatten())
            .chain(self.sets.values().flatten())
            .chain(self.external.iter())
            .chain(self.retries.keys())
            .chain(self.probes.keys());
        if refs.any(|s| !ids.contains(s)) {
            return Err(invalid(
                "包含已删除或不属于本项目的服务",
                "Contains a deleted service or a service outside this project",
            ));
        }
        for probe in self.probes.values() {
            probe.validate()?;
        }
        if self.retries.values().any(|&n| n > MAX_RETRIES) {
            return Err(invalid(
                "自动重试最多 3 次",
                "Automatic retries cannot exceed 3",
            ));
        }
        if self.sets.values().any(Vec::is_empty) {
            return Err(invalid("启动集合不能为空", "Launch set cannot be empty"));
        }
        if self
            .sets
            .keys()
            .chain(self.environments.keys())
            .any(|n| n.trim().is_empty() || n.chars().any(char::is_control))
        {
            return Err(invalid(
                "名称不能为空或包含控制字符",
                "Name cannot be empty or contain control characters",
            ));
        }
        if !self.active.is_empty() && !self.environments.contains_key(&self.active) {
            return Err(invalid(
                "找不到当前环境",
                "Selected environment was not found",
            ));
        }
        for vars in self.environments.values() {
            validate_env(vars)?;
        }
        self.tiers(services.to_vec(), None)?;
        Ok(())
    }

    pub fn remove_service(&mut self, id: &str) {
        self.requires.remove(id);
        self.external.retain(|s| s != id);
        self.retries.remove(id);
        self.probes.remove(id);
        for list in self.requires.values_mut().chain(self.sets.values_mut()) {
            list.retain(|s| s != id);
        }
        self.sets.retain(|_, v| !v.is_empty());
        self.requires.retain(|_, v| !v.is_empty());
    }

    pub fn apply(&self, service: &mut Service) -> AppResult<()> {
        let Some(values) = self.environments.get(&self.active) else {
            return Ok(());
        };
        validate_env(values)?;
        let env_raw = if service.env_json.trim().is_empty() {
            "{}"
        } else {
            service.env_json.as_str()
        };
        let mut env: serde_json::Map<String, serde_json::Value> = serde_json::from_str(env_raw)?;
        for (k, v) in values {
            env.retain(|name, _| !name.eq_ignore_ascii_case(k));
            env.insert(k.clone(), v.clone().into());
            if k.eq_ignore_ascii_case("SPRING_PROFILES_ACTIVE") {
                service.spring_profile.clear();
            }
        }
        service.env_json = serde_json::to_string(&env)?;
        Ok(())
    }

    pub(crate) fn wait_between_tiers(&self, wait_for_port: bool) -> bool {
        wait_for_port || !self.requires.is_empty() || !self.probes.is_empty()
    }

    fn expand(&self, ids: &[String]) -> HashSet<String> {
        let mut wanted = HashSet::new();
        let mut todo = ids.to_vec();
        while let Some(id) = todo.pop() {
            if !wanted.insert(id.clone()) {
                continue;
            }
            if let Some(deps) = self.requires.get(&id) {
                todo.extend(deps.iter().cloned());
            }
        }
        wanted
    }

    // 显式依赖优先，当前可启动的服务按既有顺序分批。
    pub fn tiers(
        &self,
        mut services: Vec<Service>,
        subset: Option<&[String]>,
    ) -> AppResult<Vec<Vec<Service>>> {
        if let Some(ids) = subset {
            let wanted = self.expand(ids);
            services.retain(|s| wanted.contains(&s.id));
            if services.len() != wanted.len() || services.is_empty() {
                return Err(invalid(
                    "集合中的服务已失效",
                    "Services in launch set are no longer valid",
                ));
            }
        }
        services.sort_by_key(|s| (s.auto_start_order, s.sort_order));
        let mut done = HashSet::new();
        let mut tiers = vec![];
        while !services.is_empty() {
            let ready = |s: &Service| {
                self.requires
                    .get(&s.id)
                    .is_none_or(|deps| deps.iter().all(|d| done.contains(d)))
            };
            let order = services
                .iter()
                .find(|s| ready(s))
                .ok_or_else(|| {
                    invalid(
                        "检测到循环依赖或依赖服务已删除",
                        "Circular dependency detected or required service was deleted",
                    )
                })?
                .auto_start_order;
            let (tier, rest): (Vec<_>, Vec<_>) = services
                .into_iter()
                .partition(|s| s.auto_start_order == order && ready(s));
            done.extend(tier.iter().map(|s| s.id.clone()));
            tiers.push(tier);
            services = rest;
        }
        Ok(tiers)
    }
}

fn validate_env(vars: &BTreeMap<String, String>) -> AppResult<()> {
    for (k, v) in vars {
        let name = k.to_ascii_uppercase();
        if k.is_empty()
            || !k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            || v.contains('\0')
        {
            return Err(invalid(
                "环境变量名称只能包含字母、数字与下划线，值不能包含空字符",
                "Environment variable names may only contain letters, digits, and underscores, and values cannot contain null bytes",
            ));
        }
        if matches!(
            name.as_str(),
            "PATH" | "JAVA_HOME" | "MAVEN_HOME" | "GRADLE_HOME"
        ) || name.starts_with("STACKDOCK_")
        {
            return Err(invalid(
                "请通过工具链配置路径，不能覆盖 StackDock 内部变量",
                "Configure tool paths via Toolchains; StackDock internal variables cannot be overridden",
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn saved_set_expands_dependencies_and_rejects_cycles() {
        let db = Database::open_in_memory().unwrap();
        let p = db
            .create_project(serde_json::from_value(json!({"name":"test"})).unwrap())
            .unwrap();
        let create = |name: &str| {
            db.create_service(serde_json::from_value(json!({
            "name":name,"kind":"custom","command":"echo","project_id":p.id,"working_dir":".","root_dir":"."
        })).unwrap()).unwrap()
        };
        let a = create("api");
        let b = create("web");
        let c = create("unused");
        let mut w = Workflow::default();
        w.sets.insert("dev".into(), vec![b.id.clone()]);
        w.requires.insert(b.id.clone(), vec![a.id.clone()]);
        w.save(&db, &p.id).unwrap();
        let saved = Workflow::load(&db, &p.id).unwrap();
        let tiers = saved
            .tiers(vec![a.clone(), b.clone(), c], Some(&saved.sets["dev"]))
            .unwrap();
        assert_eq!(tiers.len(), 2);
        assert_eq!(tiers[0][0].id, a.id);
        assert_eq!(tiers[1][0].id, b.id);
        w.requires.insert(a.id.clone(), vec![b.id.clone()]);
        assert!(w.save(&db, &p.id).is_err());
        w.remove_service(&a.id);
        assert!(w.requires.is_empty());
    }

    #[test]
    fn readiness_probe_validation_and_cleanup() {
        let db = Database::open_in_memory().unwrap();
        let p = db
            .create_project(serde_json::from_value(json!({"name":"probe-test"})).unwrap())
            .unwrap();
        let a = db
            .create_service(
                serde_json::from_value(json!({
                    "name":"api","kind":"custom","command":"echo","project_id":p.id,"working_dir":".","root_dir":"."
                }))
                .unwrap(),
            )
            .unwrap();

        let mut w = Workflow::default();
        w.probes.insert(
            a.id.clone(),
            ReadinessProbe {
                http_path: " /actuator/health ".into(),
                log_pattern: "Started .* in".into(),
            },
        );
        w.save(&db, &p.id).unwrap();
        let loaded = Workflow::load(&db, &p.id).unwrap();
        assert_eq!(loaded.probes[&a.id].http_path, "/actuator/health");

        // Invalid HTTP path (no leading slash / contains space)
        let mut bad_http = Workflow::default();
        bad_http.probes.insert(
            a.id.clone(),
            ReadinessProbe {
                http_path: "actuator/health".into(),
                log_pattern: String::new(),
            },
        );
        assert!(bad_http.save(&db, &p.id).is_err());

        let mut bad_crlf = Workflow::default();
        bad_crlf.probes.insert(
            a.id.clone(),
            ReadinessProbe {
                http_path: "/health HTTP/1.1\r\n".into(),
                log_pattern: String::new(),
            },
        );
        assert!(bad_crlf.save(&db, &p.id).is_err());

        // Invalid regex
        let mut bad_re = Workflow::default();
        bad_re.probes.insert(
            a.id.clone(),
            ReadinessProbe {
                http_path: String::new(),
                log_pattern: "[unclosed".into(),
            },
        );
        assert!(bad_re.save(&db, &p.id).is_err());

        // Cleanup on remove_service
        let mut cleaned = loaded;
        cleaned.remove_service(&a.id);
        assert!(cleaned.probes.is_empty());
    }

    #[test]
    fn apply_handles_empty_env_json_and_overrides_spring_profile_case_insensitively() {
        let mut svc = Service {
            id: "s1".into(),
            project_id: "p1".into(),
            name: "api".into(),
            kind: "java_maven".into(),
            root_dir: ".".into(),
            working_dir: ".".into(),
            module_name: String::new(),
            command: "mvn spring-boot:run".into(),
            pre_command: String::new(),
            jdk_id: None,
            runtime_id: None,
            jvm_args: String::new(),
            spring_profile: "dev".into(),
            env_json: "   ".into(),
            expected_port: None,
            auto_start_order: 0,
            auto_build_before_start: false,
            sort_order: 0,
            created_at: String::new(),
            updated_at: String::new(),
        };
        let mut flow = Workflow {
            active: "staging".into(),
            ..Default::default()
        };
        flow.environments.insert(
            "staging".into(),
            [
                ("SPRING_PROFILES_ACTIVE".into(), "staging".into()),
                ("API_KEY".into(), "k1".into()),
            ]
            .into(),
        );
        flow.apply(&mut svc).unwrap();
        assert!(svc.spring_profile.is_empty());
        let env: serde_json::Value = serde_json::from_str(&svc.env_json).unwrap();
        assert_eq!(env["SPRING_PROFILES_ACTIVE"], "staging");
        assert_eq!(env["API_KEY"], "k1");
    }
}
