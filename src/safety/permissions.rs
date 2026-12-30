use core_graphics::access::ScreenCaptureAccess;
use objc2_application_services::AXIsProcessTrusted;
use serde::Serialize;

/// The macOS permissions the agent can't work without.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Permissions {
    /// Needed to use the mouse and keyboard and to read other apps' buttons.
    pub accessibility: bool,
    /// Needed to see other apps' windows.
    pub screen_recording: bool,
}

/// Checks without showing any prompts.
pub fn check_permissions() -> Permissions {
    Permissions {
        // SAFETY: takes no arguments and only returns yes or no.
        accessibility: unsafe { AXIsProcessTrusted() },
        screen_recording: ScreenCaptureAccess.preflight(),
    }
}
