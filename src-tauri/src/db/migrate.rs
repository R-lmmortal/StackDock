//! Schema creation and in-place migrations.

use super::*;

impl Database {
    pub(super) fn migrate(&self) -> AppResult<()> {
        let mut conn = self.lock_conn();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS secret_entries (
                key TEXT PRIMARY KEY,
                label TEXT NOT NULL DEFAULT '',
                backend TEXT NOT NULL DEFAULT 'os-keyring',
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS activity_logs (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                level TEXT NOT NULL DEFAULT 'info',
                category TEXT NOT NULL DEFAULT 'system',
                message TEXT NOT NULL,
                created_at TEXT NOT NULL
            );

            DROP TABLE IF EXISTS items;

            CREATE TABLE IF NOT EXISTS toolchains (
                id TEXT PRIMARY KEY,
                kind TEXT NOT NULL,
                name TEXT NOT NULL,
                version TEXT NOT NULL DEFAULT '',
                home_path TEXT NOT NULL,
                is_default INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_toolchains_kind ON toolchains(kind);

            CREATE TABLE IF NOT EXISTS projects (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                root_dir TEXT NOT NULL DEFAULT '',
                default_jdk_id TEXT REFERENCES toolchains(id) ON DELETE SET NULL,
                default_maven_id TEXT REFERENCES toolchains(id) ON DELETE SET NULL,
                default_gradle_id TEXT REFERENCES toolchains(id) ON DELETE SET NULL,
                wait_for_port_ready INTEGER NOT NULL DEFAULT 0,
                notes TEXT NOT NULL DEFAULT '',
                sort_order INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS services (
                id TEXT PRIMARY KEY,
                project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
                name TEXT NOT NULL,
                kind TEXT NOT NULL,
                root_dir TEXT NOT NULL,
                working_dir TEXT NOT NULL,
                module_name TEXT NOT NULL DEFAULT '',
                command TEXT NOT NULL,
                pre_command TEXT NOT NULL DEFAULT '',
                jdk_id TEXT REFERENCES toolchains(id) ON DELETE SET NULL,
                jvm_args TEXT NOT NULL DEFAULT '',
                spring_profile TEXT NOT NULL DEFAULT '',
                env_json TEXT NOT NULL DEFAULT '{}',
                expected_port INTEGER,
                auto_start_order INTEGER NOT NULL DEFAULT 0,
                auto_build_before_start INTEGER NOT NULL DEFAULT 0,
                sort_order INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_services_project ON services(project_id, sort_order);",
        )?;

        // Ensure `backend` column exists for older secret_entries schemas
        let has_backend_col = {
            let mut stmt = tx.prepare("PRAGMA table_info(secret_entries)")?;
            let cols = stmt
                .query_map([], |row| row.get::<_, String>(1))?
                .collect::<Result<Vec<_>, _>>()?;
            cols.iter().any(|c| c == "backend")
        };
        if !has_backend_col {
            tx.execute(
                "ALTER TABLE secret_entries ADD COLUMN backend TEXT NOT NULL DEFAULT 'os-keyring'",
                [],
            )?;
        }

        // Ensure `wait_for_port_ready` exists for Phase 1 databases upgrading to Phase 2
        let has_wait_port_col = {
            let mut stmt = tx.prepare("PRAGMA table_info(projects)")?;
            let cols = stmt
                .query_map([], |row| row.get::<_, String>(1))?
                .collect::<Result<Vec<_>, _>>()?;
            cols.iter().any(|c| c == "wait_for_port_ready")
        };
        if !has_wait_port_col {
            tx.execute(
                "ALTER TABLE projects ADD COLUMN wait_for_port_ready INTEGER NOT NULL DEFAULT 0",
                [],
            )?;
        }

        // Ensure `auto_build_before_start` exists for databases created earlier
        let has_auto_build_col = {
            let mut stmt = tx.prepare("PRAGMA table_info(services)")?;
            let cols = stmt
                .query_map([], |row| row.get::<_, String>(1))?
                .collect::<Result<Vec<_>, _>>()?;
            cols.iter().any(|c| c == "auto_build_before_start")
        };
        if !has_auto_build_col {
            tx.execute(
                "ALTER TABLE services ADD COLUMN auto_build_before_start INTEGER NOT NULL DEFAULT 0",
                [],
            )?;
        }

        // Node.js, Python and Go can be chosen per project and per service since 0.5.0
        for (table, column) in [
            ("projects", "default_node_id"),
            ("projects", "default_python_id"),
            ("projects", "default_go_id"),
            ("services", "runtime_id"),
        ] {
            let exists = {
                let mut stmt = tx.prepare(&format!("PRAGMA table_info({table})"))?;
                let cols = stmt
                    .query_map([], |row| row.get::<_, String>(1))?
                    .collect::<Result<Vec<_>, _>>()?;
                cols.iter().any(|c| c == column)
            };
            if !exists {
                tx.execute(
                    &format!(
                        "ALTER TABLE {table} ADD COLUMN {column} TEXT
                         REFERENCES toolchains(id) ON DELETE SET NULL"
                    ),
                    [],
                )?;
            }
        }

        // Seed default preferences once
        let defaults = [
            ("theme", "dark"),
            ("close_to_tray", "true"),
            ("log_buffer_lines", "3000"),
            ("java_default_utf8", "true"),
        ];
        for (k, v) in defaults {
            tx.execute(
                "INSERT OR IGNORE INTO settings (key, value) VALUES (?1, ?2)",
                params![k, v],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
}
