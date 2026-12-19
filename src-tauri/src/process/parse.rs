use super::*;
/// Decodes raw process output bytes: strictly tries UTF-8 first, falling back to GBK/CP936
/// so Chinese Windows tools (`cmd`, `java`, `mvn`, `node`) never emit mojibake or abort streams.
pub fn decode_output_bytes(bytes: &[u8]) -> String {
    let trimmed = bytes.strip_suffix(b"\n").unwrap_or(bytes);
    let trimmed = trimmed.strip_suffix(b"\r").unwrap_or(trimmed);

    if let Ok(s) = std::str::from_utf8(trimmed) {
        return s.to_string();
    }
    let (cow, _, _) = encoding_rs::GBK.decode(trimmed);
    cow.into_owned()
}

/// Strips ANSI CSI escape sequences for clean log filtering and URL/port matching.
pub fn strip_ansi(input: &str) -> String {
    static RE_ANSI: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re = RE_ANSI.get_or_init(|| {
        Regex::new(r"\x1b\[[0-9;?]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)").unwrap()
    });
    re.replace_all(input, "").into_owned()
}

pub fn classify_log_level(stream: &str, plain_text: &str) -> &'static str {
    if stream == "system" {
        let lower = plain_text.to_ascii_lowercase();
        if plain_text.contains('✖')
            || plain_text.contains("失败")
            || plain_text.contains("异常")
            || lower.contains("error")
            || lower.contains("failed")
            || lower.contains("crashed")
        {
            return "error";
        }
        if plain_text.contains('⚠')
            || plain_text.contains("警告")
            || plain_text.contains("终止")
            || lower.contains("warn")
            || lower.contains("timed out")
            || lower.contains("timeout")
            || lower.contains("terminated")
            || lower.contains("cancelled")
        {
            return "warn";
        }
        return "info";
    }

    let upper = plain_text.to_ascii_uppercase();
    if upper.contains(" ERROR ")
        || upper.starts_with("ERROR")
        || upper.contains("[ERROR]")
        || upper.contains(" FATAL ")
        || upper.contains(" SEVERE ")
        || upper.starts_with("CRITICAL:")
        || upper.contains(" CRITICAL ")
        || upper.contains("NPM ERR!")
        || upper.contains("EXCEPTION IN THREAD")
        || upper.contains("CAUSED BY:")
        || upper.contains("APPLICATION FAILED TO START")
        || upper.contains("PORT WAS ALREADY IN USE")
        || upper.contains("TRACEBACK (MOST RECENT CALL LAST):")
        || upper.contains("MODULENOTFOUNDERROR:")
        || upper.contains("SYNTAXERROR:")
    {
        return "error";
    }
    if upper.contains(" WARN ")
        || upper.starts_with("WARN")
        || upper.contains("[WARN]")
        || upper.contains("[WARNING]")
        || upper.contains(" WARNING:")
    {
        return "warn";
    }
    if stream == "stderr" {
        if upper.contains(" INFO ")
            || upper.starts_with("INFO:")
            || upper.contains(" INFO:")
            || upper.contains("[INFO]")
            || upper.contains("PICKED UP ")
        {
            return "info";
        }
        return "warn";
    }
    "info"
}

/// Extracts local HTTP/HTTPS URLs and listening port numbers from a single log line.
pub fn extract_urls_and_ports(line: &str) -> (Vec<String>, Vec<u16>) {
    let clean = strip_ansi(line);
    let mut urls: Vec<String> = Vec::new();
    let mut ports: Vec<u16> = Vec::new();

    static RE_URL: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    static RE_SERVER_PORT: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    static RE_LISTEN_PORT: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();

    let re_url = RE_URL.get_or_init(|| {
        Regex::new(
            r#"(https?://(?:localhost|127\.0\.0\.1|0\.0\.0\.0|\[::1\]|[0-9]{1,3}(?:\.[0-9]{1,3}){3}):([0-9]{2,5})(?:/[^\s"'<>)\],]*)?)"#,
        )
        .unwrap()
    });
    let re_server_port = RE_SERVER_PORT.get_or_init(|| {
        Regex::new(
            r"(?i)(?:Tomcat|Netty|Undertow|Jetty)\s+(?:started|initialized)\s+on\s+port(?:\(s\))?[:\s]+([0-9]{2,5})",
        )
        .unwrap()
    });
    let re_listen_port = RE_LISTEN_PORT.get_or_init(|| {
        Regex::new(r"(?i)(?:listening|running)\s+(?:on|at)\s+port[:\s]+([0-9]{2,5})").unwrap()
    });

    for cap in re_url.captures_iter(&clean) {
        let raw_url = cap[1]
            .trim_end_matches(['.', ',', ';', ')', ']', '"', '\''])
            .replace("0.0.0.0", "localhost")
            .replace("[::1]", "localhost");
        if let Ok(port) = cap[2].parse::<u16>() {
            if port > 0 && !ports.contains(&port) {
                ports.push(port);
            }
        }
        if !urls.contains(&raw_url) {
            urls.push(raw_url);
        }
    }

    for re in [re_server_port, re_listen_port] {
        for cap in re.captures_iter(&clean) {
            if let Ok(port) = cap[1].parse::<u16>() {
                if port > 0 {
                    if !ports.contains(&port) {
                        ports.push(port);
                    }
                    let synth = format!("http://localhost:{port}");
                    if !urls.iter().any(|u| u.contains(&format!(":{port}"))) {
                        urls.push(synth);
                    }
                }
            }
        }
    }

    (urls, ports)
}

pub fn format_logs_for_export(entries: &[LogEntry], strip_ansi_codes: bool) -> String {
    let mut out = String::with_capacity(entries.len() * 96);
    for entry in entries {
        let text = if strip_ansi_codes {
            strip_ansi(&entry.text)
        } else {
            entry.text.clone()
        };
        out.push('[');
        out.push_str(&entry.ts);
        out.push_str("] [");
        out.push_str(&entry.stream);
        out.push('/');
        out.push_str(&entry.level);
        out.push_str("] ");
        out.push_str(&text);
        out.push('\n');
    }
    out
}
