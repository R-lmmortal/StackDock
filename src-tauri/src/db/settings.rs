//! Settings key/value access and the activity log.

use super::*;

impl Database {
    pub fn get_setting(&self, key: &str, default: &str) -> String {
        let conn = self.lock_conn();
        conn.query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params![key],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .ok()
        .flatten()
        .unwrap_or_else(|| default.to_string())
    }

    pub fn set_setting(&self, key: &str, value: &str) -> AppResult<()> {
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn get_log_buffer_lines(&self) -> usize {
        self.get_setting("log_buffer_lines", "3000")
            .parse::<usize>()
            .unwrap_or(3000)
            .clamp(200, 20000)
    }

    pub fn get_java_default_utf8(&self) -> bool {
        self.get_setting("java_default_utf8", "true") != "false"
    }

    /// Reads a font size in px, falling back when the stored value is missing or out of range.
    pub fn get_font_size(&self, key: &str, default: u32, range: RangeInclusive<u32>) -> u32 {
        self.get_setting(key, "")
            .parse::<u32>()
            .ok()
            .filter(|size| range.contains(size))
            .unwrap_or(default)
    }

    pub fn record_activity(&self, level: &str, category: &str, message: &str) {
        let conn = self.lock_conn();
        let _ = conn.execute(
            "INSERT INTO activity_logs (level, category, message, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![level, category, message, utc_now_iso()],
        );
        let _ = conn.execute(
            "DELETE FROM activity_logs WHERE id <= (SELECT COALESCE(MAX(id), 0) - 500 FROM activity_logs)",
            [],
        );
    }

    pub fn clear_activity(&self) -> AppResult<()> {
        let conn = self.lock_conn();
        conn.execute("DELETE FROM activity_logs", [])?;
        Ok(())
    }

    pub fn list_activity(&self, limit: i64) -> AppResult<Vec<ActivityLog>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT id, level, category, message, created_at
             FROM activity_logs ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt
            .query_map(params![limit.clamp(1, 200)], |r| {
                Ok(ActivityLog {
                    id: r.get(0)?,
                    level: r.get(1)?,
                    category: r.get(2)?,
                    message: r.get(3)?,
                    created_at: r.get(4)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }
}
