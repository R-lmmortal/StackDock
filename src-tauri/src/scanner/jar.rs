//! Executable JAR Scanner

use super::*;

pub(super) fn scan_jars_in_dir(
    module_dir: &Path,
    project_root: &Path,
    recommend_by_default: bool,
    candidates: &mut Vec<ScannedServiceCandidate>,
    visited_jars: &mut HashSet<String>,
) {
    for rel_sub in ["target", "build/libs"] {
        let jar_dir = module_dir.join(rel_sub);
        let Ok(entries) = fs::read_dir(&jar_dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(fname) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let lower = fname.to_ascii_lowercase();
            if !lower.ends_with(".jar")
                || lower.ends_with("-sources.jar")
                || lower.ends_with("-javadoc.jar")
                || lower.ends_with("-plain.jar")
                || lower.ends_with("-tests.jar")
                || lower.ends_with(".jar.original")
            {
                continue;
            }
            let key = normalize_path_key(&path);
            if !visited_jars.insert(key) {
                continue;
            }

            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(fname)
                .to_string();
            let working_dir = display_path(&jar_dir);
            let root_dir = display_path(project_root);
            let cmd = if fname.contains(' ') {
                format!("java -jar \"{fname}\"")
            } else {
                format!("java -jar {fname}")
            };

            candidates.push(ScannedServiceCandidate {
                name: format!("{stem} (JAR)"),
                kind: "java_jar".into(),
                root_dir,
                working_dir,
                module_name: String::new(),
                command: cmd,
                pre_command: String::new(),
                expected_port: detect_spring_port(module_dir),
                description: crate::tf!(
                    "可执行 JAR ({rel_sub}/{fname})",
                    "Executable JAR ({rel_sub}/{fname})"
                ),
                recommended: recommend_by_default,
                runtime_id: None,
            });
        }
    }
}
