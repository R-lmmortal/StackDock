//! Bounded reference directory tree with module badges.

use super::*;

const MAX_TREE_NODES: usize = 120;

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
            | "go.mod"
            | "go.work"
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
            "src"
                | "app"
                | "config"
                | "packages"
                | "modules"
                | "services"
                | "cmd"
                | "internal"
                | "pkg"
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

pub(super) fn build_directory_tree(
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
                } else if matches!(name_low.as_str(), "go.mod" | "go.work") {
                    Some(crate::i18n::tr("Go 配置", "Go Config").to_string())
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
