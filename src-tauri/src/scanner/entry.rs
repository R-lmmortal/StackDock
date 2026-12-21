//! Java / Kotlin Main Entry-Point Scanner (prevents library/DDD layer false positives)

use super::*;

#[derive(Debug, Clone)]
pub(crate) struct JavaEntryPoint {
    pub class_name: String,
    pub full_class_name: String,
    pub file_rel_path: String,
    pub is_spring_boot: bool,
}

fn extract_java_package(content: &str) -> Option<String> {
    static RE_PKG: OnceLock<Regex> = OnceLock::new();
    let re = RE_PKG.get_or_init(|| Regex::new(r"(?m)^\s*package\s+([A-Za-z0-9_.]+)\s*;?").unwrap());
    re.captures(content).map(|c| c[1].trim().to_string())
}

pub(crate) fn find_java_main_entry(module_dir: &Path) -> Option<JavaEntryPoint> {
    const MAX_JAVA_SCAN_DIRS: usize = 500;
    let mut stack: Vec<PathBuf> = Vec::new();
    let mut visited_dirs: HashSet<String> = HashSet::new();
    visited_dirs.insert(normalize_path_key(module_dir));
    for rel in ["src/main/java", "src/main/kotlin"] {
        let p = module_dir.join(rel);
        if p.is_dir() && visited_dirs.insert(normalize_path_key(&p)) {
            stack.push(p);
        }
    }
    if stack.is_empty() {
        return None;
    }

    let mut visited_files = 0usize;
    let mut scanned_dirs = 0usize;
    let mut fallback_main: Option<JavaEntryPoint> = None;

    while let Some(dir) = stack.pop() {
        scanned_dirs += 1;
        if scanned_dirs > MAX_JAVA_SCAN_DIRS {
            break;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if !is_ignored_dir(&path) && visited_dirs.insert(normalize_path_key(&path)) {
                    stack.push(path);
                }
                continue;
            }
            let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
                continue;
            };
            if !ext.eq_ignore_ascii_case("java") && !ext.eq_ignore_ascii_case("kt") {
                continue;
            }

            visited_files += 1;
            if visited_files > 300 {
                return fallback_main;
            }

            // Skip unusually large generated files (> 128 KiB)
            if entry.metadata().map(|m| m.len() > 131_072).unwrap_or(false) {
                continue;
            }

            let Ok(content) = fs::read_to_string(&path) else {
                continue;
            };
            let class_name = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Application")
                .to_string();
            let full_class_name = match extract_java_package(&content) {
                Some(pkg) if !pkg.is_empty() => format!("{pkg}.{class_name}"),
                _ => class_name.clone(),
            };
            let file_rel_path = path
                .strip_prefix(module_dir)
                .ok()
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|| class_name.clone());

            if content.contains("@SpringBootApplication")
                || content.contains("SpringApplication.run(")
                || content.contains("runApplication<")
            {
                return Some(JavaEntryPoint {
                    class_name,
                    full_class_name,
                    file_rel_path,
                    is_spring_boot: true,
                });
            }

            if fallback_main.is_none()
                && (content.contains("public static void main(")
                    || content.contains("fun main(")
                    || content.contains("fun main()"))
            {
                fallback_main = Some(JavaEntryPoint {
                    class_name,
                    full_class_name,
                    file_rel_path,
                    is_spring_boot: false,
                });
            }
        }
    }

    fallback_main
}
