use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime};

use chrono::{DateTime, Utc};
use regex::Regex;
use serde_json::Value;

use crate::error::AppResult;
use crate::models::{
    ArtifactInfo, DirectoryNode, ExternalComponent, ModuleEdge, ModuleNode, Project, Service,
    ServiceArchitecture,
};
use crate::scanner::{
    display_path, extract_yaml_value, find_java_main_entry, gradle_boot_jar_disabled,
    gradle_has_application_plugin, gradle_has_boot_plugin, inspect_spring_config, is_ignored_dir,
    normalize_path_key, parse_gradle_archive_base_name, parse_gradle_includes,
    parse_gradle_project_dirs, parse_gradle_root_project_name, parse_pom_xml,
    read_gradle_build_file, resolve_real_java_service_name, strip_gradle_comments, ParsedPom,
};

const MAX_SOURCE_SCAN_FILES: usize = 400;
const MAX_TREE_NODES: usize = 120;

fn system_time_to_iso(t: SystemTime) -> String {
    let dt: DateTime<Utc> = t.into();
    dt.to_rfc3339()
}

fn rel_display(path: &Path, base: &Path) -> String {
    path.strip_prefix(base)
        .ok()
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|| {
            path.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_string()
        })
}

fn classify_module_role(
    name: &str,
    is_runnable: bool,
    is_frontend: bool,
) -> (&'static str, &'static str) {
    use crate::i18n::tr;
    if is_frontend {
        return ("frontend", tr("前端工程", "Frontend"));
    }
    let lower = name.to_ascii_lowercase();
    if is_runnable
        || matches!(
            lower.as_str(),
            "start" | "starter" | "bootstrap" | "boot" | "launcher" | "main"
        )
        || lower.ends_with("-start")
        || lower.ends_with("-starter")
        || lower.ends_with("-bootstrap")
        || lower.ends_with("-launcher")
    {
        return ("entry", tr("启动入口", "Entrypoint"));
    }
    if lower.contains("controller")
        || lower.contains("adapter")
        || lower.ends_with("-web")
        || lower.ends_with("-rest")
        || lower.ends_with("-api")
        || lower.contains("gateway")
        || lower.ends_with("-bff")
    {
        return ("adapter", tr("接口适配层", "API / Adapter"));
    }
    if lower.ends_with("-app")
        || lower.contains("application")
        || lower.ends_with("-biz")
        || lower.ends_with("-usecase")
        || lower.ends_with("-service")
    {
        return ("app", tr("应用编排层", "Application"));
    }
    if lower.contains("domain")
        || lower.ends_with("-model")
        || lower.ends_with("-entity")
        || lower.ends_with("-core")
    {
        return ("domain", tr("领域核心层", "Domain Core"));
    }
    if lower.contains("infrastructure")
        || lower.contains("infra")
        || lower.ends_with("-dao")
        || lower.ends_with("-dal")
        || lower.contains("repository")
        || lower.contains("mapper")
        || lower.contains("persistence")
    {
        return ("infrastructure", tr("基础设施层", "Infrastructure"));
    }
    if lower.contains("client")
        || lower.contains("sdk")
        || lower.contains("facade")
        || lower.ends_with("-dto")
        || lower.contains("contract")
        || lower.contains("feign")
    {
        return ("client", tr("契约/客户端", "Client / Contract"));
    }
    if lower.contains("common")
        || lower.contains("shared")
        || lower.ends_with("-base")
        || lower.ends_with("-util")
        || lower.ends_with("-utils")
        || lower.ends_with("-kit")
    {
        return ("common", tr("公共基础库", "Common / Shared"));
    }
    ("module", tr("业务模块", "Module"))
}

fn scan_module_source_stats(
    mod_dir: &Path,
    started_at: Option<SystemTime>,
) -> (u32, bool, Option<SystemTime>) {
    let mut roots = Vec::new();
    let mut visited_dirs: HashSet<String> = HashSet::new();
    for rel in ["src/main", "src", "app", "pages"] {
        let p = mod_dir.join(rel);
        if p.is_dir() && visited_dirs.insert(normalize_path_key(&p)) {
            roots.push(p);
            if rel == "src/main" {
                break;
            }
        }
    }
    if roots.is_empty() && mod_dir.is_dir() {
        visited_dirs.insert(normalize_path_key(mod_dir));
        roots.push(mod_dir.to_path_buf());
    } else if mod_dir.is_dir() {
        // Prevent upward symlinks (e.g. `src/main/loop -> ../..`) from escaping into `mod_dir`.
        visited_dirs.insert(normalize_path_key(mod_dir));
    }

    let threshold = started_at.map(|t| t + Duration::from_secs(2));
    let mut count = 0u32;
    let mut visited = 0usize;
    let mut modified_after_start = false;
    let mut latest: Option<SystemTime> = None;

    while let Some(dir) = roots.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            visited += 1;
            if visited > MAX_SOURCE_SCAN_FILES {
                return (count, modified_after_start, latest);
            }
            let path = entry.path();
            if path.is_dir() {
                if !is_ignored_dir(&path) && visited_dirs.insert(normalize_path_key(&path)) {
                    roots.push(path);
                }
                continue;
            }
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            if matches!(
                ext.as_str(),
                "java"
                    | "kt"
                    | "groovy"
                    | "scala"
                    | "ts"
                    | "tsx"
                    | "js"
                    | "jsx"
                    | "vue"
                    | "py"
                    | "svelte"
                    | "yml"
                    | "yaml"
                    | "properties"
                    | "xml"
            ) {
                if matches!(
                    ext.as_str(),
                    "java"
                        | "kt"
                        | "groovy"
                        | "scala"
                        | "ts"
                        | "tsx"
                        | "js"
                        | "jsx"
                        | "vue"
                        | "svelte"
                        | "py"
                ) {
                    count += 1;
                }
                if let Ok(mtime) = entry.metadata().and_then(|m| m.modified()) {
                    if latest.map(|l| mtime > l).unwrap_or(true) {
                        latest = Some(mtime);
                    }
                    if let Some(th) = threshold {
                        if mtime > th {
                            modified_after_start = true;
                        }
                    }
                }
            }
        }
    }

    (count, modified_after_start, latest)
}

fn has_module_build_output(mod_dir: &Path) -> bool {
    for rel in [
        "build/classes",
        "build/libs",
        "target/classes",
        "dist",
        ".next",
        ".nuxt",
    ] {
        let p = mod_dir.join(rel);
        if p.is_dir() {
            if let Ok(mut it) = fs::read_dir(&p) {
                if it.next().is_some() {
                    return true;
                }
            }
        }
    }
    false
}

fn find_latest_artifact(
    module_dir: &Path,
    service: &Service,
    started_at: Option<SystemTime>,
) -> Option<ArtifactInfo> {
    let threshold = started_at.map(|t| t + Duration::from_secs(2));
    let mut best: Option<(SystemTime, PathBuf, u64)> = None;

    if service.kind == "java_jar" {
        let wd = PathBuf::from(&service.working_dir);
        if let Some(jar_token) = service
            .command
            .split_whitespace()
            .skip_while(|t| *t != "-jar")
            .nth(1)
        {
            let clean = jar_token.trim_matches(['"', '\'']);
            let p = if Path::new(clean).is_absolute() {
                PathBuf::from(clean)
            } else {
                wd.join(clean)
            };
            if let Ok(meta) = fs::metadata(&p) {
                if meta.is_file() {
                    if let Ok(mtime) = meta.modified() {
                        best = Some((mtime, p, meta.len()));
                    }
                }
            }
        }
    }

    for rel in ["build/libs", "target"] {
        let dir = module_dir.join(rel);
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(fname) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let lower = fname.to_ascii_lowercase();
            if !lower.ends_with(".jar")
                || lower.ends_with("-plain.jar")
                || lower.ends_with("-sources.jar")
                || lower.ends_with("-javadoc.jar")
                || lower.ends_with("-tests.jar")
                || lower.ends_with(".jar.original")
            {
                continue;
            }
            if let Ok(meta) = entry.metadata() {
                if let Ok(mtime) = meta.modified() {
                    if best.as_ref().map(|(b, _, _)| mtime > *b).unwrap_or(true) {
                        best = Some((mtime, path, meta.len()));
                    }
                }
            }
        }
    }

    let (mtime, path, len) = best?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("app.jar")
        .to_string();
    let size_mb = ((len as f64 / (1024.0 * 1024.0)) * 100.0).round() / 100.0;
    Some(ArtifactInfo {
        name,
        path: display_path(&path),
        size_mb,
        updated_at: system_time_to_iso(mtime),
        is_newer_than_start: threshold.map(|th| mtime > th).unwrap_or(false),
    })
}

fn camel_to_kebab(input: &str) -> String {
    let mut out = String::new();
    for (i, ch) in input.chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if i > 0 {
                out.push('-');
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

pub(crate) fn parse_gradle_project_deps(
    clean_build: &str,
    known_ids: &HashSet<String>,
    known_by_leaf: &HashMap<String, String>,
) -> Vec<(String, String)> {
    static RE_PROJ: OnceLock<Regex> = OnceLock::new();
    static RE_TYPESAFE: OnceLock<Regex> = OnceLock::new();
    let re_proj = RE_PROJ.get_or_init(|| {
        Regex::new(
            r#"(runtimeOnly|implementation|api|compileOnly|testImplementation)?\s*\(?\s*project\s*\(\s*(?:path\s*[:=]\s*)?['"]([^'"]+)['"]"#,
        )
        .unwrap()
    });
    let re_typesafe = RE_TYPESAFE.get_or_init(|| {
        Regex::new(
            r#"(runtimeOnly|implementation|api|compileOnly)?\s*\(?\s*projects\.([A-Za-z0-9_.]+)"#,
        )
        .unwrap()
    });

    let mut out: Vec<(String, String)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    for cap in re_proj.captures_iter(clean_build) {
        let cfg = cap.get(1).map(|m| m.as_str()).unwrap_or("");
        if cfg == "testImplementation" {
            continue;
        }
        let raw_target = cap[2].trim();
        let normalized = if raw_target.starts_with(':') {
            raw_target.to_string()
        } else {
            format!(":{raw_target}")
        };
        let resolved = if known_ids.contains(&normalized) {
            Some(normalized)
        } else {
            let leaf = raw_target.rsplit(':').next().unwrap_or(raw_target);
            known_by_leaf.get(&leaf.to_ascii_lowercase()).cloned()
        };
        if let Some(target_id) = resolved {
            if seen.insert(target_id.clone()) {
                let scope = if cfg == "runtimeOnly" {
                    "runtime"
                } else {
                    "compile"
                };
                out.push((target_id, scope.to_string()));
            }
        }
    }

    for cap in re_typesafe.captures_iter(clean_build) {
        let cfg = cap.get(1).map(|m| m.as_str()).unwrap_or("");
        let accessor = cap[2].trim();
        let kebab_path = accessor
            .split('.')
            .map(camel_to_kebab)
            .collect::<Vec<_>>()
            .join(":");
        let candidate = format!(":{kebab_path}");
        let resolved = if known_ids.contains(&candidate) {
            Some(candidate)
        } else {
            let leaf = kebab_path.rsplit(':').next().unwrap_or(&kebab_path);
            known_by_leaf.get(&leaf.to_ascii_lowercase()).cloned()
        };
        if let Some(target_id) = resolved {
            if seen.insert(target_id.clone()) {
                let scope = if cfg == "runtimeOnly" {
                    "runtime"
                } else {
                    "compile"
                };
                out.push((target_id, scope.to_string()));
            }
        }
    }

    out
}

fn sanitize_jdbc_target(url: &str) -> String {
    let without_query = url.split('?').next().unwrap_or(url);
    let stripped = without_query.strip_prefix("jdbc:").unwrap_or(without_query);
    if let Some((_, rest)) = stripped.split_once("://") {
        rest.to_string()
    } else {
        stripped.to_string()
    }
}

fn detect_node_proxy_targets(pkg_dir: &Path) -> Vec<(String, String, String)> {
    static RE_TARGET: OnceLock<Regex> = OnceLock::new();
    let re =
        RE_TARGET.get_or_init(|| Regex::new(r#"target\s*:\s*['"](https?://[^'"]+)['"]"#).unwrap());
    let mut results = Vec::new();
    let mut seen = HashSet::new();

    for fname in [
        "vite.config.ts",
        "vite.config.mts",
        "vite.config.js",
        "vite.config.mjs",
        "vue.config.js",
        "vue.config.ts",
        "next.config.mjs",
        "next.config.js",
        "next.config.ts",
        "webpack.config.js",
    ] {
        let p = pkg_dir.join(fname);
        let Ok(content) = fs::read_to_string(&p) else {
            continue;
        };
        for cap in re.captures_iter(&content) {
            let target = cap[1].trim().to_string();
            if seen.insert(target.clone()) {
                results.push(("Vite/Dev Proxy".to_string(), target, fname.to_string()));
            }
        }
    }
    results
}

fn extract_port_from_url(url: &str) -> Option<u16> {
    static RE_URL_PORT: OnceLock<Regex> = OnceLock::new();
    let re = RE_URL_PORT.get_or_init(|| Regex::new(r":([0-9]{2,5})(?:/|$)").unwrap());
    re.captures(url).and_then(|c| c[1].parse::<u16>().ok())
}

fn detect_external_components(
    module_dir: &Path,
    config_files: &[String],
    build_texts: &[(String, String)],
    service_kind: &str,
) -> Vec<ExternalComponent> {
    let mut comps: Vec<ExternalComponent> = Vec::new();
    let mut seen_keys: HashSet<String> = HashSet::new();

    let mut push_comp = |kind: &str, name: &str, target: Option<String>, source: &str| {
        let key = format!("{kind}:{}", name.to_ascii_lowercase());
        if let Some(existing) = comps
            .iter_mut()
            .find(|c| c.kind == kind && c.name.eq_ignore_ascii_case(name))
        {
            if existing.target.is_none() && target.is_some() {
                existing.target = target;
                existing.source = source.to_string();
            }
            return;
        }
        if seen_keys.insert(key) {
            comps.push(ExternalComponent {
                kind: kind.to_string(),
                name: name.to_string(),
                target,
                source: source.to_string(),
            });
        }
    };

    if service_kind == "node" {
        for (label, target, src) in detect_node_proxy_targets(module_dir) {
            push_comp("proxy", &label, Some(target), &src);
        }
        if let Ok(raw) = fs::read_to_string(module_dir.join("package.json")) {
            if let Ok(pkg) = serde_json::from_str::<Value>(&raw) {
                let has_dep = |k: &str| {
                    pkg.get("dependencies").and_then(|d| d.get(k)).is_some()
                        || pkg.get("devDependencies").and_then(|d| d.get(k)).is_some()
                };
                if has_dep("vite") {
                    push_comp("runtime", "Vite", None, "package.json");
                }
                if has_dep("react") {
                    push_comp("runtime", "React", None, "package.json");
                }
                if has_dep("vue") {
                    push_comp("runtime", "Vue", None, "package.json");
                }
                if has_dep("next") {
                    push_comp("runtime", "Next.js", None, "package.json");
                }
                if has_dep("axios") {
                    push_comp("rpc", "Axios HTTP", None, "package.json");
                }
            }
        }
        return comps;
    }

    // JDBC URL extraction (works for yaml & properties)
    static RE_JDBC: OnceLock<Regex> = OnceLock::new();
    let re_jdbc =
        RE_JDBC.get_or_init(|| Regex::new(r##"(jdbc:[a-zA-Z0-9_:-]+://[^\s'"#]+)"##).unwrap());
    // 1. Inspect Spring config files for concrete targets (JDBC, Redis, Nacos, MQ, ES, etc.)
    for rel in config_files {
        let p = module_dir.join(rel);
        let Ok(content) = fs::read_to_string(&p) else {
            continue;
        };
        let lower = content.to_ascii_lowercase();
        let is_yaml = rel.ends_with(".yml") || rel.ends_with(".yaml");

        for cap in re_jdbc.captures_iter(&content) {
            let url = &cap[1];
            let url_low = url.to_ascii_lowercase();
            let db_name = if url_low.contains("mysql") || url_low.contains("mariadb") {
                "MySQL"
            } else if url_low.contains("postgresql") {
                "PostgreSQL"
            } else if url_low.contains("oracle") {
                "Oracle"
            } else if url_low.contains(":dm:") {
                "Dameng DM"
            } else if url_low.contains("clickhouse") {
                "ClickHouse"
            } else if url_low.contains("sqlserver") {
                "SQL Server"
            } else if url_low.contains(":h2:") {
                "H2"
            } else {
                "Database"
            };
            push_comp("database", db_name, Some(sanitize_jdbc_target(url)), rel);
        }

        // Redis
        let redis_host = if is_yaml {
            extract_yaml_value(&content, &["spring", "data", "redis", "host"])
                .or_else(|| extract_yaml_value(&content, &["spring", "redis", "host"]))
        } else {
            None
        };
        let redis_port = if is_yaml {
            extract_yaml_value(&content, &["spring", "data", "redis", "port"])
                .or_else(|| extract_yaml_value(&content, &["spring", "redis", "port"]))
        } else {
            None
        };
        if redis_host.is_some() || lower.contains("redisson") || lower.contains("spring.redis") {
            let target = match (redis_host, redis_port) {
                (Some(h), Some(pt)) => Some(format!("{h}:{pt}")),
                (Some(h), None) => Some(format!("{h}:6379")),
                _ => None,
            };
            push_comp("cache", "Redis", target, rel);
        }

        // Nacos
        let nacos_addr = if is_yaml {
            extract_yaml_value(
                &content,
                &["spring", "cloud", "nacos", "discovery", "server-addr"],
            )
            .or_else(|| {
                extract_yaml_value(
                    &content,
                    &["spring", "cloud", "nacos", "config", "server-addr"],
                )
            })
            .or_else(|| extract_yaml_value(&content, &["spring", "cloud", "nacos", "server-addr"]))
            .or_else(|| extract_yaml_value(&content, &["nacos", "config", "server-addr"]))
        } else {
            None
        };
        if nacos_addr.is_some() || lower.contains("nacos") {
            push_comp("registry", "Nacos", nacos_addr, rel);
        }

        // RabbitMQ / RocketMQ / Kafka
        if lower.contains("rabbitmq") || lower.contains("spring.rabbitmq") {
            let h = if is_yaml {
                extract_yaml_value(&content, &["spring", "rabbitmq", "host"])
            } else {
                None
            };
            push_comp("mq", "RabbitMQ", h, rel);
        }
        if lower.contains("rocketmq") {
            let h = if is_yaml {
                extract_yaml_value(&content, &["rocketmq", "name-server"])
            } else {
                None
            };
            push_comp("mq", "RocketMQ", h, rel);
        }
        if lower.contains("kafka") {
            let h = if is_yaml {
                extract_yaml_value(&content, &["spring", "kafka", "bootstrap-servers"])
            } else {
                None
            };
            push_comp("mq", "Kafka", h, rel);
        }

        // Elasticsearch / MongoDB / MinIO / Dubbo
        if lower.contains("elasticsearch") {
            push_comp("search", "Elasticsearch", None, rel);
        }
        if lower.contains("mongodb") {
            push_comp("database", "MongoDB", None, rel);
        }
        if lower.contains("minio") {
            let ep = if is_yaml {
                extract_yaml_value(&content, &["minio", "endpoint"])
            } else {
                None
            };
            push_comp("storage", "MinIO", ep, rel);
        }
        if lower.contains("dubbo") {
            push_comp("rpc", "Apache Dubbo", None, rel);
        }
    }

    // 2. Scan build files (Gradle / Maven / Python manifests)
    for (src_label, raw) in build_texts {
        let lower = raw.to_ascii_lowercase();
        let checks: [(&str, &str, &[&str]); 21] = [
            (
                "database",
                "MySQL",
                &["mysql-connector", "pymysql", "mysqlclient", "aiomysql"],
            ),
            (
                "database",
                "PostgreSQL",
                &["org.postgresql", "postgresql", "psycopg", "asyncpg"],
            ),
            ("database", "SQLAlchemy", &["sqlalchemy", "sqlmodel"]),
            ("database", "MyBatis-Plus", &["mybatis-plus"]),
            ("database", "MyBatis", &["mybatis-spring-boot"]),
            ("database", "MongoDB", &["pymongo", "motor", "beanie"]),
            (
                "cache",
                "Redis",
                &[
                    "spring-boot-starter-data-redis",
                    "redisson",
                    "redis",
                    "aioredis",
                ],
            ),
            ("mq", "Celery", &["celery"]),
            (
                "mq",
                "RabbitMQ",
                &["spring-boot-starter-amqp", "pika", "aio-pika"],
            ),
            ("mq", "RocketMQ", &["rocketmq-spring-boot"]),
            (
                "mq",
                "Kafka",
                &[
                    "spring-kafka",
                    "kafka-python",
                    "aiokafka",
                    "confluent-kafka",
                ],
            ),
            (
                "registry",
                "Nacos",
                &["alibaba-nacos", "nacos-discovery", "nacos-config"],
            ),
            ("rpc", "OpenFeign", &["spring-cloud-starter-openfeign"]),
            ("rpc", "Apache Dubbo", &["dubbo-spring-boot"]),
            (
                "search",
                "Elasticsearch",
                &["spring-boot-starter-data-elasticsearch", "elasticsearch"],
            ),
            ("storage", "MinIO", &["io.minio", "minio"]),
            (
                "docs",
                "Knife4j / OpenAPI",
                &["knife4j", "springdoc-openapi", "springfox"],
            ),
            (
                "auth",
                "Sa-Token / Security",
                &["sa-token", "spring-boot-starter-security"],
            ),
            (
                "rpc",
                "OpenAI / LLM",
                &["openai", "anthropic", "langchain", "litellm"],
            ),
            (
                "database",
                "Qdrant / Vector DB",
                &["qdrant-client", "pymilvus", "chromadb"],
            ),
            ("rpc", "HTTPX / Requests", &["httpx"]),
        ];
        for (kind, name, patterns) in checks {
            if patterns.iter().any(|pat| lower.contains(pat)) {
                push_comp(kind, name, None, src_label);
            }
        }
    }

    comps
}

fn is_key_project_file(name_low: &str) -> bool {
    matches!(
        name_low,
        "pom.xml"
            | "settings.gradle"
            | "settings.gradle.kts"
            | "build.gradle"
            | "build.gradle.kts"
            | "package.json"
            | "pnpm-workspace.yaml"
            | "pyproject.toml"
            | "requirements.txt"
            | "uv.lock"
            | "poetry.lock"
            | "manage.py"
            | ".env"
            | ".env.local"
            | "vite.config.ts"
            | "vite.config.js"
            | "vue.config.js"
            | "application.yml"
            | "application.yaml"
            | "application.properties"
            | "application-dev.yml"
            | "application-dev.yaml"
            | "application-local.yml"
            | "bootstrap.yml"
            | "bootstrap.yaml"
            | "dockerfile"
            | "docker-compose.yml"
    )
}

fn dir_entry_sort_key(
    path: &Path,
    tree_root: &Path,
    module_badges: &HashMap<String, (String, bool)>,
) -> (u8, String) {
    let name_low = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if path.is_dir() {
        let rel_low = rel_display(path, tree_root)
            .trim_matches('/')
            .to_ascii_lowercase();
        let prefix = format!("{rel_low}/");
        let is_current = module_badges.get(&rel_low).is_some_and(|(_, hl)| *hl)
            || module_badges
                .iter()
                .any(|(k, (_, hl))| *hl && k.starts_with(&prefix));
        if is_current {
            return (0, name_low);
        }
        let is_module = module_badges.contains_key(&rel_low)
            || module_badges.keys().any(|k| k.starts_with(&prefix));
        if is_module {
            return (1, name_low);
        }
        if matches!(
            name_low.as_str(),
            "src" | "app" | "config" | "packages" | "modules" | "services"
        ) {
            return (2, name_low);
        }
        if name_low.starts_with('_') || name_low.starts_with('.') {
            return (4, name_low);
        }
        return (3, name_low);
    }
    if is_key_project_file(&name_low) {
        (5, name_low)
    } else {
        (6, name_low)
    }
}

fn build_directory_tree(
    tree_root: &Path,
    module_badges: &HashMap<String, (String, bool)>,
    max_depth: usize,
) -> Vec<DirectoryNode> {
    let mut budget = MAX_TREE_NODES;
    let mut visited_dirs: HashSet<String> = HashSet::new();
    visited_dirs.insert(normalize_path_key(tree_root));

    fn walk(
        dir: &Path,
        tree_root: &Path,
        module_badges: &HashMap<String, (String, bool)>,
        depth: usize,
        max_depth: usize,
        budget: &mut usize,
        visited_dirs: &mut HashSet<String>,
    ) -> Vec<DirectoryNode> {
        if depth > max_depth || *budget == 0 {
            return Vec::new();
        }
        let Ok(entries) = fs::read_dir(dir) else {
            return Vec::new();
        };
        let mut items: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        items.sort_by_key(|p| dir_entry_sort_key(p, tree_root, module_badges));

        let mut nodes = Vec::new();
        for path in items {
            if *budget == 0 {
                break;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let is_dir = path.is_dir();
            if is_dir && is_ignored_dir(&path) {
                continue;
            }
            if !is_dir && name.starts_with('.') && name != ".env" && name != ".env.local" {
                continue;
            }

            let rel = rel_display(&path, tree_root);
            let rel_low = rel.to_ascii_lowercase();
            let name_low = name.to_ascii_lowercase();

            // At depth >= 2, keep directories and key config/build/entry files only so the tree stays crisp
            let is_key_file = is_key_project_file(&name_low);
            if !is_dir && depth >= 1 && !is_key_file {
                continue;
            }

            *budget = budget.saturating_sub(1);

            let (badge, highlight) = if let Some((b, hl)) = module_badges.get(&rel_low) {
                (Some(b.clone()), *hl)
            } else if is_key_file {
                let b = if name_low.starts_with("application") || name_low.starts_with("bootstrap")
                {
                    Some(crate::i18n::tr("配置", "Config").to_string())
                } else if name_low.ends_with(".gradle")
                    || name_low.ends_with(".gradle.kts")
                    || name_low == "pom.xml"
                {
                    Some(crate::i18n::tr("构建", "Build").to_string())
                } else if name_low == "package.json" || name_low.starts_with("vite.config") {
                    Some(crate::i18n::tr("前端配置", "Web Config").to_string())
                } else if matches!(
                    name_low.as_str(),
                    "pyproject.toml" | "requirements.txt" | "manage.py"
                ) {
                    Some(crate::i18n::tr("Python 配置", "Python Config").to_string())
                } else {
                    None
                };
                (b, false)
            } else {
                (None, false)
            };

            let children = if is_dir && depth < max_depth {
                // Skip descending into `src/test` or already-visited symlink cycle targets.
                if (name_low == "test" && depth >= 2)
                    || !visited_dirs.insert(normalize_path_key(&path))
                {
                    Vec::new()
                } else {
                    walk(
                        &path,
                        tree_root,
                        module_badges,
                        depth + 1,
                        max_depth,
                        budget,
                        visited_dirs,
                    )
                }
            } else {
                Vec::new()
            };

            nodes.push(DirectoryNode {
                name: name.to_string(),
                rel_path: rel,
                abs_path: display_path(&path),
                is_dir,
                badge,
                highlight,
                children,
            });
        }
        nodes
    }

    walk(
        tree_root,
        tree_root,
        module_badges,
        0,
        max_depth,
        &mut budget,
        &mut visited_dirs,
    )
}

fn infer_architecture_pattern(kind: &str, modules: &[ModuleNode], pkg_dir: &Path) -> String {
    use crate::i18n::tr;
    if kind == "python" {
        let pyproject = fs::read_to_string(pkg_dir.join("pyproject.toml")).unwrap_or_default();
        let reqs = fs::read_to_string(pkg_dir.join("requirements.txt")).unwrap_or_default();
        let hay = format!("{pyproject}\n{reqs}").to_ascii_lowercase();
        if pkg_dir.join("manage.py").is_file() || hay.contains("django") {
            return tr("Django Python 服务", "Django Python Service").into();
        }
        if hay.contains("fastapi") {
            return tr("FastAPI 异步服务", "FastAPI Async Service").into();
        }
        if hay.contains("streamlit") {
            return tr("Streamlit Python 应用", "Streamlit Python App").into();
        }
        if hay.contains("flask") {
            return tr("Flask Python 服务", "Flask Python Service").into();
        }
        return tr("Python 服务工程", "Python Service").into();
    }
    if kind == "node" {
        if let Ok(raw) = fs::read_to_string(pkg_dir.join("package.json")) {
            if let Ok(pkg) = serde_json::from_str::<Value>(&raw) {
                let has = |k: &str| {
                    pkg.get("dependencies").and_then(|d| d.get(k)).is_some()
                        || pkg.get("devDependencies").and_then(|d| d.get(k)).is_some()
                };
                if has("next") {
                    return tr("Next.js 全栈前端", "Next.js Full-Stack App").into();
                }
                if has("nuxt") {
                    return tr("Nuxt 前端工程", "Nuxt Web App").into();
                }
                if has("vite") && has("vue") {
                    return tr("Vite + Vue 前端工程", "Vite + Vue Web App").into();
                }
                if has("vite") && has("react") {
                    return tr("Vite + React 前端工程", "Vite + React Web App").into();
                }
                if has("vue") {
                    return tr("Vue 前端工程", "Vue Web App").into();
                }
                if has("react") {
                    return tr("React 前端工程", "React Web App").into();
                }
            }
        }
        return tr("Node.js 服务 / 前端工程", "Node.js Service / Web App").into();
    }

    if kind == "java_jar" {
        return tr("独立可执行 JAR 服务", "Standalone Executable JAR").into();
    }

    let java_mods: Vec<&ModuleNode> = modules.iter().filter(|m| m.role != "frontend").collect();
    if java_mods.len() > 1 {
        let ddd_layers: HashSet<&str> = java_mods
            .iter()
            .map(|m| m.role.as_str())
            .filter(|r| {
                matches!(
                    *r,
                    "adapter" | "app" | "domain" | "infrastructure" | "client"
                )
            })
            .collect();
        if ddd_layers.len() >= 2 {
            return tr(
                "COLA / DDD 多模块分层架构",
                "COLA / DDD Multi-Module Architecture",
            )
            .into();
        }
        return if kind == "java_gradle" {
            tr("Gradle 多模块后端架构", "Gradle Multi-Module Backend").into()
        } else {
            tr("Maven 多模块后端架构", "Maven Multi-Module Backend").into()
        };
    }

    tr(
        "Spring Boot 单模块服务",
        "Spring Boot Single-Module Service",
    )
    .into()
}

/// Inspects a service's real identity, internal multi-module component dependency graph,
/// external middleware components, built JAR artifact, and reference directory tree.
/// Strictly read-only (never writes any file into the user's workspace).
pub fn inspect_service_architecture(
    service: &Service,
    project: Option<&Project>,
    sibling_services: &[Service],
    started_at: Option<SystemTime>,
) -> AppResult<ServiceArchitecture> {
    let svc_root = PathBuf::from(&service.root_dir);
    let svc_wd = if service.working_dir.trim().is_empty() {
        svc_root.clone()
    } else {
        PathBuf::from(&service.working_dir)
    };
    let tree_root = project
        .map(|p| PathBuf::from(&p.root_dir))
        .filter(|p| p.is_dir() && svc_root.starts_with(p))
        .unwrap_or_else(|| svc_root.clone());

    let mut modules: Vec<ModuleNode> = Vec::new();
    let mut edges: Vec<ModuleEdge> = Vec::new();
    let mut build_texts: Vec<(String, String)> = Vec::new();
    let mut detected_app_name: Option<String> = None;
    let mut name_source: Option<String> = None;
    let mut main_class: Option<String> = None;
    let mut main_class_file: Option<String> = None;
    let mut context_path: Option<String> = None;
    let mut active_profiles: Vec<String> = Vec::new();
    let mut config_files: Vec<String> = Vec::new();
    let mut current_module_dir = svc_wd.clone();

    let build_tool_label: String;

    match service.kind.as_str() {
        "java_gradle" => {
            let has_wrapper =
                svc_root.join("gradlew.bat").is_file() || svc_root.join("gradlew").is_file();
            let settings_content = fs::read_to_string(svc_root.join("settings.gradle.kts"))
                .or_else(|_| fs::read_to_string(svc_root.join("settings.gradle")))
                .ok();
            let root_proj_name = settings_content
                .as_deref()
                .and_then(parse_gradle_root_project_name);
            let custom_dirs = settings_content
                .as_deref()
                .map(parse_gradle_project_dirs)
                .unwrap_or_default();
            let includes = settings_content
                .as_deref()
                .map(parse_gradle_includes)
                .unwrap_or_default();

            build_tool_label = if !includes.is_empty() {
                if has_wrapper {
                    "Gradle Multi-Project (Wrapper)".into()
                } else {
                    "Gradle Multi-Project".into()
                }
            } else if has_wrapper {
                "Gradle (Wrapper)".into()
            } else {
                "Gradle".into()
            };

            let current_mod_spec = if service.module_name.trim().is_empty() {
                String::new()
            } else if service.module_name.starts_with(':') {
                service.module_name.trim().to_string()
            } else {
                format!(":{}", service.module_name.trim())
            };

            if !includes.is_empty() {
                let mut known_ids: HashSet<String> = HashSet::new();
                let mut known_by_leaf: HashMap<String, String> = HashMap::new();
                let sibling_names: Vec<String> = includes
                    .iter()
                    .map(|s| s.rsplit(':').next().unwrap_or(s).to_string())
                    .collect();

                for mod_spec in &includes {
                    known_ids.insert(mod_spec.clone());
                    let leaf = mod_spec.rsplit(':').next().unwrap_or(mod_spec);
                    known_by_leaf.insert(leaf.to_ascii_lowercase(), mod_spec.clone());
                }

                if let Some(root_build) = read_gradle_build_file(&svc_root) {
                    build_texts.push(("build.gradle".into(), root_build));
                }

                for mod_spec in &includes {
                    let rel = custom_dirs
                        .get(mod_spec)
                        .cloned()
                        .unwrap_or_else(|| mod_spec.trim_start_matches(':').replace(':', "/"));
                    let mod_dir = svc_root.join(&rel);
                    if !mod_dir.is_dir() {
                        continue;
                    }
                    let mod_leaf = mod_spec
                        .rsplit(':')
                        .next()
                        .filter(|s| !s.is_empty())
                        .unwrap_or(&rel)
                        .to_string();
                    let is_current = !current_mod_spec.is_empty()
                        && (mod_spec.eq_ignore_ascii_case(&current_mod_spec)
                            || mod_leaf
                                .eq_ignore_ascii_case(service.module_name.trim_start_matches(':')));

                    let raw_build = read_gradle_build_file(&mod_dir).unwrap_or_default();
                    let clean_build = strip_gradle_comments(&raw_build);
                    if !raw_build.is_empty() {
                        build_texts.push((format!("{rel}/build.gradle"), raw_build));
                    }

                    let entry = find_java_main_entry(&mod_dir);
                    let spring_meta = inspect_spring_config(&mod_dir);
                    let is_runnable = entry.as_ref().map(|e| e.is_spring_boot).unwrap_or(false)
                        || (gradle_has_boot_plugin(&clean_build)
                            && !gradle_boot_jar_disabled(&clean_build)
                            && (entry.is_some() || !spring_meta.config_files.is_empty()))
                        || (gradle_has_application_plugin(&clean_build) && entry.is_some());

                    let (role, role_label) = classify_module_role(&mod_leaf, is_runnable, false);
                    let (source_files, modified_after_start, latest_mtime) =
                        scan_module_source_stats(&mod_dir, started_at);
                    let deps = parse_gradle_project_deps(&clean_build, &known_ids, &known_by_leaf);
                    let depends_on: Vec<String> = deps
                        .iter()
                        .filter(|(target, _)| target != mod_spec)
                        .map(|(target, _)| target.clone())
                        .collect();
                    for (target, scope) in deps {
                        if target != *mod_spec {
                            edges.push(ModuleEdge {
                                from: mod_spec.clone(),
                                to: target,
                                scope,
                            });
                        }
                    }

                    if is_current {
                        current_module_dir = mod_dir.clone();
                        let archive_name = parse_gradle_archive_base_name(&clean_build);
                        let (real_name, src) = resolve_real_java_service_name(
                            &mod_leaf,
                            &spring_meta,
                            archive_name.as_deref(),
                            entry.as_ref(),
                            root_proj_name.as_deref(),
                            svc_root.file_name().and_then(|s| s.to_str()),
                            &sibling_names,
                        );
                        detected_app_name = Some(real_name);
                        name_source = Some(src.to_string());
                        if let Some(ref ep) = entry {
                            main_class = Some(ep.full_class_name.clone());
                            main_class_file = Some(format!("{rel}/{}", ep.file_rel_path));
                        }
                        context_path = spring_meta.context_path.clone();
                        active_profiles = spring_meta.active_profiles.clone();
                        config_files = spring_meta.config_files.clone();
                    }

                    modules.push(ModuleNode {
                        id: mod_spec.clone(),
                        name: mod_leaf,
                        rel_path: rel_display(&mod_dir, &tree_root),
                        abs_path: display_path(&mod_dir),
                        role: role.into(),
                        role_label: role_label.into(),
                        is_current,
                        is_runnable,
                        main_class: entry.map(|e| e.full_class_name),
                        source_files,
                        has_build_output: has_module_build_output(&mod_dir),
                        modified_after_start,
                        last_modified_at: latest_mtime.map(system_time_to_iso),
                        depends_on,
                    });
                }
            } else {
                // Single-module Gradle
                current_module_dir = svc_root.clone();
                let raw_build = read_gradle_build_file(&svc_root).unwrap_or_default();
                let clean_build = strip_gradle_comments(&raw_build);
                if !raw_build.is_empty() {
                    build_texts.push(("build.gradle".into(), raw_build));
                }
                let entry = find_java_main_entry(&svc_root);
                let spring_meta = inspect_spring_config(&svc_root);
                let raw_name = root_proj_name
                    .as_deref()
                    .or_else(|| svc_root.file_name().and_then(|s| s.to_str()))
                    .unwrap_or(&service.name);
                let archive_name = parse_gradle_archive_base_name(&clean_build);
                let (real_name, src) = resolve_real_java_service_name(
                    raw_name,
                    &spring_meta,
                    archive_name.as_deref(),
                    entry.as_ref(),
                    root_proj_name.as_deref(),
                    svc_root.file_name().and_then(|s| s.to_str()),
                    &[],
                );
                detected_app_name = Some(real_name);
                name_source = Some(src.to_string());
                if let Some(ref ep) = entry {
                    main_class = Some(ep.full_class_name.clone());
                    main_class_file = Some(ep.file_rel_path.clone());
                }
                context_path = spring_meta.context_path;
                active_profiles = spring_meta.active_profiles;
                config_files = spring_meta.config_files;
                let (source_files, modified_after_start, latest_mtime) =
                    scan_module_source_stats(&svc_root, started_at);
                modules.push(ModuleNode {
                    id: raw_name.to_string(),
                    name: raw_name.to_string(),
                    rel_path: rel_display(&svc_root, &tree_root),
                    abs_path: display_path(&svc_root),
                    role: "entry".into(),
                    role_label: crate::i18n::tr("启动入口", "Entrypoint").into(),
                    is_current: true,
                    is_runnable: true,
                    main_class: main_class.clone(),
                    source_files,
                    has_build_output: has_module_build_output(&svc_root),
                    modified_after_start,
                    last_modified_at: latest_mtime.map(system_time_to_iso),
                    depends_on: Vec::new(),
                });
            }
        }
        "java_maven" => {
            let has_wrapper =
                svc_root.join("mvnw.cmd").is_file() || svc_root.join("mvnw").is_file();
            let root_xml = fs::read_to_string(svc_root.join("pom.xml")).unwrap_or_default();
            let root_pom = parse_pom_xml(&root_xml);
            if !root_xml.is_empty() {
                build_texts.push(("pom.xml".into(), root_xml));
            }
            build_tool_label = if !root_pom.modules.is_empty() {
                if has_wrapper {
                    "Maven Multi-Module (Wrapper)".into()
                } else {
                    "Maven Multi-Module".into()
                }
            } else if has_wrapper {
                "Maven (Wrapper)".into()
            } else {
                "Maven".into()
            };

            if !root_pom.modules.is_empty() {
                let mut leaf_modules: Vec<(String, PathBuf, ParsedPom)> = Vec::new();
                for m1 in &root_pom.modules {
                    let dir1 = svc_root.join(m1);
                    if !dir1.is_dir() {
                        continue;
                    }
                    let Ok(xml1) = fs::read_to_string(dir1.join("pom.xml")) else {
                        continue;
                    };
                    let pom1 = parse_pom_xml(&xml1);
                    build_texts.push((format!("{m1}/pom.xml"), xml1));
                    if !pom1.modules.is_empty() {
                        for m2 in &pom1.modules {
                            let dir2 = dir1.join(m2);
                            if !dir2.is_dir() {
                                continue;
                            }
                            let Ok(xml2) = fs::read_to_string(dir2.join("pom.xml")) else {
                                continue;
                            };
                            let pom2 = parse_pom_xml(&xml2);
                            let rel = format!(
                                "{}/{}",
                                m1.trim_end_matches('/'),
                                m2.trim_start_matches('/')
                            );
                            build_texts.push((format!("{rel}/pom.xml"), xml2));
                            leaf_modules.push((rel, dir2, pom2));
                        }
                    } else {
                        leaf_modules.push((m1.clone(), dir1, pom1));
                    }
                }

                let mut artifact_to_id: HashMap<String, String> = HashMap::new();
                let sibling_names: Vec<String> = leaf_modules
                    .iter()
                    .map(|(rel, dir, pom)| {
                        let art = pom.artifact_id.clone().unwrap_or_else(|| {
                            dir.file_name()
                                .and_then(|s| s.to_str())
                                .unwrap_or(rel)
                                .to_string()
                        });
                        artifact_to_id.insert(art.to_ascii_lowercase(), rel.clone());
                        art
                    })
                    .collect();

                for (rel, mod_dir, pom) in leaf_modules {
                    let art_name = pom.artifact_id.clone().unwrap_or_else(|| {
                        mod_dir
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or(&rel)
                            .to_string()
                    });
                    let is_current = !service.module_name.trim().is_empty()
                        && (rel.eq_ignore_ascii_case(service.module_name.trim())
                            || art_name.eq_ignore_ascii_case(service.module_name.trim()));
                    let entry = find_java_main_entry(&mod_dir);
                    let spring_meta = inspect_spring_config(&mod_dir);
                    let is_runnable = entry.as_ref().map(|e| e.is_spring_boot).unwrap_or(false)
                        || (pom.has_spring_boot_plugin_active
                            && (entry.is_some() || !spring_meta.config_files.is_empty()));
                    let (role, role_label) = classify_module_role(&art_name, is_runnable, false);
                    let (source_files, modified_after_start, latest_mtime) =
                        scan_module_source_stats(&mod_dir, started_at);

                    let mut depends_on = Vec::new();
                    for dep_art in &pom.dependency_artifact_ids {
                        if let Some(target_rel) = artifact_to_id.get(&dep_art.to_ascii_lowercase())
                        {
                            if target_rel != &rel && !depends_on.contains(target_rel) {
                                depends_on.push(target_rel.clone());
                                edges.push(ModuleEdge {
                                    from: rel.clone(),
                                    to: target_rel.clone(),
                                    scope: "compile".into(),
                                });
                            }
                        }
                    }

                    if is_current {
                        current_module_dir = mod_dir.clone();
                        let (real_name, src) = resolve_real_java_service_name(
                            &art_name,
                            &spring_meta,
                            pom.final_name.as_deref(),
                            entry.as_ref(),
                            root_pom.artifact_id.as_deref(),
                            svc_root.file_name().and_then(|s| s.to_str()),
                            &sibling_names,
                        );
                        detected_app_name = Some(real_name);
                        name_source = Some(src.to_string());
                        if let Some(ref ep) = entry {
                            main_class = Some(ep.full_class_name.clone());
                            main_class_file = Some(format!("{rel}/{}", ep.file_rel_path));
                        }
                        context_path = spring_meta.context_path.clone();
                        active_profiles = spring_meta.active_profiles.clone();
                        config_files = spring_meta.config_files.clone();
                    }

                    modules.push(ModuleNode {
                        id: rel.clone(),
                        name: art_name,
                        rel_path: rel_display(&mod_dir, &tree_root),
                        abs_path: display_path(&mod_dir),
                        role: role.into(),
                        role_label: role_label.into(),
                        is_current,
                        is_runnable,
                        main_class: entry.map(|e| e.full_class_name),
                        source_files,
                        has_build_output: has_module_build_output(&mod_dir),
                        modified_after_start,
                        last_modified_at: latest_mtime.map(system_time_to_iso),
                        depends_on,
                    });
                }
            } else {
                // Single-module Maven
                current_module_dir = svc_root.clone();
                let entry = find_java_main_entry(&svc_root);
                let spring_meta = inspect_spring_config(&svc_root);
                let raw_name = root_pom
                    .artifact_id
                    .as_deref()
                    .or_else(|| svc_root.file_name().and_then(|s| s.to_str()))
                    .unwrap_or(&service.name);
                let (real_name, src) = resolve_real_java_service_name(
                    raw_name,
                    &spring_meta,
                    root_pom.final_name.as_deref(),
                    entry.as_ref(),
                    root_pom.artifact_id.as_deref(),
                    svc_root.file_name().and_then(|s| s.to_str()),
                    &[],
                );
                detected_app_name = Some(real_name);
                name_source = Some(src.to_string());
                if let Some(ref ep) = entry {
                    main_class = Some(ep.full_class_name.clone());
                    main_class_file = Some(ep.file_rel_path.clone());
                }
                context_path = spring_meta.context_path;
                active_profiles = spring_meta.active_profiles;
                config_files = spring_meta.config_files;
                let (source_files, modified_after_start, latest_mtime) =
                    scan_module_source_stats(&svc_root, started_at);
                modules.push(ModuleNode {
                    id: raw_name.to_string(),
                    name: raw_name.to_string(),
                    rel_path: rel_display(&svc_root, &tree_root),
                    abs_path: display_path(&svc_root),
                    role: "entry".into(),
                    role_label: crate::i18n::tr("启动入口", "Entrypoint").into(),
                    is_current: true,
                    is_runnable: true,
                    main_class: main_class.clone(),
                    source_files,
                    has_build_output: has_module_build_output(&svc_root),
                    modified_after_start,
                    last_modified_at: latest_mtime.map(system_time_to_iso),
                    depends_on: Vec::new(),
                });
            }
        }
        "node" => {
            current_module_dir = svc_wd.clone();
            let pm = if svc_wd.join("pnpm-lock.yaml").is_file()
                || svc_root.join("pnpm-lock.yaml").is_file()
            {
                "pnpm"
            } else if svc_wd.join("yarn.lock").is_file() || svc_root.join("yarn.lock").is_file() {
                "yarn"
            } else if svc_wd.join("bun.lockb").is_file() || svc_wd.join("bun.lock").is_file() {
                "bun"
            } else {
                "npm"
            };
            build_tool_label = format!("Node.js ({pm})");
            if let Ok(raw) = fs::read_to_string(svc_wd.join("package.json")) {
                config_files.push("package.json".into());
                if let Ok(pkg) = serde_json::from_str::<Value>(&raw) {
                    if let Some(n) = pkg
                        .get("name")
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    {
                        detected_app_name = Some(n.to_string());
                        name_source = Some("package.json".into());
                    }
                }
            }
            for cfg in [
                "vite.config.ts",
                "vite.config.js",
                "vue.config.js",
                "next.config.mjs",
                "next.config.ts",
            ] {
                if svc_wd.join(cfg).is_file() {
                    config_files.push(cfg.into());
                }
            }
            let (source_files, modified_after_start, latest_mtime) =
                scan_module_source_stats(&svc_wd, started_at);
            modules.push(ModuleNode {
                id: service.name.clone(),
                name: service.name.clone(),
                rel_path: rel_display(&svc_wd, &tree_root),
                abs_path: display_path(&svc_wd),
                role: "frontend".into(),
                role_label: crate::i18n::tr("前端工程", "Frontend").into(),
                is_current: true,
                is_runnable: true,
                main_class: Some(service.command.clone()),
                source_files,
                has_build_output: has_module_build_output(&svc_wd),
                modified_after_start,
                last_modified_at: latest_mtime.map(system_time_to_iso),
                depends_on: Vec::new(),
            });
        }
        "python" => {
            current_module_dir = svc_wd.clone();
            let has_uv = svc_wd.join("uv.lock").is_file() || svc_root.join("uv.lock").is_file();
            let has_poetry =
                svc_wd.join("poetry.lock").is_file() || svc_root.join("poetry.lock").is_file();
            let has_venv = crate::toolchain::find_local_python_venv(&svc_wd, &svc_root).is_some();
            build_tool_label = if has_uv {
                "Python (uv)".into()
            } else if has_poetry {
                "Python (Poetry)".into()
            } else if has_venv {
                "Python (.venv)".into()
            } else {
                "Python".into()
            };

            if let Ok(raw) = fs::read_to_string(svc_wd.join("pyproject.toml")) {
                config_files.push("pyproject.toml".into());
                if let Some(n) = crate::scanner::parse_pyproject_name(&raw) {
                    detected_app_name = Some(n);
                    name_source = Some("pyproject.toml".into());
                }
                build_texts.push(("pyproject.toml".into(), raw));
            }
            if let Ok(raw) = fs::read_to_string(svc_wd.join("requirements.txt")) {
                config_files.push("requirements.txt".into());
                build_texts.push(("requirements.txt".into(), raw));
            }
            for env_f in [".env", ".env.local", "manage.py"] {
                if svc_wd.join(env_f).is_file() {
                    config_files.push(env_f.into());
                }
            }
            let (source_files, modified_after_start, latest_mtime) =
                scan_module_source_stats(&svc_wd, started_at);
            modules.push(ModuleNode {
                id: service.name.clone(),
                name: service.name.clone(),
                rel_path: rel_display(&svc_wd, &tree_root),
                abs_path: display_path(&svc_wd),
                role: "entry".into(),
                role_label: crate::i18n::tr("Python 服务", "Python Service").into(),
                is_current: true,
                is_runnable: true,
                main_class: Some(service.command.clone()),
                source_files,
                has_build_output: has_venv,
                modified_after_start,
                last_modified_at: latest_mtime.map(system_time_to_iso),
                depends_on: Vec::new(),
            });
        }
        _ => {
            build_tool_label = if service.kind == "java_jar" {
                "Executable JAR".into()
            } else {
                "Custom Process".into()
            };
            let spring_meta = inspect_spring_config(&current_module_dir);
            if let Some(n) = spring_meta.app_name {
                detected_app_name = Some(n);
                name_source = Some("spring.application.name".into());
            }
            context_path = spring_meta.context_path;
            active_profiles = spring_meta.active_profiles;
            config_files = spring_meta.config_files;
        }
    }

    // Cross-service frontend <-> backend proxy relationship detection
    let mut sibling_service_links: Vec<String> = Vec::new();
    let current_id = modules
        .iter()
        .find(|m| m.is_current)
        .map(|m| m.id.clone())
        .unwrap_or_else(|| service.name.clone());

    if service.kind == "node" {
        let proxies = detect_node_proxy_targets(&current_module_dir);
        for (_, target_url, src_file) in proxies {
            if let Some(target_port) = extract_port_from_url(&target_url) {
                for sib in sibling_services {
                    if sib.id != service.id && sib.expected_port == Some(target_port) {
                        sibling_service_links.push(crate::tf!(
                            "代理转发至后端服务 {} (:{target_port} · {src_file})",
                            "Proxies to backend {} (:{target_port} · {src_file})",
                            sib.name
                        ));
                        let sib_id = format!("svc:{}", sib.name);
                        if !modules.iter().any(|m| m.id == sib_id) {
                            modules.push(ModuleNode {
                                id: sib_id.clone(),
                                name: sib.name.clone(),
                                rel_path: rel_display(Path::new(&sib.working_dir), &tree_root),
                                abs_path: sib.working_dir.clone(),
                                role: "entry".into(),
                                role_label: crate::i18n::tr("后端服务", "Backend Service").into(),
                                is_current: false,
                                is_runnable: true,
                                main_class: None,
                                source_files: 0,
                                has_build_output: false,
                                modified_after_start: false,
                                last_modified_at: None,
                                depends_on: Vec::new(),
                            });
                            edges.push(ModuleEdge {
                                from: current_id.clone(),
                                to: sib_id,
                                scope: "proxy".into(),
                            });
                        }
                    }
                }
            }
        }
    } else if let Some(my_port) = service.expected_port {
        // Check if any sibling Node service proxies to this backend port!
        for sib in sibling_services {
            if sib.id == service.id || sib.kind != "node" {
                continue;
            }
            let sib_dir = PathBuf::from(&sib.working_dir);
            let proxies = detect_node_proxy_targets(&sib_dir);
            let hits_me = proxies
                .iter()
                .any(|(_, url, _)| extract_port_from_url(url) == Some(my_port));
            if hits_me || sib_dir.starts_with(&tree_root) {
                if hits_me {
                    sibling_service_links.push(crate::tf!(
                        "前端 {} 代理调用本服务 (:{my_port})",
                        "Frontend {} proxies to this service (:{my_port})",
                        sib.name
                    ));
                } else {
                    sibling_service_links.push(crate::tf!(
                        "同项目前端服务 {} ({})",
                        "Sibling frontend {} ({})",
                        sib.name,
                        sib.expected_port
                            .map(|p| format!(":{p}"))
                            .unwrap_or_else(|| "Node".into())
                    ));
                }
                let sib_id = format!("fe:{}", sib.name);
                if !modules.iter().any(|m| m.id == sib_id) {
                    let (sf, mod_after, mtime) = scan_module_source_stats(&sib_dir, started_at);
                    modules.push(ModuleNode {
                        id: sib_id.clone(),
                        name: sib.name.clone(),
                        rel_path: rel_display(&sib_dir, &tree_root),
                        abs_path: display_path(&sib_dir),
                        role: "frontend".into(),
                        role_label: crate::i18n::tr("前端工程", "Frontend").into(),
                        is_current: false,
                        is_runnable: true,
                        main_class: Some(sib.command.clone()),
                        source_files: sf,
                        has_build_output: has_module_build_output(&sib_dir),
                        modified_after_start: mod_after,
                        last_modified_at: mtime.map(system_time_to_iso),
                        depends_on: if hits_me {
                            vec![current_id.clone()]
                        } else {
                            Vec::new()
                        },
                    });
                    if hits_me {
                        edges.push(ModuleEdge {
                            from: sib_id,
                            to: current_id.clone(),
                            scope: "proxy".into(),
                        });
                    }
                }
            }
        }
    }

    let external_components = detect_external_components(
        &current_module_dir,
        &config_files,
        &build_texts,
        &service.kind,
    );
    let latest_artifact = find_latest_artifact(&current_module_dir, service, started_at);
    let architecture_pattern =
        infer_architecture_pattern(&service.kind, &modules, &current_module_dir);

    // Standalone subdirectory services (e.g., `repo/web-ui` without multi-module edges) should
    // scope their directory tree to the service's own folder instead of unrelated parent docs/scratch dirs.
    let single_subdir_service = modules.len() <= 1
        && edges.is_empty()
        && current_module_dir.is_dir()
        && current_module_dir != tree_root;
    let dir_tree_root = if single_subdir_service {
        current_module_dir.clone()
    } else {
        tree_root.clone()
    };

    let mut module_badges: HashMap<String, (String, bool)> = HashMap::new();
    for m in &modules {
        let rel = rel_display(Path::new(&m.abs_path), &dir_tree_root);
        let key = rel.trim_matches('/').to_ascii_lowercase();
        if !key.is_empty() && !key.starts_with("..") {
            module_badges.insert(key, (m.role_label.clone(), m.is_current));
        }
    }
    let directory_tree = build_directory_tree(&dir_tree_root, &module_badges, 3);

    Ok(ServiceArchitecture {
        service_id: service.id.clone(),
        detected_app_name,
        name_source,
        main_class,
        main_class_file,
        context_path,
        active_profiles,
        config_files,
        build_tool_label,
        architecture_pattern,
        root_dir: display_path(&dir_tree_root),
        modules,
        edges,
        external_components,
        directory_tree,
        latest_artifact,
        sibling_service_links,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspects_cola_gradle_topology_real_name_middleware_and_directory_tree() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("demo-workspace");
        fs::create_dir_all(root.join("demo-app/src/main/java/com/demo/app")).unwrap();
        fs::create_dir_all(root.join("demo-controller/src/main/java/com/demo/web")).unwrap();
        fs::create_dir_all(root.join("demo-infrastructure/src/main/java/com/demo/infra")).unwrap();
        fs::create_dir_all(root.join("start/src/main/java/com/demo")).unwrap();
        fs::create_dir_all(root.join("start/src/main/resources")).unwrap();
        fs::create_dir_all(root.join("demo-ui/src")).unwrap();

        fs::write(root.join("gradlew.bat"), "@echo off\n").unwrap();
        fs::write(
            root.join("settings.gradle"),
            "rootProject.name = 'demo-platform'\ninclude 'demo-app', 'demo-controller', 'demo-infrastructure', 'start'\n",
        )
        .unwrap();
        fs::write(
            root.join("start/build.gradle"),
            "plugins { id 'org.springframework.boot' version '3.3.0' }\ndependencies {\n  implementation project(':demo-controller')\n  implementation project(':demo-app')\n  implementation project(':demo-infrastructure')\n}\n",
        )
        .unwrap();
        fs::write(
            root.join("demo-controller/build.gradle"),
            "dependencies { implementation project(':demo-app') }\n",
        )
        .unwrap();
        fs::write(
            root.join("demo-app/build.gradle"),
            "dependencies { implementation project(':demo-infrastructure') }\n",
        )
        .unwrap();
        fs::write(
            root.join("demo-infrastructure/build.gradle"),
            "dependencies { implementation 'com.mysql:mysql-connector-j:8.0.33'\n implementation 'org.springframework.boot:spring-boot-starter-data-redis' }\n",
        )
        .unwrap();
        fs::write(
            root.join("start/src/main/java/com/demo/DemoServerApplication.java"),
            "package com.demo;\n@SpringBootApplication\npublic class DemoServerApplication { public static void main(String[] args) {} }\n",
        )
        .unwrap();
        fs::write(
            root.join("start/src/main/resources/application.yml"),
            "spring:\n  application:\n    name: demo-order-backend\n  profiles:\n    active: dev\n  datasource:\n    url: jdbc:mysql://127.0.0.1:3306/demo_db?useSSL=false\n  redis:\n    host: 127.0.0.1\n    port: 6379\nserver:\n  port: 8787\n  servlet:\n    context-path: /api\n",
        )
        .unwrap();
        fs::write(
            root.join("demo-ui/package.json"),
            r#"{"name":"demo-ui","dependencies":{"vite":"^6.0.0","vue":"^3.5.0"}}"#,
        )
        .unwrap();
        fs::write(
            root.join("demo-ui/vite.config.ts"),
            "export default { server: { port: 9898, proxy: { '/api': { target: 'http://127.0.0.1:8787' } } } }",
        )
        .unwrap();

        let backend_svc = Service {
            id: "svc-back".into(),
            project_id: "proj-1".into(),
            name: "start".into(),
            kind: "java_gradle".into(),
            root_dir: root.to_string_lossy().to_string(),
            working_dir: root.to_string_lossy().to_string(),
            module_name: ":start".into(),
            command: "gradlew.bat :start:bootRun".into(),
            pre_command: "gradlew.bat :start:assemble -x test".into(),
            jdk_id: None,
            jvm_args: String::new(),
            spring_profile: String::new(),
            env_json: "{}".into(),
            expected_port: Some(8787),
            auto_start_order: 0,
            auto_build_before_start: false,
            sort_order: 0,
            created_at: String::new(),
            updated_at: String::new(),
        };
        let ui_svc = Service {
            id: "svc-ui".into(),
            project_id: "proj-1".into(),
            name: "demo-ui".into(),
            kind: "node".into(),
            root_dir: root.join("demo-ui").to_string_lossy().to_string(),
            working_dir: root.join("demo-ui").to_string_lossy().to_string(),
            module_name: String::new(),
            command: "pnpm run dev".into(),
            pre_command: String::new(),
            jdk_id: None,
            jvm_args: String::new(),
            spring_profile: String::new(),
            env_json: "{}".into(),
            expected_port: Some(9898),
            auto_start_order: 1,
            auto_build_before_start: false,
            sort_order: 1,
            created_at: String::new(),
            updated_at: String::new(),
        };

        let arch =
            inspect_service_architecture(&backend_svc, None, &[backend_svc.clone(), ui_svc], None)
                .unwrap();
        assert_eq!(
            arch.detected_app_name.as_deref(),
            Some("demo-order-backend")
        );
        assert_eq!(
            arch.main_class.as_deref(),
            Some("com.demo.DemoServerApplication")
        );
        assert_eq!(arch.context_path.as_deref(), Some("/api"));
        assert_eq!(arch.active_profiles, vec!["dev"]);
        assert!(arch.architecture_pattern.contains("COLA / DDD"));
        assert!(arch
            .edges
            .iter()
            .any(|e| e.from == ":start" && e.to == ":demo-controller"));
        assert!(arch
            .edges
            .iter()
            .any(|e| e.from == ":demo-controller" && e.to == ":demo-app"));
        assert!(arch
            .edges
            .iter()
            .any(|e| e.from == ":demo-app" && e.to == ":demo-infrastructure"));
        assert!(arch
            .edges
            .iter()
            .any(|e| e.from == "fe:demo-ui" && e.to == ":start" && e.scope == "proxy"));
        assert!(arch
            .external_components
            .iter()
            .any(|c| c.name == "MySQL" && c.target.as_deref() == Some("127.0.0.1:3306/demo_db")));
        assert!(arch
            .external_components
            .iter()
            .any(|c| c.name == "Redis" && c.target.as_deref() == Some("127.0.0.1:6379")));
        assert!(!arch.directory_tree.is_empty());
        // Current module (`start`) should be prioritized at the top of the directory tree.
        assert_eq!(arch.directory_tree[0].name, "start");
        assert!(arch.directory_tree[0].highlight);
    }

    #[test]
    fn directory_tree_scopes_standalone_subdir_and_ranks_modules_ahead_of_docs() {
        let tmp = tempfile::tempdir().unwrap();
        let workspace = tmp.path().join("acme-workspace");
        let ui_dir = workspace.join("web-ui");
        fs::create_dir_all(workspace.join("_scratch_preview")).unwrap();
        fs::create_dir_all(workspace.join("docs/notes")).unwrap();
        fs::create_dir_all(ui_dir.join("src/components")).unwrap();
        fs::create_dir_all(ui_dir.join("public")).unwrap();
        fs::write(
            ui_dir.join("package.json"),
            r#"{"name":"web-ui","dependencies":{"react":"19.0.0"}}"#,
        )
        .unwrap();

        let project = Project {
            id: "proj-1".into(),
            name: "acme-workspace".into(),
            root_dir: workspace.to_string_lossy().to_string(),
            default_jdk_id: None,
            default_maven_id: None,
            default_gradle_id: None,
            wait_for_port_ready: false,
            notes: String::new(),
            sort_order: 0,
            created_at: String::new(),
            updated_at: String::new(),
        };
        let ui_svc = Service {
            id: "svc-ui".into(),
            project_id: "proj-1".into(),
            name: "web-ui".into(),
            kind: "node".into(),
            root_dir: ui_dir.to_string_lossy().to_string(),
            working_dir: ui_dir.to_string_lossy().to_string(),
            module_name: String::new(),
            command: "pnpm run dev".into(),
            pre_command: String::new(),
            jdk_id: None,
            jvm_args: String::new(),
            spring_profile: String::new(),
            env_json: "{}".into(),
            expected_port: Some(9898),
            auto_start_order: 0,
            auto_build_before_start: false,
            sort_order: 0,
            created_at: String::new(),
            updated_at: String::new(),
        };

        let arch = inspect_service_architecture(
            &ui_svc,
            Some(&project),
            std::slice::from_ref(&ui_svc),
            None,
        )
        .unwrap();
        // Standalone subdirectory frontend should root its directory tree at `web-ui`, not parent workspace.
        assert!(
            arch.root_dir.ends_with("web-ui"),
            "expected root_dir to end with web-ui, got {}",
            arch.root_dir
        );
        assert!(arch
            .directory_tree
            .iter()
            .all(|n| n.name != "_scratch_preview" && n.name != "docs"));
        // `src` should appear first inside `web-ui`.
        assert_eq!(arch.directory_tree[0].name, "src");
    }

    #[test]
    fn inspects_python_fastapi_architecture_middleware_and_ignores_venv() {
        let tmp = tempfile::tempdir().unwrap();
        let py_dir = tmp.path().join("ai-backend");
        fs::create_dir_all(py_dir.join("app/routers")).unwrap();
        fs::create_dir_all(py_dir.join(".venv/Lib/site-packages")).unwrap();
        fs::create_dir_all(py_dir.join("venv/Scripts")).unwrap();
        fs::write(py_dir.join("uv.lock"), "version = 1\n").unwrap();
        fs::write(
            py_dir.join("pyproject.toml"),
            r#"[project]
name = "agent-service"
dependencies = ["fastapi", "uvicorn", "sqlalchemy", "psycopg[binary]", "redis", "celery", "openai"]
"#,
        )
        .unwrap();
        fs::write(
            py_dir.join("app/main.py"),
            "from fastapi import FastAPI\napp = FastAPI()\n",
        )
        .unwrap();
        fs::write(py_dir.join("app/routers/chat.py"), "def chat(): pass\n").unwrap();

        let py_svc = Service {
            id: "svc-py".into(),
            project_id: "proj-py".into(),
            name: "ai-backend".into(),
            kind: "python".into(),
            root_dir: py_dir.to_string_lossy().to_string(),
            working_dir: py_dir.to_string_lossy().to_string(),
            module_name: String::new(),
            command: "uv run uvicorn app.main:app --reload --port 8000".into(),
            pre_command: "uv sync".into(),
            jdk_id: None,
            jvm_args: String::new(),
            spring_profile: String::new(),
            env_json: "{}".into(),
            expected_port: Some(8000),
            auto_start_order: 0,
            auto_build_before_start: false,
            sort_order: 0,
            created_at: String::new(),
            updated_at: String::new(),
        };

        let arch = inspect_service_architecture(&py_svc, None, std::slice::from_ref(&py_svc), None)
            .unwrap();
        assert_eq!(arch.detected_app_name.as_deref(), Some("agent-service"));
        assert_eq!(arch.build_tool_label, "Python (uv)");
        assert!(arch.architecture_pattern.contains("FastAPI"));
        assert_eq!(arch.modules[0].source_files, 2);
        assert!(arch
            .external_components
            .iter()
            .any(|c| c.name == "PostgreSQL"));
        assert!(arch.external_components.iter().any(|c| c.name == "Redis"));
        assert!(arch.external_components.iter().any(|c| c.name == "Celery"));
        assert!(arch
            .external_components
            .iter()
            .any(|c| c.name == "OpenAI / LLM"));
        assert!(arch
            .directory_tree
            .iter()
            .all(|n| n.name != ".venv" && n.name != "venv"));
    }

    #[cfg(unix)]
    #[test]
    fn inspector_handles_symlink_cycles_without_looping_or_duplicate_counts() {
        use std::os::unix::fs::symlink;

        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("cyclic-app");
        fs::create_dir_all(dir.join("src/main/java/com/demo")).unwrap();
        fs::write(
            dir.join("pom.xml"),
            "<project><artifactId>cyclic-app</artifactId></project>",
        )
        .unwrap();
        fs::write(
            dir.join("src/main/java/com/demo/App.java"),
            "@SpringBootApplication\npublic class App {}",
        )
        .unwrap();
        // Create cyclic symlinks at both source root and project root levels.
        symlink(
            dir.join("src/main"),
            dir.join("src/main/java/com/demo/loop-src"),
        )
        .unwrap();
        symlink(&dir, dir.join("loop-root")).unwrap();

        let svc = Service {
            id: "svc-cyc".into(),
            project_id: "p-cyc".into(),
            name: "cyclic-app".into(),
            kind: "java_maven".into(),
            root_dir: dir.to_string_lossy().to_string(),
            working_dir: dir.to_string_lossy().to_string(),
            module_name: String::new(),
            command: "mvn spring-boot:run".into(),
            pre_command: String::new(),
            jdk_id: None,
            jvm_args: String::new(),
            spring_profile: String::new(),
            env_json: "{}".into(),
            expected_port: None,
            auto_start_order: 0,
            auto_build_before_start: false,
            sort_order: 0,
            created_at: String::new(),
            updated_at: String::new(),
        };

        let arch = inspect_service_architecture(&svc, None, std::slice::from_ref(&svc), None)
            .expect("inspector must terminate cleanly on symlink cycles");
        assert_eq!(arch.modules[0].source_files, 1);
        let loop_node = arch
            .directory_tree
            .iter()
            .find(|n| n.name == "loop-root")
            .expect("cyclic symlink entry may appear as leaf");
        assert!(
            loop_node.children.is_empty(),
            "cyclic symlink directory must not recursively expand its children"
        );
    }
}
