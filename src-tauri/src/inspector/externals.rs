//! External components (databases, caches, brokers, proxies) referenced by a service's config and build files.

use super::*;

fn sanitize_jdbc_target(url: &str) -> String {
    let without_query = url.split('?').next().unwrap_or(url);
    let stripped = without_query.strip_prefix("jdbc:").unwrap_or(without_query);
    if let Some((_, rest)) = stripped.split_once("://") {
        rest.to_string()
    } else {
        stripped.to_string()
    }
}

pub(super) fn detect_node_proxy_targets(pkg_dir: &Path) -> Vec<(String, String, String)> {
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

pub(super) fn extract_port_from_url(url: &str) -> Option<u16> {
    static RE_URL_PORT: OnceLock<Regex> = OnceLock::new();
    let re = RE_URL_PORT.get_or_init(|| Regex::new(r":([0-9]{2,5})(?:/|$)").unwrap());
    re.captures(url).and_then(|c| c[1].parse::<u16>().ok())
}

pub(super) fn detect_external_components(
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
        // Raw `go.mod` also lists indirect modules. Its direct requirements arrive as build text.
        if rel == "go.mod" {
            continue;
        }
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

    // 2. Scan build files (Gradle / Maven / Python / Go manifests)
    for (src_label, raw) in build_texts {
        let lower = raw.to_ascii_lowercase();
        let checks: [(&str, &str, &[&str]); 26] = [
            (
                "database",
                "MySQL",
                &[
                    "mysql-connector",
                    "pymysql",
                    "mysqlclient",
                    "aiomysql",
                    "go-sql-driver/mysql",
                    "gorm.io/driver/mysql",
                ],
            ),
            (
                "database",
                "PostgreSQL",
                &[
                    "org.postgresql",
                    "postgresql",
                    "psycopg",
                    "asyncpg",
                    "github.com/lib/pq",
                    "jackc/pgx",
                    "gorm.io/driver/postgres",
                ],
            ),
            (
                "database",
                "SQLite",
                &[
                    "mattn/go-sqlite3",
                    "modernc.org/sqlite",
                    "gorm.io/driver/sqlite",
                ],
            ),
            ("database", "SQLAlchemy", &["sqlalchemy", "sqlmodel"]),
            ("database", "GORM", &["gorm.io/gorm"]),
            ("database", "MyBatis-Plus", &["mybatis-plus"]),
            ("database", "MyBatis", &["mybatis-spring-boot"]),
            (
                "database",
                "MongoDB",
                &["pymongo", "motor", "beanie", "mongo-driver"],
            ),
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
                &[
                    "spring-boot-starter-amqp",
                    "pika",
                    "aio-pika",
                    "rabbitmq/amqp091-go",
                    "streadway/amqp",
                ],
            ),
            (
                "mq",
                "RocketMQ",
                &["rocketmq-spring-boot", "rocketmq-client-go"],
            ),
            (
                "mq",
                "Kafka",
                &[
                    "spring-kafka",
                    "kafka-python",
                    "aiokafka",
                    "confluent-kafka",
                    "segmentio/kafka-go",
                    "ibm/sarama",
                    "shopify/sarama",
                ],
            ),
            ("mq", "NATS", &["nats-io/nats.go"]),
            ("registry", "etcd", &["go.etcd.io/etcd"]),
            ("rpc", "gRPC", &["google.golang.org/grpc"]),
            (
                "registry",
                "Nacos",
                &[
                    "alibaba-nacos",
                    "nacos-discovery",
                    "nacos-config",
                    "nacos-sdk-go",
                ],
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
