use super::*;
use std::collections::HashSet;
mod graph;
use graph::Graph;
const INTERVAL: Duration = Duration::from_secs(12);
const MANIFESTS: [&str; 6] = [
    "pom.xml",
    "build.gradle",
    "build.gradle.kts",
    "settings.gradle",
    "settings.gradle.kts",
    "gradle/libs.versions.toml",
];
type Change = (&'static str, String);

#[derive(Default)]
pub(super) struct ChangeCache {
    java: HashMap<PathBuf, (Instant, Changes)>,
    go: HashMap<String, (Instant, go::GoChanges)>,
}

impl ChangeCache {
    pub(super) fn retain_roots(&mut self, services: &HashMap<String, Service>) {
        let roots: HashSet<_> = services.values().map(|s| Path::new(&s.root_dir)).collect();
        self.java.retain(|path, _| roots.contains(path.as_path()));
        self.go.retain(|id, _| services.contains_key(id));
    }

    pub(super) fn check(&mut self, svc: &Service, started: SystemTime) -> Option<Change> {
        if svc.kind == "go" {
            let entry = self
                .go
                .entry(svc.id.clone())
                .and_modify(|(last, changes)| {
                    if last.elapsed() >= INTERVAL {
                        *changes = go::GoChanges::scan(svc);
                        *last = Instant::now();
                    }
                })
                .or_insert_with(|| (Instant::now(), go::GoChanges::scan(svc)));
            return entry.1.since(started + Duration::from_secs(2));
        }
        if !matches!(svc.kind.as_str(), "java_gradle" | "java_maven") {
            return detect_service_staleness(svc, started);
        }
        let root = Path::new(&svc.root_dir);
        if self
            .java
            .get(root)
            .is_none_or(|(last, _)| last.elapsed() >= INTERVAL)
        {
            let mut changes = self.java.remove(root).map(|(_, c)| c).unwrap_or_default();
            changes.refresh(root);
            self.java.insert(root.into(), (Instant::now(), changes));
        }
        self.java[root]
            .1
            .since(svc, started + Duration::from_secs(2))
    }
}

#[derive(Default)]
pub(super) struct Changes {
    modules: HashMap<PathBuf, Stamp>,
    manifests: HashMap<PathBuf, SystemTime>,
    maven: Graph,
    gradle: Graph,
}

#[derive(Default)]
struct Stamp {
    deps: Option<SystemTime>,
    jar: Option<SystemTime>,
    source: Option<SystemTime>,
}

fn modified(p: &Path) -> Option<SystemTime> {
    p.metadata().ok()?.modified().ok()
}

fn visit(dir: &Path, mut f: impl FnMut(PathBuf, bool)) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_file() || kind.is_dir() {
            f(entry.path(), kind.is_dir());
        }
    }
}

fn newest_source(root: &Path) -> Option<SystemTime> {
    let mut stack = vec![root.join("src/main")];
    let mut latest = None;
    while let Some(dir) = stack.pop() {
        visit(&dir, |path, is_dir| {
            if is_dir {
                stack.push(path);
            } else {
                latest = latest.max(modified(&path));
            }
        });
    }
    latest
}

fn jar(path: &Path) -> bool {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    name.ends_with(".jar")
        && !["-sources.jar", "-javadoc.jar", "-plain.jar"]
            .iter()
            .any(|s| name.ends_with(s))
}

impl Stamp {
    fn module(&mut self, dir: &Path, manifests: &mut HashMap<PathBuf, SystemTime>) {
        for name in MANIFESTS {
            let path = dir.join(name);
            if let Some(time) = modified(&path) {
                self.deps = self.deps.max(Some(time));
                manifests.insert(path, time);
            }
        }
        for out in ["target", "build/libs"] {
            visit(&dir.join(out), |p, folder| {
                if !folder && jar(&p) {
                    self.jar = self.jar.max(modified(&p));
                }
            });
        }
        self.source = newest_source(dir);
    }
}

impl Changes {
    pub(super) fn scan(root: &Path) -> Self {
        let mut changes = Self::default();
        changes.refresh(root);
        changes
    }

    fn refresh(&mut self, root: &Path) {
        self.modules.clear();
        let mut manifests = HashMap::new();
        let mut stack = vec![root.to_path_buf()];
        while let Some(dir) = stack.pop() {
            let mut stamp = Stamp::default();
            stamp.module(&dir, &mut manifests);
            if stamp.deps.is_some() || stamp.source.is_some() || stamp.jar.is_some() {
                let rel = dir.strip_prefix(root).expect("扫描目录位于工程内");
                self.modules.insert(rel.to_path_buf(), stamp);
            }
            visit(&dir, |p, is_dir| {
                let name = p.file_name().unwrap_or_default().to_string_lossy();
                if !is_dir || name.starts_with('.') {
                    return;
                }
                if !matches!(
                    name.as_ref(),
                    "target" | "build" | "dist" | "node_modules" | "src" | "out" | "vendor"
                ) {
                    stack.push(p);
                }
            });
        }
        // 源码与产物独立刷新，只有构建文件新增、删除或修改才重建依赖图。
        if self.manifests == manifests {
            return;
        }
        self.manifests = manifests;
        let dirs = self
            .modules
            .keys()
            .filter(|p| self.modules[*p].deps.is_some());
        self.maven = Graph::maven(root, dirs.clone());
        self.gradle = Graph::gradle(root, dirs);
    }

    pub(super) fn since(&self, svc: &Service, t: SystemTime) -> Option<Change> {
        let graph = if svc.kind == "java_maven" {
            &self.maven
        } else {
            &self.gradle
        };
        let scope = graph.scope(&svc.module_name);
        self.latest(scope.as_ref(), t)
    }

    fn latest(&self, scope: Option<&HashSet<PathBuf>>, t: SystemTime) -> Option<Change> {
        // 父目录只继承构建配置，不能把父模块的源码或产物算到子模块。
        let mut manifests = HashSet::new();
        for path in scope.into_iter().flatten() {
            manifests.extend(path.ancestors());
        }
        let mut source = None;
        let mut jar = None;
        for (path, stamp) in &self.modules {
            if scope.is_some() && !manifests.contains(path.as_path()) {
                continue;
            }
            if stamp.deps.is_some_and(|m| m > t) {
                return Some((
                    "deps",
                    crate::i18n::tr(
                        "依赖配置已变更，建议刷新依赖并重启",
                        "Dependency config changed; refresh dependencies and restart",
                    )
                    .into(),
                ));
            }
            if scope.is_some_and(|dirs| !dirs.contains(path)) {
                continue;
            }
            jar = jar.max(stamp.jar);
            source = source.max(stamp.source.map(|m| (m, path)));
        }
        if jar.is_some_and(|m| m > t) {
            return Some((
                "jar",
                crate::i18n::tr(
                    "构建产物 JAR 已更新，建议重启",
                    "Built JAR artifact updated; restart recommended",
                )
                .into(),
            ));
        }
        let (time, path) = source?;
        if time <= t {
            return None;
        }
        let name = path.to_string_lossy();
        let name = if name.is_empty() {
            crate::i18n::tr("根工程", "root project")
        } else {
            &name
        };
        Some((
            "source",
            crate::tf!(
                "模块 {name} 源码/配置已变更，建议编译并重启",
                "Module {name} source/config changed; rebuild and restart"
            ),
        ))
    }
}

#[test]
fn source_refresh_reuses_graph_and_manifest_change_updates_dependencies() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let build = root.join("app/build.gradle");
    fs::create_dir_all(root.join("app")).unwrap();
    fs::create_dir_all(root.join("lib/src/main")).unwrap();
    fs::write(root.join("lib/build.gradle"), "").unwrap();
    fs::write(&build, "").unwrap();
    let mut changes = Changes::scan(root);
    let before = SystemTime::now();
    let source = root.join("lib/src/main/Example.java");
    fs::write(&source, "").unwrap();
    let later = before + Duration::from_secs(10);
    let touch = |p: &Path| {
        fs::File::options()
            .write(true)
            .open(p)
            .unwrap()
            .set_modified(later)
            .unwrap();
    };
    touch(&source);
    changes.refresh(root);
    let scope = changes.gradle.scope(":app").unwrap();
    assert_eq!(None, changes.latest(Some(&scope), before));
    assert_eq!("source", changes.latest(None, before).unwrap().0);
    fs::write(&build, "implementation project(':lib')").unwrap();
    touch(&build);
    changes.refresh(root);
    let updated = changes.gradle.scope(":app").unwrap();
    assert!(updated.contains(Path::new("lib")));
    assert_eq!("deps", changes.latest(Some(&updated), before).unwrap().0);
}

#[test]
fn nested_source_outside_original_budget_is_detected() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("modules/backend/src/main/java");
    fs::create_dir_all(&dir).unwrap();
    for i in 0..605 {
        fs::write(dir.join(format!("S{i}.java")), "").unwrap();
    }
    let result = Changes::scan(tmp.path());
    assert!(result
        .latest(None, SystemTime::UNIX_EPOCH)
        .unwrap()
        .1
        .contains("backend"));
    assert!(result.latest(None, SystemTime::now()).is_none());
}
