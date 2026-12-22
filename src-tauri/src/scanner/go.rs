//! Go Module Scanner (go.mod / go.work, one candidate per `package main`)

use super::*;

const MAX_GO_SCAN_DIRS: usize = 400;
const MAX_GO_SCAN_DEPTH: usize = 4;
const MAX_GO_SOURCE_BYTES: u64 = 512 * 1024;

pub(super) fn has_go_project_markers(dir: &Path) -> bool {
    dir.join("go.mod").is_file() || dir.join("go.work").is_file()
}

/// Nearest directory holding a `go.mod`, searching from `working_dir` up to `root_dir`.
pub(crate) fn find_go_module_dir(working_dir: &Path, root_dir: &Path) -> Option<PathBuf> {
    working_dir
        .ancestors()
        .take_while(|dir| *dir == working_dir || dir.starts_with(root_dir))
        .find(|dir| dir.join("go.mod").is_file())
        .map(Path::to_path_buf)
}

pub(crate) fn parse_go_module_path(go_mod: &str) -> Option<String> {
    go_mod.lines().find_map(|raw| {
        let line = raw.split("//").next().unwrap_or("").trim();
        let rest = line.strip_prefix("module")?;
        if !rest.starts_with([' ', '\t', '"']) {
            return None;
        }
        let path = rest.trim().trim_matches(['"', '`']);
        (!path.is_empty() && path != "(").then(|| path.to_string())
    })
}

/// `go.mod` without `// indirect` requirements, which say nothing about the service itself.
pub(crate) fn go_direct_requires(go_mod: &str) -> String {
    go_mod
        .lines()
        .filter(|line| !line.contains("// indirect"))
        .collect::<Vec<_>>()
        .join("\n")
}

pub(crate) fn detect_go_framework(go_mod: &str) -> Option<&'static str> {
    let direct = go_direct_requires(go_mod).to_ascii_lowercase();
    // Full-stack frameworks first: they also pull in gRPC or a router directly.
    [
        ("github.com/go-kratos/kratos", "Kratos"),
        ("github.com/zeromicro/go-zero", "go-zero"),
        ("github.com/gin-gonic/gin", "Gin"),
        ("github.com/labstack/echo", "Echo"),
        ("github.com/gofiber/fiber", "Fiber"),
        ("github.com/cloudwego/hertz", "Hertz"),
        ("github.com/cloudwego/kitex", "Kitex"),
        ("github.com/beego/beego", "Beego"),
        ("github.com/kataras/iris", "Iris"),
        ("github.com/go-chi/chi", "chi"),
        ("github.com/gorilla/mux", "gorilla/mux"),
        ("google.golang.org/grpc", "gRPC"),
    ]
    .into_iter()
    .find(|(path, _)| direct.contains(path))
    .map(|(_, name)| name)
}

/// Service name for the main package at `pkg_rel` (relative to the module, `""` for its root).
pub(crate) fn go_service_name(module_path: &str, pkg_rel: &str) -> String {
    let is_major_suffix = |s: &str| {
        s.strip_prefix('v')
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    };
    let module = module_path
        .rsplit('/')
        .find(|seg| !seg.is_empty() && !is_major_suffix(seg))
        .unwrap_or("go-service");
    match pkg_rel.rsplit('/').next().unwrap_or("") {
        "" | "." | "cmd" | "main" => module.to_string(),
        // Generic names collide as soon as a project holds two modules.
        generic @ ("server" | "api" | "app" | "service" | "web") if generic != module => {
            format!("{module}-{generic}")
        }
        name => name.to_string(),
    }
}

/// YAML config files in the conventional Go locations under `base`, most likely default first.
pub(crate) fn go_config_files(base: &Path) -> Vec<String> {
    let mut found: Vec<(u8, String)> = Vec::new();
    for sub in ["", "config", "configs", "conf", "etc"] {
        let Ok(entries) = fs::read_dir(base.join(sub)) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let low = name.to_ascii_lowercase();
            let Some(stem) = low
                .strip_suffix(".yaml")
                .or_else(|| low.strip_suffix(".yml"))
            else {
                continue;
            };
            let is_default = matches!(stem, "config" | "app" | "application");
            // The module root also holds CI, lint and compose files.
            if sub.is_empty() && !is_default || !entry.path().is_file() {
                continue;
            }
            let rank = if is_default {
                0
            } else if stem.contains("dev") || stem.contains("local") {
                1
            } else {
                2
            };
            let rel = if sub.is_empty() {
                name
            } else {
                format!("{sub}/{name}")
            };
            found.push((rank, rel));
        }
    }
    found.sort();
    found.truncate(8);
    found.into_iter().map(|(_, rel)| rel).collect()
}

/// Joined sources of the directory's `package main` files, or `None` when it has no `func main()`.
fn read_go_main_package(dir: &Path) -> Option<String> {
    static RE_PACKAGE: OnceLock<Regex> = OnceLock::new();
    static RE_MAIN: OnceLock<Regex> = OnceLock::new();
    static RE_IGNORE: OnceLock<Regex> = OnceLock::new();
    let re_package = RE_PACKAGE.get_or_init(|| Regex::new(r"(?m)^package\s+(\w+)").unwrap());
    let re_main = RE_MAIN.get_or_init(|| Regex::new(r"(?m)^func\s+main\s*\(\s*\)").unwrap());
    let re_ignore =
        RE_IGNORE.get_or_init(|| Regex::new(r"(?m)^//\s*(?:go:build|\+build)\s+ignore\b").unwrap());

    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            name.ends_with(".go") && !name.ends_with("_test.go") && !name.starts_with(['_', '.'])
        })
        .collect();
    files.sort();

    let mut sources = String::new();
    for path in files {
        if fs::metadata(&path).map_or(true, |m| !m.is_file() || m.len() > MAX_GO_SOURCE_BYTES) {
            continue;
        }
        let Ok(content) = fs::read_to_string(&path) else {
            continue;
        };
        if re_package
            .captures(&content)
            .is_some_and(|c| &c[1] == "main")
            && !re_ignore.is_match(&content)
        {
            sources.push_str(&content);
            sources.push('\n');
        }
    }
    re_main.is_match(&sources).then_some(sources)
}

/// One-off commands kept in the same module: offered for import but not preselected.
fn is_go_tool_package(pkg_rel: &str) -> bool {
    let low = pkg_rel.to_ascii_lowercase();
    let last = low.rsplit('/').next().unwrap_or("");
    low.split('/')
        .any(|seg| matches!(seg, "tool" | "tools" | "script" | "scripts" | "hack"))
        || matches!(
            last,
            "migrate"
                | "migration"
                | "migrations"
                | "migrator"
                | "gen"
                | "generate"
                | "generator"
                | "codegen"
                | "seed"
                | "seeder"
                | "cli"
                | "client"
                | "bench"
                | "benchmark"
        )
        || ["-cli", "ctl", "-gen", "-migrate"]
            .iter()
            .any(|suffix| last.ends_with(suffix))
}

fn detect_go_source_port(source: &str) -> Option<u16> {
    static RE_ADDR: OnceLock<Regex> = OnceLock::new();
    static RE_PORT: OnceLock<Regex> = OnceLock::new();
    let re_addr = RE_ADDR.get_or_init(|| {
        Regex::new(r#"["`](?:0\.0\.0\.0|127\.0\.0\.1|localhost|\[::1?\])?:([0-9]{2,5})["`]"#)
            .unwrap()
    });
    let re_port = RE_PORT.get_or_init(|| {
        Regex::new(r#"(?i)(?:\b|_)port["`]?\s*(?:,|:=|=|:)\s*["`:]{0,2}([0-9]{4,5})\b"#).unwrap()
    });
    let parse = |raw: &str| raw.parse::<u16>().ok().filter(|p| *p > 0);

    for raw in source.lines() {
        let line = raw.trim();
        let low = line.to_ascii_lowercase();
        if line.starts_with("//")
            || [
                "db_", "database", "redis", "mysql", "postgres", "mongo", "kafka", "nats", "smtp",
                "rabbit", "etcd", "consul", "metric", "pprof",
            ]
            .iter()
            .any(|dep| low.contains(dep))
        {
            continue;
        }
        let serves = ["listen", ".run(", ".start(", "serve", "addr", "port"]
            .iter()
            .any(|word| low.contains(word));
        let hit = re_addr
            .captures(line)
            .filter(|_| serves)
            .or_else(|| re_port.captures(line))
            .and_then(|c| parse(&c[1]));
        if hit.is_some() {
            return hit;
        }
    }
    // Gin's `Run()` without an address listens on :8080.
    (source.contains("gin-gonic/gin") && source.contains(".Run()")).then_some(8080)
}

fn detect_go_config_port(base: &Path) -> Option<u16> {
    const KEYS: [&[&str]; 12] = [
        &["server", "http", "port"],
        &["server", "http", "addr"],
        &["server", "port"],
        &["server", "addr"],
        &["server", "address"],
        &["Server", "Port"],
        &["http", "port"],
        &["http", "addr"],
        &["app", "port"],
        &["port"],
        &["Port"],
        &["addr"],
    ];
    go_config_files(base).iter().find_map(|rel| {
        let content = fs::read_to_string(base.join(rel)).ok()?;
        KEYS.iter().find_map(|key| {
            let value = extract_yaml_value(&content, key)?;
            let port = value.rsplit(':').next()?.trim().parse::<u16>().ok()?;
            (port > 0).then_some(port)
        })
    })
}

/// Module directories listed by `use` in a `go.work`.
fn parse_go_work_uses(content: &str) -> Vec<String> {
    let mut uses = Vec::new();
    let mut in_block = false;
    for raw in content.lines() {
        let line = raw.split("//").next().unwrap_or("").trim();
        let entry = if in_block {
            if line == ")" {
                in_block = false;
                continue;
            }
            line
        } else if let Some(rest) = line
            .strip_prefix("use")
            .filter(|r| r.starts_with([' ', '\t', '(']))
        {
            let rest = rest.trim();
            if rest == "(" {
                in_block = true;
                continue;
            }
            rest
        } else {
            continue;
        };
        let clean = entry.trim_matches(['"', '`']);
        if !clean.is_empty() {
            uses.push(clean.to_string());
        }
    }
    uses
}

pub(super) fn scan_go_project(
    dir: &Path,
    project_root: &Path,
    candidates: &mut Vec<ScannedServiceCandidate>,
    visited: &mut HashSet<String>,
) {
    if let Ok(work) = fs::read_to_string(dir.join("go.work")) {
        for rel in parse_go_work_uses(&work) {
            // Canonicalize so `./api` and `../shared` compare correctly against the project root.
            let Ok(module) = fs::canonicalize(dir.join(&rel)) else {
                continue;
            };
            if module.starts_with(project_root) {
                scan_go_module(&module, project_root, candidates, visited);
            }
        }
    }
    scan_go_module(dir, project_root, candidates, visited);
}

struct GoMainPackage {
    dir: PathBuf,
    rel: String,
    source: String,
    recommended: bool,
}

fn scan_go_module(
    mod_dir: &Path,
    project_root: &Path,
    candidates: &mut Vec<ScannedServiceCandidate>,
    visited: &mut HashSet<String>,
) {
    let Ok(go_mod) = fs::read_to_string(mod_dir.join("go.mod")) else {
        return;
    };
    if !visited.insert(normalize_path_key(mod_dir)) {
        return;
    }

    let mut mains: Vec<GoMainPackage> = Vec::new();
    let mut nested_modules: Vec<PathBuf> = Vec::new();
    let mut seen_dirs: HashSet<String> = HashSet::new();
    let mut stack = vec![(mod_dir.to_path_buf(), 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        if seen_dirs.len() >= MAX_GO_SCAN_DIRS {
            break;
        }
        if !seen_dirs.insert(normalize_path_key(&dir)) {
            continue;
        }
        if let Some(source) = read_go_main_package(&dir) {
            let rel = dir
                .strip_prefix(mod_dir)
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_default();
            let recommended = !is_go_tool_package(&rel) || source.contains("ListenAndServe");
            mains.push(GoMainPackage {
                dir: dir.clone(),
                rel,
                source,
                recommended,
            });
        }
        if depth == MAX_GO_SCAN_DEPTH {
            continue;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for path in entries.flatten().map(|e| e.path()) {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            // The go command itself skips `_*` and `testdata`.
            if !path.is_dir()
                || is_ignored_dir(&path)
                || name.starts_with('_')
                || matches!(
                    name,
                    "testdata" | "test" | "tests" | "example" | "examples" | "third_party"
                )
            {
                continue;
            }
            if path.join("go.mod").is_file() {
                nested_modules.push(path);
            } else {
                stack.push((path, depth + 1));
            }
        }
    }
    mains.sort_by(|a, b| a.rel.cmp(&b.rel));

    let module_path = parse_go_module_path(&go_mod).unwrap_or_else(|| {
        mod_dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("go-service")
            .to_string()
    });
    let framework = detect_go_framework(&go_mod);
    // Module-wide settings only identify a port when a single service can own it.
    let sole_service = mains.iter().filter(|m| m.recommended).count() == 1;

    for main in mains {
        // go-zero and Kratos mains read config relative to their own directory.
        let run_in_package = !main.rel.is_empty()
            && (main.dir.join("etc").is_dir() || main.source.contains("\"../"));
        let (working_dir, target) = if main.rel.is_empty() || run_in_package {
            (main.dir.as_path(), ".".to_string())
        } else if main.rel.contains(char::is_whitespace) {
            (mod_dir, format!("\"./{}\"", main.rel))
        } else {
            (mod_dir, format!("./{}", main.rel))
        };

        let owns_module_config = sole_service && main.recommended;
        let mut expected_port = super::python::extract_dotenv_port(&main.dir);
        if expected_port.is_none() && owns_module_config {
            expected_port = super::python::extract_dotenv_port(mod_dir);
        }
        if expected_port.is_none() {
            expected_port =
                detect_go_source_port(&main.source).or_else(|| detect_go_config_port(&main.dir));
        }
        if expected_port.is_none() && owns_module_config {
            expected_port = detect_go_config_port(mod_dir);
        }

        let description = match framework {
            Some(name) => format!("Go · {name} (go run {target})"),
            None => format!("Go (go run {target})"),
        };
        candidates.push(ScannedServiceCandidate {
            name: go_service_name(&module_path, &main.rel),
            kind: "go".into(),
            root_dir: display_path(project_root),
            working_dir: display_path(working_dir),
            module_name: main
                .dir
                .strip_prefix(project_root)
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_default(),
            command: format!("go run {target}"),
            // Left empty: the pre-build check is derived per platform (`go build -o NUL|/dev/null`).
            pre_command: String::new(),
            expected_port,
            description,
            recommended: main.recommended,
            runtime_id: None,
        });
    }

    for nested in nested_modules {
        scan_go_module(&nested, project_root, candidates, visited);
    }
}
