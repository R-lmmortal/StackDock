use super::*;
/// Decodes raw process output bytes: strictly tries UTF-8 first, falling back to GBK/CP936
/// so Chinese Windows tools (`cmd`, `java`, `mvn`, `node`) never emit mojibake or abort streams.
pub fn decode_output_bytes(bytes: &[u8]) -> String {
    decode_output_bytes_truncated(bytes, false)
}

/// Decodes raw process output bytes, gracefully dropping an incomplete trailing multibyte
/// character (UTF-8 or GBK/GB18030) when `truncated` indicates the line was cut at a byte cap.
pub fn decode_output_bytes_truncated(bytes: &[u8], truncated: bool) -> String {
    let trimmed = if truncated {
        bytes
    } else {
        let no_lf = bytes.strip_suffix(b"\n").unwrap_or(bytes);
        no_lf.strip_suffix(b"\r").unwrap_or(no_lf)
    };

    match std::str::from_utf8(trimmed) {
        Ok(s) => return s.to_string(),
        Err(err) if truncated && err.error_len().is_none() => {
            // Valid UTF-8 prefix cut mid-character at MAX_LINE_BYTES.
            return std::str::from_utf8(&trimmed[..err.valid_up_to()])
                .unwrap_or_default()
                .to_string();
        }
        Err(_) => {}
    }

    if !truncated {
        let (cow, _, _) = encoding_rs::GBK.decode(trimmed);
        return cow.into_owned();
    }

    // Use streaming GBK decoder with `last = false` so a trailing incomplete multibyte
    // sequence cut by the line byte limit is withheld instead of emitting U+FFFD.
    let mut decoder = encoding_rs::GBK.new_decoder();
    let mut out = String::with_capacity(trimmed.len().saturating_mul(2).max(16));
    let mut offset = 0;
    while offset < trimmed.len() {
        let (res, read, _) = decoder.decode_to_string(&trimmed[offset..], &mut out, false);
        offset += read;
        match res {
            encoding_rs::CoderResult::InputEmpty => break,
            encoding_rs::CoderResult::OutputFull => {
                let remaining = trimmed.len().saturating_sub(offset);
                out.reserve(remaining.saturating_mul(3).max(64));
            }
        }
    }
    out
}

/// Strips ANSI CSI escape sequences for clean log filtering and URL/port matching.
pub fn strip_ansi(input: &str) -> String {
    static RE_ANSI: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re = RE_ANSI.get_or_init(|| {
        Regex::new(r"\x1b\[[0-9;?]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)").unwrap()
    });
    re.replace_all(input, "").into_owned()
}

/// Explicit level of a structured line: `level=info` (slog, logrus) or `"level":"info"` (zap, zerolog).
fn structured_log_level(plain_text: &str) -> Option<&'static str> {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r#"(?i)(?:^|[\s{,])(?:level=|"level"\s*:\s*)"?([a-z]+)"#).unwrap()
    });
    let level = re.captures(plain_text)?[1].to_ascii_lowercase();
    match level.as_str() {
        "error" | "fatal" | "panic" | "dpanic" | "critical" => Some("error"),
        "warn" | "warning" => Some("warn"),
        "info" | "debug" | "trace" => Some("info"),
        _ => None,
    }
}

/// `./main.go:12:5: undefined: foo`, as printed by the Go compiler.
fn is_go_compile_error(plain_text: &str) -> bool {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^(?:vet: )?\S+\.go:[0-9]+:[0-9]+: ").unwrap())
        .is_match(plain_text)
}

/// Go's standard `log` package writes every message to stderr as `2026/01/02 15:04:05 text`.
/// Messages that mention a failure keep the stderr default, since `log.Fatal` looks the same.
fn is_plain_go_log(plain_text: &str) -> bool {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"^[0-9]{4}/[0-9]{2}/[0-9]{2} [0-9]{2}:[0-9]{2}:[0-9]{2}(?:\.[0-9]+)? [^\[]")
            .unwrap()
    });
    if !re.is_match(plain_text) {
        return false;
    }
    let lower = plain_text.to_ascii_lowercase();
    ![
        "error", "fail", "fatal", "panic", "refused", "denied", "bind:",
    ]
    .iter()
    .any(|word| lower.contains(word))
}

/// A level at the start of the line (`error[E0382]:`, `WARN[0000]`) or between delimiters. Other
/// than between spaces or brackets it has to be in capitals, so "found no error" stays plain text.
fn names_error_level(line: &str) -> bool {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(concat!(
            r"(?i:^error(?:$|[^a-z])|^critical:| (?:error|fatal|severe|critical) |\[error\])",
            r"|(?:^|[ |\[])(?:ERROR|FATAL|SEVERE|CRITICAL)[ |\]:：]",
            // The last line of a Python traceback, or a Java or Node.js exception.
            r"|^(?:[0-9][0-9TZ:.,/ -]*)?(?:Uncaught )?[A-Za-z_][\w.]*(?:Error|Exception):",
            r"|\[(?:错误|异常|失败)\]|^(?:错误|异常|失败)[:：]",
        ))
        .unwrap()
    })
    .is_match(line)
}

fn names_warn_level(line: &str) -> bool {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(concat!(
            r"(?i:^warn(?:ing)?(?:$|[^a-z])| warn | warning:|\[warn(?:ing)?\])",
            r"|(?:^|[ |\[])WARN(?:ING)?[ |\]:：]",
            r"|\[警告\]|^警告[:：]",
        ))
        .unwrap()
    })
    .is_match(line)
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

    // zap's console encoder separates columns with tabs.
    let line = plain_text.replace('\t', " ");
    let upper = line.to_ascii_uppercase();
    if upper.contains("LEVEL") {
        if let Some(level) = structured_log_level(plain_text) {
            return level;
        }
    }
    if names_error_level(&line)
        || upper.contains("NPM ERR!")
        || upper.contains("EXCEPTION IN THREAD")
        || upper.contains("CAUSED BY:")
        || upper.contains("APPLICATION FAILED TO START")
        || upper.contains("PORT WAS ALREADY IN USE")
        || upper.contains("TRACEBACK (MOST RECENT CALL LAST):")
        || upper.contains("MODULENOTFOUNDERROR:")
        || upper.contains("SYNTAXERROR:")
        || plain_text.starts_with("panic: ")
        || plain_text.starts_with("fatal error: ")
        || is_go_compile_error(plain_text)
    {
        return "error";
    }
    if names_warn_level(&line) {
        return "warn";
    }
    if stream == "stderr" {
        if upper.contains(" INFO ")
            || upper.starts_with("INFO:")
            || upper.contains(" INFO:")
            || upper.contains("[INFO]")
            || upper.contains("PICKED UP ")
            || plain_text.starts_with("go: downloading ")
            || is_plain_go_log(plain_text)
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
    static RE_LISTEN_ADDR: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();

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

    // Go services print bare addresses: `Listening and serving HTTP on :8080`,
    // `http server started on [::]:1323`, `msg=listening addr=:8080`.
    let re_listen_addr = RE_LISTEN_ADDR.get_or_init(|| {
        Regex::new(
            r#"(?i)(?:\b(?:listening|serving|started|running)\b.{0,40}?\s(?:on|at)\s+|\baddr(?:ess)?"?[=:]\s*"?)(?:localhost|127\.0\.0\.1|0\.0\.0\.0|\[::1?\])?:([0-9]{2,5})\b"#,
        )
        .unwrap()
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

    for re in [re_server_port, re_listen_port, re_listen_addr] {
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
