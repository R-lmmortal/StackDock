//! Secret detection and redaction of service environment variables.

use super::*;

pub(super) fn secret_ref_regex() -> &'static Regex {
    static RE: std::sync::LazyLock<Regex> =
        std::sync::LazyLock::new(|| Regex::new(r"\{\{secret:([A-Za-z0-9_.:-]+)\}\}").unwrap());
    &RE
}

pub(super) fn is_sensitive_env(key: &str, value: &str) -> bool {
    // Ignore only valid references while inspecting the surrounding plaintext.
    // This also keeps the colon in {{secret:KEY}} out of URL userinfo parsing.
    let plaintext = secret_ref_regex().replace_all(value, "");
    let trimmed = plaintext.trim();
    if trimmed.is_empty() {
        return false;
    }
    let upper = key.trim().to_ascii_uppercase();
    const SENSITIVE_PARTS: [&str; 11] = [
        "SECRET",
        "TOKEN",
        "PASSWORD",
        "PASSWD",
        "API_KEY",
        "APIKEY",
        "PRIVATE_KEY",
        "ACCESS_KEY",
        "AUTH_KEY",
        "CREDENTIAL",
        "SIGNING_KEY",
    ];
    if SENSITIVE_PARTS.iter().any(|p| upper.contains(p)) {
        return true;
    }
    // Catch connection URLs containing embedded credentials like mysql://user:pass@host
    // or sensitive query parameters like jdbc:mysql://localhost:3306/db?password=123
    if let Some((_, rest)) = trimmed.split_once("://") {
        let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
        if let Some((userinfo, _)) = authority.split_once('@') {
            if userinfo
                .split_once(':')
                .is_some_and(|(_, password)| !password.is_empty())
            {
                return true;
            }
        }
        if let Some((_, query_part)) = rest.split_once('?') {
            let query = query_part.split('#').next().unwrap_or(query_part);
            for pair in query.split('&') {
                if let Some((param, val)) = pair.split_once('=') {
                    let val = val.trim();
                    if val.is_empty() {
                        continue;
                    }
                    let p = param.trim().to_ascii_lowercase();
                    if matches!(
                        p.as_str(),
                        "password"
                            | "passwd"
                            | "pwd"
                            | "secret"
                            | "token"
                            | "api_key"
                            | "apikey"
                            | "access_token"
                            | "auth"
                    ) {
                        return true;
                    }
                }
            }
        }
    }
    false
}

pub(super) fn sanitize_env_map(
    scope: &str,
    vars: &BTreeMap<String, String>,
    redact_sensitive: bool,
    redacted_keys: &mut Vec<String>,
    warnings: &mut Vec<String>,
) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for (k, v) in vars {
        if is_sensitive_env(k, v) {
            let label = format!("{scope}.{k}");
            if redact_sensitive {
                redacted_keys.push(label);
                out.insert(k.clone(), String::new());
            } else {
                warnings.push(crate::tf!(
                    "导出的环境变量 {label} 可能包含明文敏感信息，分享前请核对",
                    "Exported env var {label} may contain a plaintext secret; review before sharing"
                ));
                out.insert(k.clone(), v.clone());
            }
        } else {
            out.insert(k.clone(), v.clone());
        }
    }
    out
}

pub(super) fn parse_env_json_map(raw: &str) -> BTreeMap<String, String> {
    let Ok(serde_json::Value::Object(map)) = serde_json::from_str::<serde_json::Value>(raw) else {
        return BTreeMap::new();
    };
    let mut out = BTreeMap::new();
    for (k, v) in map {
        let s = match v {
            serde_json::Value::String(s) => s,
            serde_json::Value::Null => String::new(),
            other => other.to_string(),
        };
        out.insert(k, s);
    }
    out
}
