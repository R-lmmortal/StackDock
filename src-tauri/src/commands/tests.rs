use super::{persist_secret, validate_font_name, validate_font_size, UI_FONT_SIZES};
use crate::db::Database;
use crate::secrets::{InMemorySecretStore, SecretStore};

#[test]
fn font_settings_reject_css_breakouts_and_out_of_range_sizes() {
    for ok in ["", "Microsoft YaHei UI", "微软雅黑", "Arial (Custom) 2.0"] {
        assert!(validate_font_name(ok).is_ok(), "{ok}");
    }
    for bad in ["a\"; color: red", "a\\", "a;b", "a{b}", "a\nb"] {
        assert!(validate_font_name(bad).is_err(), "{bad}");
    }
    assert!(validate_font_size("界面字号", 14, UI_FONT_SIZES).is_ok());
    assert!(validate_font_size("界面字号", 11, UI_FONT_SIZES).is_err());
    assert!(validate_font_size("界面字号", 17, UI_FONT_SIZES).is_err());
}

#[test]
fn persist_secret_aborts_when_previous_value_is_unreadable() {
    struct Unreadable(InMemorySecretStore);
    impl SecretStore for Unreadable {
        fn try_get(&self, _: &str) -> crate::error::AppResult<Option<String>> {
            Err(crate::error::AppError::Internal("read failed".into()))
        }
        fn set(&self, key: &str, value: &str) -> crate::error::AppResult<&'static str> {
            self.0.set(key, value)
        }
        fn delete(&self, key: &str) -> crate::error::AppResult<()> {
            self.0.delete(key)
        }
    }
    let db = Database::open_in_memory().unwrap();
    let secrets = Unreadable(InMemorySecretStore::new());
    persist_secret(&db, &secrets.0, "api_key", "API", "old").unwrap();
    db.execute_batch_for_test(
        "CREATE TRIGGER fail_update BEFORE UPDATE ON secret_entries
            BEGIN SELECT RAISE(ABORT, 'simulated failure'); END;",
    );
    let result = persist_secret(&db, &secrets, "api_key", "Changed", "new");
    assert!(result.unwrap_err().to_string().contains("read failed"));
    assert_eq!(secrets.0.get("api_key").as_deref(), Some("old"));
    assert_eq!(db.list_secret_metas().unwrap()[0].label, "API");
}

#[test]
fn persist_secret_reports_both_metadata_and_rollback_failures() {
    struct CannotUndo;
    impl SecretStore for CannotUndo {
        fn try_get(&self, _: &str) -> crate::error::AppResult<Option<String>> {
            Ok(None)
        }
        fn set(&self, _: &str, _: &str) -> crate::error::AppResult<&'static str> {
            Ok(crate::secrets::BACKEND_MEMORY)
        }
        fn delete(&self, _: &str) -> crate::error::AppResult<()> {
            Err(crate::error::AppError::Internal("undo failed".into()))
        }
    }
    let db = Database::open_in_memory().unwrap();
    db.execute_batch_for_test(
        "CREATE TRIGGER fail_save BEFORE INSERT ON secret_entries
            BEGIN SELECT RAISE(ABORT, 'metadata failed'); END;",
    );
    let error = persist_secret(&db, &CannotUndo, "key", "label", "test-value")
        .unwrap_err()
        .to_string();
    assert!(error.contains("metadata failed") && error.contains("undo failed"));
    assert!(!error.contains("test-value"));
}

#[test]
fn file_vault_restores_updates_and_rejects_unreadable_data() {
    use crate::secrets::{KeyringSecretStore, BACKEND_ENCRYPTED_FILE};
    let dir = tempfile::tempdir().unwrap();
    let db = Database::open_in_memory().unwrap();
    let store = KeyringSecretStore::new_file_fallback_only(dir.path().into());
    let meta = persist_secret(&db, &store, "api", "API", "old").unwrap();
    assert_eq!(meta.backend, BACKEND_ENCRYPTED_FILE);
    db.execute_batch_for_test(
        "CREATE TRIGGER fail_save BEFORE INSERT ON secret_entries
            BEGIN SELECT RAISE(ABORT, 'metadata failed'); END;",
    );
    for key in ["api", "new_key"] {
        let error = persist_secret(&db, &store, key, "Changed", "new").unwrap_err();
        assert!(error.to_string().contains("metadata failed"));
    }
    assert_eq!(store.try_get("api").unwrap().as_deref(), Some("old"));
    assert!(store.try_get("new_key").unwrap().is_none());
    db.execute_batch_for_test("DROP TRIGGER fail_save;");
    let vault = dir.path().join("vault.enc");
    std::fs::write(&vault, b"truncated").unwrap();
    assert!(store.try_get("api").is_err());
    assert!(persist_secret(&db, &store, "api", "Changed", "new").is_err());
    assert_eq!(std::fs::read(vault).unwrap(), b"truncated");
    assert_eq!(db.list_secret_metas().unwrap()[0].label, "API");
}

#[test]
fn persist_secret_rolls_back_vault_when_metadata_write_fails() {
    let db = Database::open_in_memory().unwrap();
    let secrets = InMemorySecretStore::new();

    persist_secret(&db, &secrets, "api_key", "API", "first-value").unwrap();
    assert_eq!(secrets.get("api_key").as_deref(), Some("first-value"));
    assert_eq!(db.list_secret_metas().unwrap().len(), 1);

    db.execute_batch_for_test(
        "CREATE TRIGGER fail_save BEFORE INSERT ON secret_entries
            BEGIN SELECT RAISE(ABORT, 'simulated failure'); END;",
    );

    let create_err = persist_secret(&db, &secrets, "new_key", "New", "created-value");
    assert!(create_err.is_err());
    assert_eq!(
        secrets.get("new_key"),
        None,
        "a newly written secret must be removed when metadata persistence fails"
    );
    assert_eq!(
        secrets.get("api_key").as_deref(),
        Some("first-value"),
        "rollback of a new key must not delete a different existing secret"
    );

    let update_err = persist_secret(&db, &secrets, "api_key", "API", "second-value");
    assert!(update_err.is_err());
    assert_eq!(
        secrets.get("api_key").as_deref(),
        Some("first-value"),
        "updating an existing secret must restore the previous vault value"
    );
}
