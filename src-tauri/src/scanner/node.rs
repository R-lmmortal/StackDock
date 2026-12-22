//! Node.js Single Package & Monorepo Scanner

use super::*;

fn detect_package_manager(pkg_dir: &Path, workspace_root: &Path) -> &'static str {
    for dir in [pkg_dir, workspace_root] {
        if dir.join("pnpm-lock.yaml").is_file() {
            return "pnpm";
        }
        if dir.join("yarn.lock").is_file() {
            return "yarn";
        }
        if dir.join("bun.lockb").is_file() || dir.join("bun.lock").is_file() {
            return "bun";
        }
        if dir.join("package-lock.json").is_file() {
            return "npm";
        }
    }
    "npm"
}

fn expand_workspace_patterns(root: &Path, patterns: &[String]) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    seen.insert(normalize_path_key(root));
    for raw in patterns {
        let pat = raw.trim().trim_matches(['"', '\'']);
        if pat.is_empty() || pat.starts_with('!') {
            continue;
        }
        if let Some(prefix) = pat.strip_suffix("/*").or_else(|| pat.strip_suffix("/**")) {
            let parent = root.join(prefix);
            if let Ok(entries) = fs::read_dir(&parent) {
                let mut children: Vec<PathBuf> = entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_dir() && !is_ignored_dir(p))
                    .collect();
                children.sort();
                for child in children {
                    if seen.insert(normalize_path_key(&child)) {
                        dirs.push(child);
                    }
                }
            }
        } else {
            let direct = root.join(pat);
            if direct.is_dir()
                && !is_ignored_dir(&direct)
                && seen.insert(normalize_path_key(&direct))
            {
                dirs.push(direct);
            }
        }
    }
    dirs
}

fn parse_pnpm_workspace_yaml(root: &Path) -> Vec<String> {
    let p = root.join("pnpm-workspace.yaml");
    let Ok(content) = fs::read_to_string(p) else {
        return Vec::new();
    };
    let mut patterns = Vec::new();
    let mut in_packages = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with("packages:") {
            in_packages = true;
            continue;
        }
        if in_packages {
            if let Some(rest) = trimmed.strip_prefix('-') {
                let item = rest.trim().trim_matches(['"', '\'']);
                if !item.is_empty() {
                    patterns.push(item.to_string());
                }
            } else if !line.starts_with(' ') && !line.starts_with('\t') {
                in_packages = false;
            }
        }
    }
    patterns
}

fn detect_vite_config_port(pkg_dir: &Path) -> Option<u16> {
    static RE_PORT: OnceLock<Regex> = OnceLock::new();
    let re = RE_PORT.get_or_init(|| Regex::new(r"\bport\s*:\s*([0-9]{2,5})").unwrap());
    for fname in [
        "vite.config.ts",
        "vite.config.mts",
        "vite.config.js",
        "vite.config.mjs",
    ] {
        if let Ok(content) = fs::read_to_string(pkg_dir.join(fname)) {
            if let Some(cap) = re.captures(&content) {
                if let Ok(p) = cap[1].parse::<u16>() {
                    if p > 0 {
                        return Some(p);
                    }
                }
            }
        }
    }
    None
}

fn extract_node_port(pkg_dir: &Path, script_cmd: &str, pkg: &Value) -> Option<u16> {
    static RE_FLAG_PORT: OnceLock<Regex> = OnceLock::new();
    let re = RE_FLAG_PORT
        .get_or_init(|| Regex::new(r"(?:--port|-p|PORT=)\s*=?\s*([0-9]{2,5})").unwrap());
    if let Some(c) = re.captures(script_cmd) {
        if let Ok(p) = c[1].parse::<u16>() {
            if p > 0 {
                return Some(p);
            }
        }
    }
    if let Some(vp) = detect_vite_config_port(pkg_dir) {
        return Some(vp);
    }
    let lower = script_cmd.to_ascii_lowercase();
    if lower.contains("vite") {
        return Some(5173);
    }
    if lower.contains("next ") || lower == "next" || lower.contains("react-scripts") {
        return Some(3000);
    }
    if lower.contains("nuxt") {
        return Some(3000);
    }
    if lower.contains("vue-cli-service") {
        return Some(8080);
    }
    if pkg
        .get("devDependencies")
        .and_then(|d| d.get("vite"))
        .is_some()
    {
        return Some(5173);
    }
    None
}

pub(super) fn scan_node_workspace(
    ws_root: &Path,
    project_root: &Path,
    candidates: &mut Vec<ScannedServiceCandidate>,
    visited: &mut HashSet<String>,
) {
    let mut patterns = parse_pnpm_workspace_yaml(ws_root);

    if let Ok(raw) = fs::read_to_string(ws_root.join("package.json")) {
        if let Ok(pkg) = serde_json::from_str::<Value>(&raw) {
            if let Some(ws) = pkg.get("workspaces") {
                if let Some(arr) = ws.as_array() {
                    for v in arr {
                        if let Some(s) = v.as_str() {
                            patterns.push(s.to_string());
                        }
                    }
                } else if let Some(arr) = ws.get("packages").and_then(|p| p.as_array()) {
                    for v in arr {
                        if let Some(s) = v.as_str() {
                            patterns.push(s.to_string());
                        }
                    }
                }
            }
        }
    }

    if ws_root.join("package.json").is_file() {
        scan_node_package(ws_root, ws_root, candidates, visited);
    }

    let child_dirs = expand_workspace_patterns(ws_root, &patterns);
    for dir in child_dirs {
        if dir.join("package.json").is_file() {
            scan_node_package(&dir, ws_root, candidates, visited);
        }
    }

    let _ = project_root;
    visited.insert(normalize_path_key(ws_root));
}

pub(super) fn scan_node_package(
    pkg_dir: &Path,
    ws_root: &Path,
    candidates: &mut Vec<ScannedServiceCandidate>,
    visited: &mut HashSet<String>,
) {
    let key = normalize_path_key(pkg_dir);
    if !visited.insert(key) {
        return;
    }

    let Ok(raw) = fs::read_to_string(pkg_dir.join("package.json")) else {
        return;
    };
    let Ok(pkg) = serde_json::from_str::<Value>(&raw) else {
        return;
    };

    let Some(scripts) = pkg.get("scripts").and_then(|s| s.as_object()) else {
        return;
    };

    let preferred_scripts = ["dev", "serve", "start", "dev:local", "start:dev"];
    let chosen = preferred_scripts
        .iter()
        .find_map(|&k| scripts.get(k).and_then(|v| v.as_str()).map(|cmd| (k, cmd)));

    let Some((script_name, script_body)) = chosen else {
        return;
    };

    let pm = detect_package_manager(pkg_dir, ws_root);
    let pkg_name = pkg
        .get("name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            pkg_dir
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("node-app")
                .to_string()
        });

    let working_dir = display_path(pkg_dir);
    let root_dir = display_path(ws_root);
    let rel_mod = pkg_dir
        .strip_prefix(ws_root)
        .ok()
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default();

    let port = extract_node_port(pkg_dir, script_body, &pkg);
    let command = format!("{pm} run {script_name}");

    candidates.push(ScannedServiceCandidate {
        name: pkg_name,
        kind: "node".into(),
        root_dir,
        working_dir,
        module_name: rel_mod,
        command,
        pre_command: format!("{pm} install"),
        expected_port: port,
        description: crate::tf!(
            "Node.js 前端/服务 ({pm} · {script_name})",
            "Node.js App / Service ({pm} · {script_name})"
        ),
        recommended: true,
        runtime_id: None,
    });
}
