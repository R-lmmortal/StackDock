use super::*;
pub(super) fn build_action_label(kind: &str) -> &'static str {
    use crate::i18n::tr;
    match kind {
        "clean" => tr("Clean 重新编译", "Clean Rebuild"),
        "refresh_deps" => tr("刷新依赖编译", "Refresh Dependencies & Build"),
        "package" => tr("打包构建", "Package Build"),
        _ => tr("预构建编译", "Pre-build"),
    }
}

fn extract_tool_prefix<'a>(command: &'a str, fallback: &'a str) -> &'a str {
    let trimmed = command.trim_start();
    if let Some(quote) = trimmed.chars().next().filter(|&c| c == '"' || c == '\'') {
        if let Some(end) = trimmed[quote.len_utf8()..].find(quote) {
            let token = &trimmed[..quote.len_utf8() + end + quote.len_utf8()];
            if token.len() > 2 {
                return token;
            }
        }
    }
    trimmed
        .split_whitespace()
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback)
}

fn quote_if_whitespace(arg: &str) -> String {
    let needs_quoting = arg.chars().any(|c| {
        c.is_whitespace()
            || matches!(
                c,
                '"' | '\''
                    | '$'
                    | '`'
                    | '&'
                    | '|'
                    | ';'
                    | '('
                    | ')'
                    | '<'
                    | '>'
                    | ','
                    | '%'
                    | '^'
                    | '!'
            )
    });
    if needs_quoting && !(arg.starts_with('"') && arg.ends_with('"') && arg.len() >= 2) {
        format!("\"{}\"", escape_double_quoted_arg(arg))
    } else {
        arg.to_string()
    }
}

/// Derives the concrete shell command for Java / Node / Python / Go build actions.
pub fn derive_build_command(service: &Service, action: &str) -> Option<String> {
    if action == "prebuild" && !service.pre_command.trim().is_empty() {
        return Some(service.pre_command.trim().to_string());
    }

    let mod_name = service.module_name.trim();
    match service.kind.as_str() {
        "java_maven" => {
            let mvn = extract_tool_prefix(&service.command, "mvn");
            let pl = if mod_name.is_empty() {
                String::new()
            } else {
                format!(" -pl {} -am", quote_if_whitespace(mod_name))
            };
            match action {
                "prebuild" => Some(format!("{mvn}{pl} install -DskipTests")),
                "clean" => Some(format!("{mvn} clean{pl} install -DskipTests")),
                "refresh_deps" => Some(format!("{mvn} -U{pl} install -DskipTests")),
                "package" => Some(format!("{mvn}{pl} package -DskipTests")),
                _ => None,
            }
        }
        "java_gradle" => {
            let gr = extract_tool_prefix(&service.command, "gradle");
            let prefix = if mod_name.is_empty() {
                String::new()
            } else if mod_name.starts_with(':') {
                format!("{mod_name}:")
            } else {
                format!(":{mod_name}:")
            };
            match action {
                "prebuild" => Some(format!("{gr} {prefix}assemble -x test")),
                "clean" => Some(format!("{gr} clean {prefix}assemble -x test")),
                "refresh_deps" => Some(format!(
                    "{gr} {prefix}assemble -x test --refresh-dependencies"
                )),
                "package" => Some(format!("{gr} {prefix}bootJar -x test")),
                _ => None,
            }
        }
        "node" => {
            let pm = extract_tool_prefix(&service.command, "npm");
            match action {
                "prebuild" | "clean" | "refresh_deps" => Some(format!("{pm} install")),
                "package" => Some(format!("{pm} run build")),
                _ => None,
            }
        }
        "python" => {
            let tool = extract_tool_prefix(&service.command, "python").to_ascii_lowercase();
            let wd = Path::new(&service.working_dir);
            let has_uv = tool == "uv" || wd.join("uv.lock").is_file();
            let has_poetry = tool == "poetry" || wd.join("poetry.lock").is_file();
            let has_reqs = wd.join("requirements.txt").is_file();
            if has_uv {
                match action {
                    "prebuild" | "refresh_deps" => Some("uv sync".into()),
                    "clean" => Some("uv sync --reinstall".into()),
                    "package" => Some("uv build".into()),
                    _ => None,
                }
            } else if has_poetry {
                match action {
                    "prebuild" | "refresh_deps" => Some("poetry install".into()),
                    "clean" => Some("poetry install --no-cache".into()),
                    "package" => Some("poetry build".into()),
                    _ => None,
                }
            } else {
                let target = if has_reqs {
                    "-r requirements.txt"
                } else {
                    "-e ."
                };
                let py_bin = if cfg!(windows) { "python" } else { "python3" };
                let pip_cmd = if cfg!(windows) {
                    "pip"
                } else {
                    "python3 -m pip"
                };
                match action {
                    "prebuild" | "refresh_deps" => Some(format!("{pip_cmd} install {target}")),
                    "clean" => Some(format!("{pip_cmd} install --force-reinstall {target}")),
                    "package" => Some(format!("{py_bin} -m build")),
                    _ => None,
                }
            }
        }
        "go" => {
            let run = parse_go_run(&service.command);
            let go = if run.is_some() {
                extract_tool_prefix(&service.command, "go")
            } else {
                "go"
            };
            // Other launchers (`air`, `make run`) hide the package, so cover the whole module.
            let target = run
                .map(|r| {
                    r.flags
                        .iter()
                        .chain(&r.packages)
                        .map(|arg| quote_if_whitespace(arg))
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .unwrap_or_else(|| "./...".into());
            // Go treats the null device as "compile and link, keep nothing": it reports errors and
            // warms the build cache without leaving a binary in the user's repository.
            let discard = if cfg!(windows) { "NUL" } else { "/dev/null" };
            match action {
                "prebuild" => Some(format!("{go} build -o {discard} {target}")),
                "clean" => Some(format!("{go} build -a -o {discard} {target}")),
                "refresh_deps" => Some(format!("{go} mod download")),
                "package" => Some(format!("{go} build -o bin/ {target}")),
                _ => None,
            }
        }
        _ => {
            if !service.pre_command.trim().is_empty() {
                Some(service.pre_command.trim().to_string())
            } else {
                None
            }
        }
    }
}
