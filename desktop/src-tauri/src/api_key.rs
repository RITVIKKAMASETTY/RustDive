//! Keeps the Groq key in the macOS Keychain. The page can save or remove it, but never read it.

use security_framework::passwords::{
    delete_generic_password, get_generic_password, set_generic_password,
};
use std::env;

const SERVICE: &str = "com.rustdive.desktop";
const ACCOUNT: &str = "groq-api-key";
/// What macOS answers when there is nothing saved.
const NOT_FOUND: i32 = -25300;

pub fn saved_key() -> Option<String> {
    let key = get_generic_password(SERVICE, ACCOUNT).ok()?;

    String::from_utf8(key).ok()
}

/// True if there's a key in the Keychain, or in `.env` while developing.
pub fn is_available() -> bool {
    env::var("GROQ_API_KEY").is_ok_and(|key| !key.is_empty()) || saved_key().is_some()
}

/// Saves the key, or removes the saved one if the text is empty.
#[tauri::command]
pub async fn save_key(key: String) -> Result<(), String> {
    let key = key.trim();

    if key.is_empty() {
        return match delete_generic_password(SERVICE, ACCOUNT) {
            Err(error) if error.code() != NOT_FOUND => Err(format!("Could not remove the key: {error}")),
            _ => Ok(()),
        };
    }

    set_generic_password(SERVICE, ACCOUNT, key.as_bytes())
        .map_err(|error| format!("Could not save the key: {error}"))
}
