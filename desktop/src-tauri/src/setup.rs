use crate::api_key;
use rustdive::safety::permissions::{Permissions, check_permissions};
use serde::{Deserialize, Serialize};
use std::process::Command;

/// What still needs doing before the agent can work.
#[derive(Serialize)]
pub struct Setup {
    has_key: bool,
    #[serde(flatten)]
    permissions: Permissions,
}

#[tauri::command]
pub async fn setup() -> Setup {
    Setup {
        has_key: api_key::is_available(),
        permissions: check_permissions(),
    }
}

/// The page picks from this list, so it can't open anything else.
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SettingsPage {
    Accessibility,
    ScreenRecording,
}

#[tauri::command]
pub async fn open_settings(page: SettingsPage) -> Result<(), String> {
    let name = match page {
        SettingsPage::Accessibility => "Privacy_Accessibility",
        SettingsPage::ScreenRecording => "Privacy_ScreenCapture",
    };

    Command::new("open")
        .arg(format!("x-apple.systempreferences:com.apple.preference.security?{name}"))
        .status()
        .map(|_| ())
        .map_err(|error| format!("Could not open System Settings: {error}"))
}
