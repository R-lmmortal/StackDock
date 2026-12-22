//! `go run` command parsing and source change detection for Go services.
use super::*;
use crate::scanner::{find_go_module_dir, is_ignored_dir};

/// `go run` / `go build` flags whose value is a separate argument unless written as `-flag=value`.
const FLAGS_WITH_VALUE: [&str; 17] = [
    "p",
    "asmflags",
    "buildmode",
    "compiler",
    "covermode",
    "coverpkg",
    "exec",
    "gccgoflags",
    "gcflags",
    "installsuffix",
    "ldflags",
    "mod",
    "modfile",
    "overlay",
    "pgo",
    "pkgdir",
    "tags",
];

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct GoRunTarget {
    /// Build flags that must also apply to a separate `go build`, such as `-tags dev`.
    pub flags: Vec<String>,
    /// One package path, or a list of `.go` files.
    pub packages: Vec<String>,
}

/// Parses `go run [flags] <package | files> [args]`. Returns `None` for anything else
/// (`air`, `make run`, a prebuilt binary) and for remote `pkg@version` targets.
pub(crate) fn parse_go_run(command: &str) -> Option<GoRunTarget> {
    let mut tokens = split_jvm_args(command).into_iter().peekable();
    let tool = tokens.next()?;
    let tool = tool.rsplit(['/', '\\']).next()?.to_ascii_lowercase();
    if !matches!(tool.as_str(), "go" | "go.exe") || tokens.next()? != "run" {
        return None;
    }

    let mut flags = Vec::new();
    while let Some(flag) = tokens.next_if(|t| t.starts_with('-')) {
        let name = flag.trim_start_matches('-');
        let bare = name.split('=').next().unwrap_or(name);
        if bare == "C" {
            return None;
        }
        let value = if !name.contains('=') && FLAGS_WITH_VALUE.contains(&bare) {
            Some(tokens.next()?)
        } else {
            None
        };
        // `-exec` only exists on `go run`.
        if bare != "exec" {
            flags.push(flag.clone());
            flags.extend(value);
        }
    }

    let first = tokens.next()?;
    let mut packages = Vec::new();
    if first.ends_with(".go") {
        packages.push(first);
        while let Some(file) = tokens.next_if(|t| t.ends_with(".go")) {
            packages.push(file);
        }
    } else if first.contains('@') {
        return None;
    } else {
        packages.push(first);
    }
    Some(GoRunTarget { flags, packages })
}

/// Directory of the main package started by `go run`, falling back to the working directory.
pub(crate) fn go_package_dir(service: &Service) -> PathBuf {
    let mut dir = PathBuf::from(&service.working_dir);
    let Some(target) = parse_go_run(&service.command) else {
        return dir;
    };
    let rel = Path::new(&target.packages[0]);
    let is_file = target.packages[0].ends_with(".go");
    if !is_file && !target.packages[0].starts_with('.') {
        return dir; // Import path, not a directory.
    }
    let rel = if is_file {
        rel.parent().unwrap_or(rel)
    } else {
        rel
    };
    for part in rel.components() {
        match part {
            std::path::Component::Normal(name) => dir.push(name),
            std::path::Component::ParentDir => {
                dir.pop();
            }
            _ => {}
        }
    }
    dir
}

/// Newest manifest and source timestamps relevant to one Go service.
#[derive(Default)]
pub(super) struct GoChanges {
    deps: Option<(SystemTime, &'static str)>,
    source: Option<SystemTime>,
}

impl GoChanges {
    pub(super) fn scan(service: &Service) -> Self {
        let working_dir = Path::new(&service.working_dir);
        let root = Path::new(&service.root_dir);
        let module = find_go_module_dir(working_dir, root).unwrap_or_else(|| working_dir.into());
        let modified = |p: &Path| p.metadata().ok()?.modified().ok();

        let deps = [
            (module.join("go.mod"), "go.mod"),
            (module.join("go.sum"), "go.sum"),
            (root.join("go.work"), "go.work"),
        ]
        .iter()
        .filter_map(|(path, name)| Some((modified(path)?, *name)))
        .max();

        // Only `go run` needs a restart: tools like `air` rebuild by themselves, and a prebuilt
        // binary does not change with its sources.
        let mut source = None;
        if parse_go_run(&service.command).is_some() {
            let package = go_package_dir(service);
            let mut stack = vec![module.clone()];
            while let Some(dir) = stack.pop() {
                let in_cmd = dir.file_name().is_some_and(|n| n == "cmd");
                let Ok(entries) = fs::read_dir(&dir) else {
                    continue;
                };
                for entry in entries.flatten() {
                    let Ok(kind) = entry.file_type() else {
                        continue;
                    };
                    let path = entry.path();
                    let name = entry.file_name().to_string_lossy().to_string();
                    if kind.is_dir() {
                        // Sibling commands under `cmd/` are separate programs.
                        let sibling =
                            in_cmd && !package.starts_with(&path) && !path.starts_with(&package);
                        if !sibling
                            && !is_ignored_dir(&path)
                            && !name.starts_with('_')
                            && name != "testdata"
                            && !path.join("go.mod").is_file()
                        {
                            stack.push(path);
                        }
                    } else if kind.is_file() && name.ends_with(".go") && !name.ends_with("_test.go")
                    {
                        source = source.max(modified(&path));
                    }
                }
            }
        }
        Self { deps, source }
    }

    pub(super) fn since(&self, threshold: SystemTime) -> Option<(&'static str, String)> {
        if let Some((_, manifest)) = self.deps.filter(|(time, _)| *time > threshold) {
            return Some((
                "deps",
                crate::tf!(
                    "{manifest} 已更新，建议下载 Go 依赖并重启",
                    "{manifest} changed; download Go modules and restart"
                ),
            ));
        }
        self.source.filter(|time| *time > threshold).map(|_| {
            (
                "source",
                crate::i18n::tr(
                    "Go 源码已变更，建议编译并重启",
                    "Go source changed; rebuild and restart",
                )
                .into(),
            )
        })
    }
}
