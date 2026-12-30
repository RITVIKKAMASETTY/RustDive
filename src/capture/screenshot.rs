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

pub struct Screenshot {
    pub image: RgbaImage,
    /// Image pixels per mouse point: 2.0 on most Retina screens.
    pub scale: f64,
}

impl Screenshot {
    /// Converts a pixel position in the image to a mouse position.
    pub fn to_mouse(&self, x: u32, y: u32) -> Result<(i32, i32)> {
        if x >= self.image.width() || y >= self.image.height() {
            bail!("({x}, {y}) is outside the screenshot");
        }

        let mouse_x = (f64::from(x) / self.scale) as i32;
        let mouse_y = (f64::from(y) / self.scale) as i32;

        Ok((mouse_x, mouse_y))
    }
}

pub fn capture_screen() -> Result<Screenshot> {
    ensure_screen_permission()?;

    let monitors = Monitor::all()?;

    let monitor = monitors
        .into_iter()
        .find(|monitor| monitor.is_primary().unwrap_or(false))
        .context("No primary monitor found")?;

    let image = monitor.capture_image()?;
    let scale = f64::from(monitor.scale_factor()?);

    Ok(Screenshot { image, scale })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screenshot(width: u32, height: u32, scale: f64) -> Screenshot {
        Screenshot {
            image: RgbaImage::new(width, height),
            scale,
        }
    }

    #[test]
    fn retina_positions_are_halved() {
        let shot = screenshot(2880, 1800, 2.0);

        assert_eq!(shot.to_mouse(2000, 900).unwrap(), (1000, 450));
        assert_eq!(shot.to_mouse(0, 0).unwrap(), (0, 0));
    }

    #[test]
    fn normal_screen_positions_stay_the_same() {
        let shot = screenshot(1920, 1080, 1.0);

        assert_eq!(shot.to_mouse(500, 300).unwrap(), (500, 300));
    }

    #[test]
    fn positions_outside_the_image_are_rejected() {
        let shot = screenshot(2880, 1800, 2.0);

        assert!(shot.to_mouse(2880, 0).is_err());
        assert!(shot.to_mouse(0, 1800).is_err());
    }
}
