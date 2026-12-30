use anyhow::{Context, Result};
use image::RgbaImage;
use xcap::Monitor;

pub fn capture_screen() -> Result<RgbaImage> {
    let monitors = Monitor::all()?;

    let monitor = monitors
        .into_iter()
        .find(|monitor| monitor.is_primary().unwrap_or(false))
        .context("No primary monitor found")?;

    let image = monitor.capture_image()?;

    Ok(image)
}
