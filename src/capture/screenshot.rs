use anyhow::{Context, Result, bail};
use core_graphics::access::ScreenCaptureAccess;
use image::RgbaImage;
use xcap::Monitor;

/// Without this permission macOS gives us only the wallpaper, with no error.
fn ensure_screen_permission() -> Result<()> {
    let access = ScreenCaptureAccess;

    if access.preflight() {
        return Ok(());
    }

    // Asks macOS to show its permission prompt.
    access.request();

    bail!(
        "Screen Recording permission is missing. Enable it for the app you run this from in \
         System Settings > Privacy & Security > Screen & System Audio Recording, \
         then quit and reopen that app."
    )
}

pub fn capture_screen() -> Result<RgbaImage> {
    ensure_screen_permission()?;

    let monitors = Monitor::all()?;

    let monitor = monitors
        .into_iter()
        .find(|monitor| monitor.is_primary().unwrap_or(false))
        .context("No primary monitor found")?;

    let image = monitor.capture_image()?;

    Ok(image)
}
