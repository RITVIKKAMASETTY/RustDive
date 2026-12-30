use crate::api_key;
use serde::Serialize;

/// What still needs doing before the agent can work.
#[derive(Serialize)]
pub struct Setup {
    has_key: bool,
}

#[tauri::command]
pub async fn setup() -> Setup {
    Setup { has_key: api_key::is_available() }
}
