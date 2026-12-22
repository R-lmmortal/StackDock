//! Architecture pattern inference from module roles and layout.

use super::*;

pub(super) fn infer_architecture_pattern(
    kind: &str,
    modules: &[ModuleNode],
    pkg_dir: &Path,
) -> String {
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
    if kind == "go" {
        let go_mod = fs::read_to_string(pkg_dir.join("go.mod")).unwrap_or_default();
        return match crate::scanner::detect_go_framework(&go_mod) {
            Some(name) => crate::tf!("{name} Go 服务", "{name} Go Service"),
            None => tr("Go 服务工程", "Go Service").into(),
        };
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
