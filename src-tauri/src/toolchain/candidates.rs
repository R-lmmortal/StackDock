//! Per-kind lists of candidate install directories for toolchain discovery. Versions installed by
//! version managers are listed in `version_managers`.

use super::*;

fn push_subdirs(parent: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(parent) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            out.push(p);
        }
    }
}

fn find_in_path(exe_names: &[&str]) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let Some(path_var) = env::var_os("PATH") else {
        return found;
    };
    for dir in env::split_paths(&path_var) {
        for exe in exe_names {
            let candidate = dir.join(exe);
            if candidate.is_file() {
                found.push(candidate);
            }
        }
    }
    found
}

#[cfg(target_os = "macos")]
fn push_matching_subdirs(
    parent: &Path,
    prefix: &str,
    suffix: Option<&str>,
    out: &mut Vec<PathBuf>,
) {
    let Ok(entries) = fs::read_dir(parent) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if !name.starts_with(prefix) {
            continue;
        }
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        if let Some(suf) = suffix {
            let sub = path.join(suf);
            if sub.is_dir() {
                out.push(sub);
            }
        } else {
            out.push(path);
        }
    }
}

/// JDK discovery.
pub(super) fn jdk_candidates(user_home: &Option<PathBuf>) -> Vec<PathBuf> {
    let mut jdk_candidates: Vec<PathBuf> = Vec::new();
    if let Ok(jh) = env::var("JAVA_HOME") {
        if !jh.trim().is_empty() {
            jdk_candidates.push(PathBuf::from(jh));
        }
    }
    #[cfg(windows)]
    {
        jdk_candidates.extend(find_in_path(&["java.exe"]));
        if let Some(ref home) = user_home {
            push_subdirs(&home.join(".jdks"), &mut jdk_candidates);
            let scoop_apps = home.join("scoop").join("apps");
            if let Ok(entries) = fs::read_dir(&scoop_apps) {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                    if name.contains("jdk")
                        || name.contains("temurin")
                        || name.contains("corretto")
                        || name.contains("zulu")
                    {
                        jdk_candidates.push(entry.path().join("current"));
                    }
                }
            }
        }
        for root in [
            r"C:\Program Files\Java",
            r"C:\Program Files\Eclipse Adoptium",
            r"C:\Program Files\AdoptOpenJDK",
            r"C:\Program Files\Amazon Corretto",
            r"C:\Program Files\Microsoft",
            r"C:\Program Files\Zulu",
            r"C:\Program Files\BellSoft",
            r"C:\Java",
            r"D:\Java",
            r"D:\JDK",
            r"E:\Java",
            r"C:\jdks",
            r"D:\jdks",
        ] {
            push_subdirs(Path::new(root), &mut jdk_candidates);
        }
    }
    #[cfg(not(windows))]
    {
        if let Some(ref home) = user_home {
            push_subdirs(&home.join(".jdks"), &mut jdk_candidates);
            #[cfg(target_os = "macos")]
            push_subdirs(
                &home.join("Library/Java/JavaVirtualMachines"),
                &mut jdk_candidates,
            );
        }
        #[cfg(target_os = "macos")]
        {
            push_subdirs(
                Path::new("/Library/Java/JavaVirtualMachines"),
                &mut jdk_candidates,
            );
            for opt_root in ["/opt/homebrew/opt", "/usr/local/opt"] {
                push_matching_subdirs(
                    Path::new(opt_root),
                    "openjdk",
                    Some("libexec/openjdk.jdk"),
                    &mut jdk_candidates,
                );
            }
            for cellar_root in ["/opt/homebrew/Cellar", "/usr/local/Cellar"] {
                let mut formulas = Vec::new();
                push_matching_subdirs(Path::new(cellar_root), "openjdk", None, &mut formulas);
                for f in formulas {
                    push_subdirs(&f, &mut jdk_candidates);
                }
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            push_subdirs(
                Path::new("/Library/Java/JavaVirtualMachines"),
                &mut jdk_candidates,
            );
            push_subdirs(Path::new("/usr/lib/jvm"), &mut jdk_candidates);
        }
        jdk_candidates.extend(find_in_path(&["java"]));
    }
    jdk_candidates
}

/// Maven discovery.
#[cfg_attr(not(any(windows, target_os = "macos")), allow(unused_variables))]
pub(super) fn maven_candidates(user_home: &Option<PathBuf>) -> Vec<PathBuf> {
    let mut maven_candidates: Vec<PathBuf> = Vec::new();
    for var in ["MAVEN_HOME", "M2_HOME"] {
        if let Ok(v) = env::var(var) {
            if !v.trim().is_empty() {
                maven_candidates.push(PathBuf::from(v));
            }
        }
    }
    #[cfg(windows)]
    {
        maven_candidates.extend(find_in_path(&["mvn.cmd", "mvn.bat"]));
        if let Some(ref home) = user_home {
            maven_candidates.push(
                home.join("scoop")
                    .join("apps")
                    .join("maven")
                    .join("current"),
            );
        }
        for root in [
            r"C:\Program Files\Apache",
            r"C:\Maven",
            r"D:\Maven",
            r"C:\apache-maven",
            r"D:\apache-maven",
        ] {
            let p = Path::new(root);
            maven_candidates.push(p.to_path_buf());
            push_subdirs(p, &mut maven_candidates);
        }
        // JetBrains bundled Maven
        if let Ok(entries) = fs::read_dir(r"C:\Program Files\JetBrains") {
            for entry in entries.flatten() {
                maven_candidates.push(
                    entry
                        .path()
                        .join("plugins")
                        .join("maven")
                        .join("lib")
                        .join("maven3"),
                );
            }
        }
    }
    #[cfg(not(windows))]
    {
        #[cfg(target_os = "macos")]
        {
            for p in [
                "/opt/homebrew/opt/maven/libexec",
                "/usr/local/opt/maven/libexec",
            ] {
                maven_candidates.push(PathBuf::from(p));
            }
            for cellar in ["/opt/homebrew/Cellar/maven", "/usr/local/Cellar/maven"] {
                let mut vers = Vec::new();
                push_subdirs(Path::new(cellar), &mut vers);
                for v in vers {
                    maven_candidates.push(v.join("libexec"));
                }
            }
            let mut app_roots = vec![PathBuf::from("/Applications")];
            if let Some(ref home) = user_home {
                app_roots.push(home.join("Applications"));
            }
            for app_root in app_roots {
                push_matching_subdirs(
                    &app_root,
                    "intellij idea",
                    Some("Contents/plugins/maven/lib/maven3"),
                    &mut maven_candidates,
                );
            }
        }
        maven_candidates.extend(find_in_path(&["mvn"]));
    }
    maven_candidates
}

/// Gradle discovery.
#[cfg_attr(not(windows), allow(unused_variables))]
pub(super) fn gradle_candidates(user_home: &Option<PathBuf>) -> Vec<PathBuf> {
    let mut gradle_candidates: Vec<PathBuf> = Vec::new();
    if let Ok(v) = env::var("GRADLE_HOME") {
        if !v.trim().is_empty() {
            gradle_candidates.push(PathBuf::from(v));
        }
    }
    #[cfg(windows)]
    {
        gradle_candidates.extend(find_in_path(&["gradle.bat"]));
        if let Some(ref home) = user_home {
            gradle_candidates.push(
                home.join("scoop")
                    .join("apps")
                    .join("gradle")
                    .join("current"),
            );
        }
        for root in [r"C:\Gradle", r"D:\Gradle", r"C:\Program Files\Gradle"] {
            let p = Path::new(root);
            gradle_candidates.push(p.to_path_buf());
            push_subdirs(p, &mut gradle_candidates);
        }
    }
    #[cfg(not(windows))]
    {
        #[cfg(target_os = "macos")]
        {
            for p in [
                "/opt/homebrew/opt/gradle/libexec",
                "/usr/local/opt/gradle/libexec",
            ] {
                gradle_candidates.push(PathBuf::from(p));
            }
            for cellar in ["/opt/homebrew/Cellar/gradle", "/usr/local/Cellar/gradle"] {
                let mut vers = Vec::new();
                push_subdirs(Path::new(cellar), &mut vers);
                for v in vers {
                    gradle_candidates.push(v.join("libexec"));
                }
            }
        }
        gradle_candidates.extend(find_in_path(&["gradle"]));
    }
    gradle_candidates
}

/// Node discovery.
pub(super) fn node_candidates() -> Vec<PathBuf> {
    let mut node_candidates: Vec<PathBuf> = Vec::new();
    #[cfg(windows)]
    {
        node_candidates.extend(find_in_path(&["node.exe"]));
        node_candidates.push(PathBuf::from(r"C:\Program Files\nodejs"));
    }
    #[cfg(not(windows))]
    {
        #[cfg(target_os = "macos")]
        {
            for opt_root in ["/opt/homebrew/opt", "/usr/local/opt"] {
                push_matching_subdirs(Path::new(opt_root), "node", None, &mut node_candidates);
            }
            for cellar_root in ["/opt/homebrew/Cellar", "/usr/local/Cellar"] {
                let mut formulas = Vec::new();
                push_matching_subdirs(Path::new(cellar_root), "node", None, &mut formulas);
                for f in formulas {
                    push_subdirs(&f, &mut node_candidates);
                }
            }
        }
        node_candidates.extend(find_in_path(&["node"]));
        #[cfg(target_os = "macos")]
        node_candidates.push(PathBuf::from("/usr/local"));
    }
    node_candidates
}

/// Python discovery (system installs, uv, pyenv, conda, scoop — skipping WindowsApps stub).
pub(super) fn python_candidates(user_home: &Option<PathBuf>) -> Vec<PathBuf> {
    let mut python_candidates: Vec<PathBuf> = Vec::new();
    #[cfg(windows)]
    {
        python_candidates.extend(find_in_path(&["python.exe", "python3.exe"]));
        if let Ok(local_app) = env::var("LOCALAPPDATA") {
            let local_p = Path::new(&local_app);
            push_subdirs(
                &local_p.join("Programs").join("Python"),
                &mut python_candidates,
            );
        }
        if let Some(ref home) = user_home {
            push_subdirs(
                &home.join(".pyenv").join("pyenv-win").join("versions"),
                &mut python_candidates,
            );
            python_candidates.push(
                home.join("scoop")
                    .join("apps")
                    .join("python")
                    .join("current"),
            );
            for conda_dir in ["miniconda3", "anaconda3", "miniforge3"] {
                let c = home.join(conda_dir);
                python_candidates.push(c.clone());
                push_subdirs(&c.join("envs"), &mut python_candidates);
            }
        }
        for root in [r"C:\Program Files", r"C:\", r"D:\"] {
            if let Ok(entries) = fs::read_dir(root) {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                    if name.starts_with("python") && entry.path().is_dir() {
                        python_candidates.push(entry.path());
                    }
                }
            }
        }
    }
    #[cfg(not(windows))]
    {
        python_candidates.extend(find_in_path(&["python3", "python"]));
        if let Some(ref home) = user_home {
            push_subdirs(&home.join(".pyenv/versions"), &mut python_candidates);
            for conda_dir in ["miniconda3", "anaconda3", "miniforge3", "mambaforge"] {
                let c = home.join(conda_dir);
                python_candidates.push(c.clone());
                push_subdirs(&c.join("envs"), &mut python_candidates);
            }
        }
        #[cfg(target_os = "macos")]
        {
            for fw_root in [
                "/Library/Frameworks/Python.framework/Versions",
                "/opt/homebrew/Frameworks/Python.framework/Versions",
                "/usr/local/Frameworks/Python.framework/Versions",
            ] {
                push_subdirs(Path::new(fw_root), &mut python_candidates);
            }
            for opt_root in ["/opt/homebrew/opt", "/usr/local/opt"] {
                push_matching_subdirs(
                    Path::new(opt_root),
                    "python@",
                    Some("libexec"),
                    &mut python_candidates,
                );
            }
            for sys_conda in [
                "/opt/homebrew/Caskroom/miniforge/base",
                "/opt/homebrew/Caskroom/miniconda/base",
                "/usr/local/Caskroom/miniforge/base",
                "/usr/local/Caskroom/miniconda/base",
                "/opt/miniconda3",
                "/opt/anaconda3",
            ] {
                let c = PathBuf::from(sys_conda);
                python_candidates.push(c.clone());
                push_subdirs(&c.join("envs"), &mut python_candidates);
            }
        }
    }
    python_candidates
}

/// Go discovery (official installer, `golang.org/dl` SDKs, scoop, goenv, gvm, Homebrew).
pub(super) fn go_candidates(user_home: &Option<PathBuf>) -> Vec<PathBuf> {
    let mut go_candidates: Vec<PathBuf> = Vec::new();
    if let Ok(v) = env::var("GOROOT") {
        if !v.trim().is_empty() {
            go_candidates.push(PathBuf::from(v));
        }
    }
    if let Some(ref home) = user_home {
        // `go install golang.org/dl/go1.x@latest` and GoLand both unpack SDKs here.
        push_subdirs(&home.join("sdk"), &mut go_candidates);
    }
    #[cfg(windows)]
    {
        go_candidates.extend(find_in_path(&["go.exe"]));
        for root in [r"C:\Program Files\Go", r"C:\Go", r"D:\Go"] {
            let p = Path::new(root);
            go_candidates.push(p.to_path_buf());
            push_subdirs(p, &mut go_candidates);
        }
        if let Ok(local_app) = env::var("LOCALAPPDATA") {
            go_candidates.push(Path::new(&local_app).join("Programs").join("Go"));
        }
        if let Some(ref home) = user_home {
            go_candidates.push(home.join("scoop").join("apps").join("go").join("current"));
        }
    }
    #[cfg(not(windows))]
    {
        #[cfg(target_os = "macos")]
        {
            for opt_root in ["/opt/homebrew/opt", "/usr/local/opt"] {
                go_candidates.push(Path::new(opt_root).join("go/libexec"));
                push_matching_subdirs(
                    Path::new(opt_root),
                    "go@",
                    Some("libexec"),
                    &mut go_candidates,
                );
            }
            for cellar_root in ["/opt/homebrew/Cellar", "/usr/local/Cellar"] {
                let mut formulas = Vec::new();
                push_matching_subdirs(Path::new(cellar_root), "go", None, &mut formulas);
                for f in formulas {
                    let name = f.file_name().and_then(|n| n.to_str()).unwrap_or("");
                    if name == "go" || name.starts_with("go@") {
                        let mut vers = Vec::new();
                        push_subdirs(&f, &mut vers);
                        for v in vers {
                            go_candidates.push(v.join("libexec"));
                        }
                    }
                }
            }
        }
        go_candidates.extend(find_in_path(&["go"]));
        go_candidates.push(PathBuf::from("/usr/local/go"));
        if let Some(ref home) = user_home {
            push_subdirs(&home.join(".goenv/versions"), &mut go_candidates);
            push_subdirs(&home.join(".gvm/gos"), &mut go_candidates);
        }
    }
    go_candidates
}
