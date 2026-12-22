use std::fs;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::json;
use tauri::{AppHandle, State};
use tauri_plugin_autostart::ManagerExt as AutostartManagerExt;
use tauri_plugin_opener::OpenerExt;

use crate::bundle::{self, BundleExportReport, BundleImportPreview, BundleImportResult};
use crate::error::{AppError, AppResult};
use crate::fonts;
use crate::i18n::{normalize_locale_setting, set_locale_setting, tr};
use crate::inspector;
use crate::models::{
    LogEntry, Overview, PortEntry, Project, ProjectCreateIn, ProjectUpdateIn, ScanResult,
    SecretEntryMeta, SecretSaveIn, Service, ServiceArchitecture, ServiceCreateIn,
    ServiceMonitorData, ServiceOrderItem, ServiceRuntimeSnapshot, ServiceUpdateIn, Settings,
    SettingsUpdateIn, SystemFont, Toolchain, ToolchainUpsertIn,
};
use crate::ports;
use crate::rescan::{self, ProjectRescanResult};
use crate::scanner;
use crate::state::AppState;
use crate::toolchain;

mod monitor;
mod projects;
mod runtime;
mod secrets;
mod services;
mod settings;
#[cfg(test)]
mod tests;
mod toolchains;

// Glob re-exports keep `commands::<name>` paths, and the hidden `__cmd__<name>`
// macros that `tauri::generate_handler!` looks up next to each command, working.
pub use monitor::*;
pub use projects::*;
pub use runtime::*;
pub use secrets::*;
pub use services::*;
pub use settings::*;
#[cfg(test)]
use settings::{validate_font_name, validate_font_size, UI_FONT_SIZES};
pub use toolchains::*;
