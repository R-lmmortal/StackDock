//! Maven Scanner (single module + up to 2-level nested aggregators)

use super::*;

#[derive(Debug, Default)]
pub(crate) struct ParsedPom {
    pub artifact_id: Option<String>,
    pub final_name: Option<String>,
    pub packaging: Option<String>,
    pub modules: Vec<String>,
    pub dependency_artifact_ids: Vec<String>,
    pub has_spring_boot_plugin_active: bool,
}

fn strip_xml_comments(xml: &str) -> String {
    static RE_COMMENT: OnceLock<Regex> = OnceLock::new();
    let re = RE_COMMENT.get_or_init(|| Regex::new(r"(?s)<!--.*?-->").unwrap());
    re.replace_all(xml, "").into_owned()
}

fn strip_xml_block(xml: &str, tag: &str) -> String {
    let pattern = format!(r"(?s)<{tag}\b[^>]*>.*?</{tag}>");
    if let Ok(re) = Regex::new(&pattern) {
        re.replace_all(xml, "").into_owned()
    } else {
        xml.to_string()
    }
}

fn extract_first_tag(xml: &str, tag: &str) -> Option<String> {
    let pattern = format!(r"(?s)<{tag}\b[^>]*>\s*([^<]+?)\s*</{tag}>");
    let re = Regex::new(&pattern).ok()?;
    re.captures(xml).map(|c| c[1].trim().to_string())
}

fn has_active_spring_boot_maven_plugin(clean_xml: &str) -> bool {
    static RE_PLUGIN: OnceLock<Regex> = OnceLock::new();
    let re = RE_PLUGIN.get_or_init(|| {
        Regex::new(r"(?s)<plugin\b[^>]*>.*?spring-boot-maven-plugin.*?</plugin>").unwrap()
    });
    for m in re.find_iter(clean_xml) {
        let block = m.as_str();
        if !block.contains("<skip>true</skip>") {
            return true;
        }
    }
    false
}

pub(crate) fn parse_pom_xml(content: &str) -> ParsedPom {
    let clean = strip_xml_comments(content);

    static RE_MODULES_BLOCK: OnceLock<Regex> = OnceLock::new();
    static RE_MODULE_ITEM: OnceLock<Regex> = OnceLock::new();
    static RE_DEP_BLOCK: OnceLock<Regex> = OnceLock::new();
    static RE_DEP_ITEM: OnceLock<Regex> = OnceLock::new();
    let re_block =
        RE_MODULES_BLOCK.get_or_init(|| Regex::new(r"(?s)<modules>(.*?)</modules>").unwrap());
    let re_item =
        RE_MODULE_ITEM.get_or_init(|| Regex::new(r"(?s)<module>\s*([^<]+?)\s*</module>").unwrap());
    let re_deps =
        RE_DEP_BLOCK.get_or_init(|| Regex::new(r"(?s)<dependencies>(.*?)</dependencies>").unwrap());
    let re_dep_art = RE_DEP_ITEM.get_or_init(|| {
        Regex::new(
            r"(?s)<dependency\b[^>]*>.*?<artifactId>\s*([^<]+?)\s*</artifactId>.*?</dependency>",
        )
        .unwrap()
    });

    let mut modules = Vec::new();
    let mut seen_mod = HashSet::new();
    for block_cap in re_block.captures_iter(&clean) {
        for item_cap in re_item.captures_iter(&block_cap[1]) {
            let m = item_cap[1].trim().replace('\\', "/");
            if !m.is_empty() && seen_mod.insert(m.clone()) {
                modules.push(m);
            }
        }
    }

    let without_dep_mgmt = strip_xml_block(&clean, "dependencyManagement");
    let mut dependency_artifact_ids = Vec::new();
    let mut seen_dep = HashSet::new();
    for block_cap in re_deps.captures_iter(&without_dep_mgmt) {
        for dep_cap in re_dep_art.captures_iter(&block_cap[1]) {
            let art = dep_cap[1].trim().to_string();
            if !art.is_empty() && seen_dep.insert(art.clone()) {
                dependency_artifact_ids.push(art);
            }
        }
    }

    let final_name = extract_first_tag(&clean, "finalName").and_then(|v| clean_config_scalar(&v));
    let has_spring_boot_plugin_active = has_active_spring_boot_maven_plugin(&clean);

    let mut top = clean;
    for tag in [
        "parent",
        "dependencies",
        "dependencyManagement",
        "build",
        "profiles",
        "reporting",
        "repositories",
        "pluginRepositories",
        "modules",
    ] {
        top = strip_xml_block(&top, tag);
    }

    ParsedPom {
        artifact_id: extract_first_tag(&top, "artifactId"),
        final_name,
        packaging: extract_first_tag(&top, "packaging"),
        modules,
        dependency_artifact_ids,
        has_spring_boot_plugin_active,
    }
}

fn maven_wrapper_cmd(root: &Path) -> (&'static str, bool) {
    #[cfg(windows)]
    {
        if root.join("mvnw.cmd").is_file() {
            return ("mvnw.cmd", true);
        }
        ("mvn", false)
    }
    #[cfg(not(windows))]
    {
        if root.join("mvnw").is_file() {
            return ("./mvnw", true);
        }
        ("mvn", false)
    }
}

pub(super) fn scan_maven_root(
    maven_root: &Path,
    candidates: &mut Vec<ScannedServiceCandidate>,
    warnings: &mut Vec<String>,
    visited: &mut HashSet<String>,
    visited_jars: &mut HashSet<String>,
) {
    let root_key = normalize_path_key(maven_root);
    if !visited.insert(root_key) {
        return;
    }

    let Ok(root_xml) = fs::read_to_string(maven_root.join("pom.xml")) else {
        return;
    };
    let root_pom = parse_pom_xml(&root_xml);
    let (mvn_cmd, has_wrapper) = maven_wrapper_cmd(maven_root);
    let root_str = display_path(maven_root);

    if !has_wrapper {
        warnings.push(crate::tf!(
            "Maven 目录 {} 未包含 mvnw，将使用 `mvn`（如未加入系统 PATH，请在「工具链」登记 Maven 目录）",
            "Maven directory {} has no mvnw wrapper; `mvn` will be used (register Maven in Toolchains if not on PATH)",
            root_str
        ));
    }

    if root_pom.modules.is_empty() {
        let packaging = root_pom.packaging.as_deref().unwrap_or("jar");
        let entry = find_java_main_entry(maven_root);
        let spring_meta = inspect_spring_config(maven_root);
        let has_cfg = !spring_meta.config_files.is_empty();
        let is_runnable = entry.as_ref().map(|e| e.is_spring_boot).unwrap_or(false)
            || (root_pom.has_spring_boot_plugin_active && (entry.is_some() || has_cfg))
            || (packaging != "pom" && has_cfg && entry.is_some());

        if packaging != "pom" || is_runnable {
            let raw_name = root_pom.artifact_id.as_deref().unwrap_or_else(|| {
                maven_root
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("maven-app")
            });
            let dir_name = maven_root.file_name().and_then(|s| s.to_str());
            let (name, _) = if is_runnable {
                resolve_real_java_service_name(
                    raw_name,
                    &spring_meta,
                    root_pom.final_name.as_deref(),
                    entry.as_ref(),
                    root_pom.artifact_id.as_deref(),
                    dir_name,
                    &[],
                )
            } else {
                (
                    raw_name.to_string(),
                    crate::i18n::tr("模块目录", "module directory"),
                )
            };
            let port = spring_meta.server_port;
            let desc = if let Some(ref ep) = entry {
                crate::tf!(
                    "Maven 可启动服务 · {}",
                    "Maven runnable service · {}",
                    ep.class_name
                )
            } else if root_pom.has_spring_boot_plugin_active {
                crate::i18n::tr("Maven Spring Boot 服务", "Maven Spring Boot service").into()
            } else {
                crate::i18n::tr(
                    "Maven 单模块项目（未检测到启动类）",
                    "Maven single-module project (no entrypoint detected)",
                )
                .into()
            };
            candidates.push(ScannedServiceCandidate {
                name,
                kind: "java_maven".into(),
                root_dir: root_str.clone(),
                working_dir: root_str,
                module_name: String::new(),
                command: format!("{mvn_cmd} spring-boot:run"),
                pre_command: format!("{mvn_cmd} compile -DskipTests"),
                expected_port: port,
                description: desc,
                recommended: is_runnable,
                runtime_id: None,
            });
        }
        scan_jars_in_dir(maven_root, maven_root, false, candidates, visited_jars);
        return;
    }

    // Collect up to 2 levels of nested aggregator modules
    let mut leaf_modules: Vec<(String, PathBuf, ParsedPom)> = Vec::new();
    for m1 in &root_pom.modules {
        let dir1 = maven_root.join(m1);
        if !dir1.is_dir() || !visited.insert(normalize_path_key(&dir1)) {
            continue;
        }
        let Ok(xml1) = fs::read_to_string(dir1.join("pom.xml")) else {
            continue;
        };
        let pom1 = parse_pom_xml(&xml1);
        if !pom1.modules.is_empty() {
            for m2 in &pom1.modules {
                let dir2 = dir1.join(m2);
                if !dir2.is_dir() || !visited.insert(normalize_path_key(&dir2)) {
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
                leaf_modules.push((rel, dir2, pom2));
            }
        } else {
            leaf_modules.push((m1.clone(), dir1, pom1));
        }
    }

    let sibling_names: Vec<String> = leaf_modules
        .iter()
        .map(|(rel, dir, pom)| {
            pom.artifact_id.clone().unwrap_or_else(|| {
                dir.file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or(rel)
                    .to_string()
            })
        })
        .collect();
    let dir_name = maven_root.file_name().and_then(|s| s.to_str());

    for (rel_path, mod_dir, pom) in leaf_modules {
        let packaging = pom.packaging.as_deref().unwrap_or("jar");
        let entry = find_java_main_entry(&mod_dir);
        let spring_meta = inspect_spring_config(&mod_dir);
        let has_cfg = !spring_meta.config_files.is_empty();
        let is_boot_entry = entry.as_ref().map(|e| e.is_spring_boot).unwrap_or(false);
        let is_runnable =
            is_boot_entry || (pom.has_spring_boot_plugin_active && (entry.is_some() || has_cfg));

        if packaging == "pom" && !is_runnable {
            continue;
        }
        let raw_name = pom.artifact_id.clone().unwrap_or_else(|| {
            mod_dir
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(&rel_path)
                .to_string()
        });
        let (name, name_src) = if is_runnable {
            resolve_real_java_service_name(
                &raw_name,
                &spring_meta,
                pom.final_name.as_deref(),
                entry.as_ref(),
                root_pom.artifact_id.as_deref(),
                dir_name,
                &sibling_names,
            )
        } else {
            (
                raw_name.clone(),
                crate::i18n::tr("模块目录", "module directory"),
            )
        };
        let port = spring_meta.server_port;
        let desc = if let Some(ref ep) = entry {
            let src_note = if name != raw_name {
                crate::tf!(" · 识别自 {name_src}", " · from {name_src}")
            } else {
                String::new()
            };
            if ep.is_spring_boot {
                crate::tf!(
                    "Maven Spring Boot 启动模块 · {} ({rel_path}{src_note})",
                    "Maven Spring Boot entrypoint · {} ({rel_path}{src_note})",
                    ep.class_name
                )
            } else {
                crate::tf!(
                    "Maven 可执行模块 · {} ({rel_path}{src_note})",
                    "Maven runnable module · {} ({rel_path}{src_note})",
                    ep.class_name
                )
            }
        } else if pom.has_spring_boot_plugin_active && has_cfg {
            crate::tf!(
                "Maven Spring Boot 模块 ({rel_path})",
                "Maven Spring Boot module ({rel_path})"
            )
        } else {
            crate::tf!(
                "Maven 库/分层模块（无启动类 · {rel_path}）",
                "Maven library module (no entrypoint · {rel_path})"
            )
        };

        let pl_arg = if rel_path.chars().any(char::is_whitespace) {
            format!("\"{rel_path}\"")
        } else {
            rel_path.clone()
        };
        candidates.push(ScannedServiceCandidate {
            name,
            kind: "java_maven".into(),
            root_dir: root_str.clone(),
            working_dir: root_str.clone(),
            module_name: rel_path.clone(),
            command: format!("{mvn_cmd} -pl {pl_arg} spring-boot:run"),
            pre_command: format!("{mvn_cmd} -pl {pl_arg} -am install -DskipTests"),
            expected_port: port,
            description: desc,
            recommended: is_runnable,
            runtime_id: None,
        });

        scan_jars_in_dir(&mod_dir, maven_root, false, candidates, visited_jars);
    }
}
