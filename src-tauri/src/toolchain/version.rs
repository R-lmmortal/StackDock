//! Parsers for `java -version`, `mvn -v`, `gradle -v`, `node -v`, `python --version` and `go version` output.

use super::*;

pub fn parse_java_version_output(output: &str) -> Option<String> {
    static RE_QUOTED: OnceLock<Regex> = OnceLock::new();
    let re = RE_QUOTED.get_or_init(|| {
        Regex::new(r#"(?i)(?:java|openjdk)\s+version\s+"([^"]+)""#).expect("valid regex")
    });
    if let Some(caps) = re.captures(output) {
        return Some(caps[1].trim().to_string());
    }

    // Fallback for `openjdk 21.0.5 2024-10-15` without quotes
    static RE_UNQUOTED: OnceLock<Regex> = OnceLock::new();
    let re2 = RE_UNQUOTED.get_or_init(|| {
        Regex::new(r#"(?i)(?:java|openjdk)\s+([0-9]+(?:\.[0-9]+)*(?:_[0-9]+)?)"#)
            .expect("valid regex")
    });
    re2.captures(output).map(|c| c[1].trim().to_string())
}

pub fn extract_java_major_version(version: &str) -> Option<u32> {
    let clean = version.trim();
    if let Some(rest) = clean.strip_prefix("1.") {
        return rest
            .split(['.', '_', '-', '+'])
            .next()
            .and_then(|p| p.parse::<u32>().ok());
    }
    clean
        .split(['.', '_', '-', '+'])
        .next()
        .and_then(|p| p.parse::<u32>().ok())
}

pub(super) fn detect_jdk_vendor(output: &str, home_path: &Path) -> Option<String> {
    let lower_out = output.to_ascii_lowercase();
    let lower_dir = home_path.to_string_lossy().to_ascii_lowercase();
    let hay = format!("{lower_out} {lower_dir}");
    if hay.contains("temurin") || hay.contains("adoptium") {
        Some("Temurin".into())
    } else if hay.contains("corretto") || hay.contains("amazon") {
        Some("Corretto".into())
    } else if hay.contains("zulu") || hay.contains("azul") {
        Some("Zulu".into())
    } else if hay.contains("graal") {
        Some("GraalVM".into())
    } else if hay.contains("liberica") || hay.contains("bellsoft") {
        Some("Liberica".into())
    } else if hay.contains("microsoft") {
        Some("Microsoft".into())
    } else if hay.contains("jetbrains") || hay.contains("jbr") {
        Some("JetBrains".into())
    } else if hay.contains("oracle") || hay.contains("hotspot") && !hay.contains("openjdk") {
        Some("Oracle".into())
    } else if hay.contains("openjdk") {
        Some("OpenJDK".into())
    } else {
        None
    }
}

pub fn parse_maven_version_output(output: &str) -> Option<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"Apache Maven\s+([0-9]+\.[0-9]+(?:\.[0-9]+)?[^\s(]*)").unwrap()
    });
    re.captures(output).map(|c| c[1].trim().to_string())
}

pub fn parse_gradle_version_output(output: &str) -> Option<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE
        .get_or_init(|| Regex::new(r"(?m)^Gradle\s+([0-9]+\.[0-9]+(?:\.[0-9]+)?[^\s]*)").unwrap());
    re.captures(output).map(|c| c[1].trim().to_string())
}

pub fn parse_node_version_output(output: &str) -> Option<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"v?([0-9]+\.[0-9]+\.[0-9]+)").unwrap());
    re.captures(output).map(|c| c[1].trim().to_string())
}

pub fn parse_python_version_output(output: &str) -> Option<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re =
        RE.get_or_init(|| Regex::new(r"(?i)Python\s+([0-9]+\.[0-9]+(?:\.[0-9]+)?[^\s]*)").unwrap());
    re.captures(output).map(|c| c[1].trim().to_string())
}

/// Reads the release out of `go version go1.24.1 windows/amd64` or a `VERSION` file (`go1.24.1`).
pub fn parse_go_version_output(output: &str) -> Option<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"\bgo([0-9]+\.[0-9]+(?:\.[0-9]+)?(?:(?:rc|beta)[0-9]+)?)").unwrap()
    });
    re.captures(output).map(|c| c[1].to_string())
}
