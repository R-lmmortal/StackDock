use super::*;
fn is_file_newer_than(path: &Path, threshold: SystemTime) -> bool {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .map(|mt| mt > threshold)
        .unwrap_or(false)
}

fn has_newer_jar_in_dir(dir: &Path, threshold: SystemTime) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let Some(fname) = p.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        let lower = fname.to_ascii_lowercase();
        if !lower.ends_with(".jar")
            || lower.ends_with("-sources.jar")
            || lower.ends_with("-javadoc.jar")
            || lower.ends_with("-plain.jar")
            || lower.ends_with(".jar.original")
        {
            continue;
        }
        if is_file_newer_than(&p, threshold) {
            return true;
        }
    }
    false
}

pub fn detect_service_staleness(
    service: &Service,
    started_at: SystemTime,
) -> Option<(&'static str, String)> {
    let threshold = started_at + Duration::from_secs(2);
    let root = Path::new(&service.root_dir);
    let cwd = Path::new(&service.working_dir);

    match service.kind.as_str() {
        "java_jar" => {
            // Check exact jar mentioned in command first, then any jar in working_dir
            let tokens = split_jvm_args(&service.command);
            if let Some(pos) = tokens.iter().position(|t| t == "-jar") {
                if let Some(jar_name) = tokens.get(pos + 1) {
                    let jar_path = cwd.join(jar_name);
                    if is_file_newer_than(&jar_path, threshold) {
                        return Some((
                            "jar",
                            crate::tf!(
                                "JAR 包 ({jar_name}) 已更新，建议重启加载",
                                "JAR ({jar_name}) updated; restart recommended"
                            ),
                        ));
                    }
                }
            }
            if has_newer_jar_in_dir(cwd, threshold) {
                return Some((
                    "jar",
                    crate::i18n::tr(
                        "运行目录下 JAR 包已更新，建议重启加载",
                        "JAR updated in working directory; restart recommended",
                    )
                    .into(),
                ));
            }
            None
        }
        "java_maven" | "java_gradle" => changes::Changes::scan(root).since(service, threshold),
        "node" => {
            for dir in [cwd, root] {
                for manifest in [
                    "package.json",
                    "pnpm-lock.yaml",
                    "package-lock.json",
                    "yarn.lock",
                    "bun.lock",
                    "bun.lockb",
                ] {
                    let p = dir.join(manifest);
                    if p.is_file() && is_file_newer_than(&p, threshold) {
                        return Some((
                            "deps",
                            crate::tf!(
                                "{manifest} 已更新，建议重新安装依赖",
                                "{manifest} changed; reinstall dependencies recommended"
                            ),
                        ));
                    }
                }
            }
            None
        }
        "python" => {
            for dir in [cwd, root] {
                for manifest in [
                    "pyproject.toml",
                    "requirements.txt",
                    "uv.lock",
                    "poetry.lock",
                    "Pipfile.lock",
                    "environment.yml",
                    "environment.yaml",
                ] {
                    let p = dir.join(manifest);
                    if p.is_file() && is_file_newer_than(&p, threshold) {
                        return Some((
                            "deps",
                            crate::tf!(
                                "{manifest} 已更新，建议同步 Python 依赖",
                                "{manifest} changed; sync Python dependencies recommended"
                            ),
                        ));
                    }
                }
            }
            None
        }
        "go" => go::GoChanges::scan(service).since(threshold),
        _ => None,
    }
}
