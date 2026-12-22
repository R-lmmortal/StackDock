use super::*;

const LOG_BYTES: usize = 4 * 1024 * 1024;
const BATCH_BYTES: usize = 256 * 1024;

#[derive(Debug)]
pub struct RingLogBuffer {
    pub(super) entries: VecDeque<LogEntry>,
    bytes: usize,
    pub(super) stats: ServiceLogStats,
    capacity: usize,
    next_seq: u64,
    cleared_through: u64,
}

impl RingLogBuffer {
    pub fn new(capacity: usize) -> Self {
        let cap = capacity.max(1);
        Self {
            entries: VecDeque::new(),
            capacity: cap,
            stats: ServiceLogStats::default(),
            bytes: 0,
            next_seq: 1,
            cleared_through: 0,
        }
    }

    pub fn set_capacity(&mut self, capacity: usize) {
        let cap = capacity.max(1);
        self.capacity = cap;
        while self.entries.len() > self.capacity || self.bytes > LOG_BYTES {
            if let Some(old) = self.entries.pop_front() {
                self.bytes -= old.text.len();
                self.count(&old.level, false);
            }
        }
    }

    pub fn push(&mut self, stream: &str, level: &str, text: String) {
        let entry = LogEntry {
            seq: self.next_seq,
            ts: utc_now_iso(),
            stream: stream.to_string(),
            level: level.to_string(),
            text,
        };
        self.next_seq += 1;
        self.count(level, true);
        self.bytes += entry.text.len();
        if self.entries.len() >= self.capacity {
            if let Some(old) = self.entries.pop_front() {
                self.bytes -= old.text.len();
                self.count(&old.level, false);
            }
        }
        self.entries.push_back(entry);
        self.set_capacity(self.capacity);
    }

    pub fn tail(&self, limit: usize) -> Vec<LogEntry> {
        let len = self.entries.len();
        let take = limit.min(len);
        self.entries.iter().skip(len - take).cloned().collect()
    }

    fn count(&mut self, level: &str, add: bool) {
        let count = match level {
            "error" => &mut self.stats.error_count,
            "warn" => &mut self.stats.warn_count,
            _ => &mut self.stats.info_count,
        };
        if add {
            *count += 1;
            self.stats.total += 1;
        } else {
            *count -= 1;
            self.stats.total -= 1;
        }
    }

    pub fn clear(&mut self) {
        self.stats = ServiceLogStats::default();
        self.cleared_through = self.next_seq - 1;
        self.entries.clear();
        self.bytes = 0;
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub(super) fn next_seq(&self) -> u64 {
        self.next_seq
    }

    /// Scans buffered non-system log entries with `seq >= min_seq`, returning `(matched, last_seen_seq)`.
    pub(super) fn scan_pattern_since(&self, min_seq: u64, re: &regex::Regex) -> (bool, u64) {
        let mut last = min_seq.saturating_sub(1);
        for entry in &self.entries {
            if entry.seq < min_seq {
                continue;
            }
            last = entry.seq;
            if entry.stream == "system" {
                continue;
            }
            let plain = strip_ansi(&entry.text);
            if re.is_match(&plain) {
                return (true, last);
            }
        }
        (false, last)
    }
}
#[derive(Default)]
pub(super) struct LogInterest {
    cursors: HashMap<String, u64>,
}

impl ProcessManager {
    // 游标直接读取环形缓冲，消费者慢时也不会累积第二份日志队列。
    pub fn watch_logs(&self, cursors: HashMap<String, u64>) {
        self.interest
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .cursors = cursors;
    }

    pub fn flush_pending_logs(&self) {
        if self.paused.load(Ordering::Acquire) {
            return;
        }
        let batches = {
            let mut interest = self.interest.lock().unwrap_or_else(|e| e.into_inner());
            if interest.cursors.is_empty() {
                return;
            }
            let entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
            interest
                .cursors
                .iter_mut()
                .filter_map(|(id, cursor)| {
                    let ring = &entries.get(id)?.logs;
                    ring.batch(id, cursor)
                })
                .collect::<Vec<_>>()
        };
        for batch in batches {
            if let Ok(v) = serde_json::to_value(batch) {
                self.emit("service-logs-batch", v);
            }
        }
    }

    pub fn clear_logs(&self, id: &str) -> u64 {
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        let Some(entry) = entries.get_mut(id) else {
            return 0;
        };
        entry.logs.clear();
        entry.logs.next_seq - 1
    }

    pub fn forget_services(&self, ids: &[String]) {
        let mut interest = self.interest.lock().unwrap_or_else(|e| e.into_inner());
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        for id in ids {
            interest.cursors.remove(id);
            entries.remove(id);
        }
    }
}

impl RingLogBuffer {
    fn batch(&self, id: &str, cursor: &mut u64) -> Option<LogBatchEvent> {
        let first_seq = self.entries.front()?.seq;
        let offset = cursor.saturating_add(1).saturating_sub(first_seq) as usize;
        let mut bytes = 0;
        let mut lines = Vec::new();
        for item in self.entries.iter().skip(offset) {
            bytes += item.text.len() + std::mem::size_of::<LogEntry>();
            if !lines.is_empty() && bytes > BATCH_BYTES {
                break;
            }
            lines.push(item.clone());
        }
        *cursor = lines.last()?.seq;
        Some(LogBatchEvent {
            service_id: id.into(),
            entries: lines,
            first_seq,
            evicted: first_seq > self.cleared_through + 1,
        })
    }
}

// fill_buf 每次只借用一个固定大小的块，超长行剩余部分消费到下一次换行。
async fn read_bounded<R: tokio::io::AsyncBufRead + Unpin>(
    reader: &mut R,
    buf: &mut Vec<u8>,
) -> std::io::Result<Option<String>> {
    buf.clear();
    let mut truncated = false;
    loop {
        let chunk = reader.fill_buf().await?;
        if chunk.is_empty() && buf.is_empty() {
            return Ok(None);
        }
        let newline = chunk.iter().position(|&b| b == b'\n');
        let len = newline.unwrap_or(chunk.len());
        let keep = len.min(MAX_LINE_BYTES - buf.len());
        let only_trailing_cr = newline.is_some() && keep + 1 == len && chunk[keep] == b'\r';
        truncated |= keep < len && !only_trailing_cr;
        buf.extend_from_slice(&chunk[..keep]);
        let done = chunk.is_empty() || newline.is_some();
        reader.consume(len + usize::from(newline.is_some()));
        if done {
            break;
        }
    }
    let mut line = decode_output_bytes_truncated(buf, truncated);
    if truncated {
        line.push_str(crate::i18n::tr(" …[已截断]", " ...[truncated]"));
    }
    Ok(Some(line))
}

pub(super) async fn read_stream_lines<R: tokio::io::AsyncRead + Unpin>(
    reader: R,
    pm: Arc<ProcessManager>,
    (id, stream, run): (String, &'static str, Option<u64>),
) {
    let mut reader = BufReader::new(reader);
    let mut buf = Vec::new();
    while let Ok(Some(text)) = read_bounded(&mut reader, &mut buf).await {
        if is_batch_abort_prompt(&text) && pm.get_snapshot(&id).status == "stopping" {
            continue;
        }
        pm.append_stream_output(&id, stream, text, run);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ring_and_delivery_have_byte_limits() {
        let mut ring = RingLogBuffer::new(3000);
        for _ in 0..100 {
            ring.push("stdout", "info", "x".repeat(MAX_LINE_BYTES));
        }
        assert_eq!(ring.len(), LOG_BYTES / MAX_LINE_BYTES);
        let mut cursor = 0;
        let batch = ring.batch("a", &mut cursor).unwrap();
        assert!(batch.first_seq > 1 && batch.evicted);
        assert!(batch.entries.len() * MAX_LINE_BYTES <= BATCH_BYTES);
        assert_eq!(
            ring.batch("a", &mut cursor).unwrap().entries[0].seq,
            batch.entries.last().unwrap().seq + 1
        );
    }
    #[test]
    fn cleared_lines_are_not_reported_as_evicted() {
        let mut ring = RingLogBuffer::new(2);
        ring.push("stdout", "info", "a".into());
        ring.clear();
        ring.push("stdout", "info", "b".into());
        assert!(!ring.batch("a", &mut 0).unwrap().evicted);
        ring.push("stdout", "info", "c".into());
        ring.push("stdout", "info", "d".into());
        assert!(ring.batch("a", &mut 0).unwrap().evicted);
    }
    #[test]
    fn late_lines_cannot_resurrect_deleted_entries() {
        let pm = ProcessManager::new(500, PathBuf::new());
        pm.append_log_line("a", "stdout", "a".into());
        pm.append_log_line("b", "stdout", "b".into());
        pm.forget_services(&["a".into()]);
        pm.append_output("a", "stdout", "late".into(), Some(0));
        assert_eq!(pm.get_snapshots().len(), 1);
        assert_eq!(pm.get_logs("b", None)[0].text, "b");
    }

    #[tokio::test]
    async fn read_bounded_handles_gbk_mid_char_truncation_and_exact_crlf_boundary() {
        // 1. GBK Chinese line cut in the middle of a 2-byte character at MAX_LINE_BYTES:
        //    'a' (1 byte) + 32768 * '中' (0xD6, 0xD0) -> byte index 65535 is dangling lead 0xD6.
        let mut gbk_raw = Vec::with_capacity(MAX_LINE_BYTES + 16);
        gbk_raw.push(b'a');
        for _ in 0..(MAX_LINE_BYTES / 2 + 2) {
            gbk_raw.extend_from_slice(&[0xD6, 0xD0]); // GBK '中'
        }
        gbk_raw.extend_from_slice(b"\r\nnext\n");

        let mut reader = BufReader::new(std::io::Cursor::new(gbk_raw));
        let mut buf = Vec::new();
        let line1 = read_bounded(&mut reader, &mut buf).await.unwrap().unwrap();
        assert!(
            !line1.contains('\u{FFFD}'),
            "truncated GBK line must not emit U+FFFD replacement char"
        );
        assert!(line1.starts_with("a中中"));
        assert!(
            line1.ends_with("…[已截断]") || line1.ends_with("...[truncated]"),
            "truncated line must include truncation suffix: {line1}"
        );
        let line2 = read_bounded(&mut reader, &mut buf).await.unwrap().unwrap();
        assert_eq!(line2, "next");

        // 2. Exact MAX_LINE_BYTES payload followed immediately by CRLF must NOT be flagged truncated.
        let mut exact_crlf = vec![b'z'; MAX_LINE_BYTES];
        exact_crlf.extend_from_slice(b"\r\n");
        let mut reader2 = BufReader::new(std::io::Cursor::new(exact_crlf));
        let line_exact = read_bounded(&mut reader2, &mut buf).await.unwrap().unwrap();
        assert_eq!(line_exact.len(), MAX_LINE_BYTES);
        assert!(
            !line_exact.contains("已截断") && !line_exact.contains("truncated"),
            "exact MAX_LINE_BYTES + CRLF must not falsely truncate"
        );
    }

    #[tokio::test]
    async fn logged_endpoints_are_capped_and_do_not_grow_unbounded() {
        let pm = ProcessManager::new(500, PathBuf::new());
        for port in 10000..(10000 + MAX_LOGGED_ENDPOINTS + 40) {
            pm.append_stream_output(
                "svc-noisy",
                "stdout",
                format!("proxied request to http://127.0.0.1:{port}/health"),
                None,
            );
        }
        let entries = pm.entries.lock().unwrap();
        let count = entries["svc-noisy"].logged_endpoints.len();
        assert_eq!(
            count, MAX_LOGGED_ENDPOINTS,
            "logged_endpoints must be capped at MAX_LOGGED_ENDPOINTS"
        );
    }
}
