use super::*;
use crate::inspector::parse_gradle_project_deps;
use crate::scanner::{
    parse_gradle_includes, parse_gradle_project_dirs, parse_pom_xml, read_gradle_build_file,
    strip_gradle_comments,
};

#[derive(Default)]
pub(super) struct Graph {
    aliases: HashMap<String, Vec<PathBuf>>,
    edges: HashMap<PathBuf, Vec<PathBuf>>,
}

fn key(name: &str) -> String {
    name.trim()
        .trim_start_matches("./")
        .trim_start_matches(':')
        .replace(['\\', ':'], "/")
        .trim_end_matches('/')
        .to_ascii_lowercase()
}

impl Graph {
    pub(super) fn maven<'a>(root: &Path, dirs: impl Iterator<Item = &'a PathBuf>) -> Self {
        let mut graph = Self::default();
        let mut dependencies = Vec::new();
        let mut artifacts: HashMap<String, Vec<PathBuf>> = HashMap::new();
        for dir in dirs {
            let Ok(xml) = fs::read_to_string(root.join(dir).join("pom.xml")) else {
                continue;
            };
            let pom = parse_pom_xml(&xml);
            graph
                .aliases
                .insert(key(&dir.to_string_lossy()), vec![dir.clone()]);
            if let Some(id) = pom.artifact_id {
                artifacts.entry(key(&id)).or_default().push(dir.clone());
            }
            dependencies.push((dir, pom.dependency_artifact_ids));
        }
        for (dir, deps) in dependencies {
            let paths = deps
                .iter()
                .filter_map(|id| artifacts.get(&key(id)))
                .flatten()
                .cloned()
                .collect();
            graph.edges.insert(dir.clone(), paths);
        }
        for (id, dirs) in artifacts {
            graph.aliases.entry(id).or_insert(dirs);
        }
        graph
    }

    pub(super) fn gradle<'a>(root: &Path, dirs: impl Iterator<Item = &'a PathBuf>) -> Self {
        let settings = ["settings.gradle.kts", "settings.gradle"]
            .iter()
            .find_map(|name| fs::read_to_string(root.join(name)).ok())
            .unwrap_or_default();
        let custom = parse_gradle_project_dirs(&settings);
        let mut ids: HashSet<_> = parse_gradle_includes(&settings).into_iter().collect();
        ids.extend(custom.keys().cloned());
        let mut builds = HashMap::new();
        for dir in dirs {
            if let Some(text) = read_gradle_build_file(&root.join(dir)) {
                let id = format!(":{}", dir.to_string_lossy().replace(['/', '\\'], ":"));
                ids.insert(id);
                builds.insert(dir.clone(), strip_gradle_comments(&text));
            }
        }
        let mut graph = Self::default();
        for id in &ids {
            let rel = custom
                .get(id)
                .cloned()
                .unwrap_or_else(|| id.trim_start_matches(':').replace(':', "/"));
            graph.aliases.insert(key(id), vec![PathBuf::from(rel)]);
        }
        for (dir, text) in builds {
            let paths = parse_gradle_project_deps(&text, &ids, &HashMap::new())
                .into_iter()
                .filter_map(|(id, _)| graph.aliases.get(&key(&id)))
                .flatten()
                .cloned()
                .collect();
            graph.edges.insert(dir, paths);
        }
        graph
    }

    pub(super) fn scope(&self, module: &str) -> Option<HashSet<PathBuf>> {
        // 手动配置或缺少构建文件时无法可靠推断依赖，保留原先的全工程检测。
        let mut pending = self.aliases.get(&key(module))?.clone();
        let mut seen = HashSet::new();
        while let Some(path) = pending.pop() {
            if seen.insert(path.clone()) {
                pending.extend(self.edges.get(&path)?.iter().cloned());
            }
        }
        Some(seen)
    }
}
