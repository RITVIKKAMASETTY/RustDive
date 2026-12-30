use crate::{perception::element::Frame, safety::validate::GRID_MAX};
use anyhow::{Context, Result, bail};
use core_graphics::access::ScreenCaptureAccess;
use image::{
    DynamicImage, RgbaImage,
    codecs::jpeg::JpegEncoder,
    imageops::{self, FilterType},
};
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

    /// Converts a position on the AI's 0-1000 grid to a mouse position.
    pub fn grid_to_mouse(&self, x: u32, y: u32) -> Result<(i32, i32)> {
        if x > GRID_MAX || y > GRID_MAX {
            bail!("({x}, {y}) is outside the 0-{GRID_MAX} grid");
        }

        let (width, height) = self.image.dimensions();

        // 1000 means the far edge, so stop at the last pixel.
        let pixel_x = (x * width / GRID_MAX).min(width - 1);
        let pixel_y = (y * height / GRID_MAX).min(height - 1);

        self.to_mouse(pixel_x, pixel_y)
    }

    /// The screen's width and height in mouse coordinates.
    pub fn mouse_size(&self) -> (f64, f64) {
        let (width, height) = self.image.dimensions();

        (f64::from(width) / self.scale, f64::from(height) / self.scale)
    }

    /// Cuts out one area, given in mouse coordinates.
    pub fn crop(&self, area: Frame) -> RgbaImage {
        let to_pixels = |points: f64| (points * self.scale).max(0.0) as u32;

        imageops::crop_imm(
            &self.image,
            to_pixels(area.x),
            to_pixels(area.y),
            to_pixels(area.width),
            to_pixels(area.height),
        )
        .to_image()
    }

    /// Makes the image narrower if needed, adjusting the scale so clicks still land correctly.
    pub fn shrink(self, max_width: u32) -> Self {
        let (width, height) = self.image.dimensions();
        if width <= max_width {
            return self;
        }

        let new_height = (height * max_width / width).max(1);

        Self {
            image: imageops::resize(&self.image, max_width, new_height, FilterType::Triangle),
            scale: self.scale * f64::from(max_width) / f64::from(width),
        }
    }

    /// Encodes the image as JPEG, which is far smaller than raw pixels.
    pub fn to_jpeg(&self) -> Result<Vec<u8>> {
        // JPEG has no transparency, so drop the alpha channel first.
        let rgb = DynamicImage::ImageRgba8(self.image.clone()).to_rgb8();

        let mut jpeg = Vec::new();
        JpegEncoder::new_with_quality(&mut jpeg, 80).encode_image(&rgb)?;

        Ok(jpeg)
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
    fn grid_positions_cover_the_whole_screen() {
        let shot = screenshot(2880, 1800, 2.0);

        assert_eq!(shot.grid_to_mouse(0, 0).unwrap(), (0, 0));
        assert_eq!(shot.grid_to_mouse(500, 500).unwrap(), (720, 450));
        assert_eq!(shot.grid_to_mouse(1000, 1000).unwrap(), (1439, 899));
        assert!(shot.grid_to_mouse(1001, 0).is_err());
    }

    #[test]
    fn shrinking_does_not_move_clicks() {
        let small = screenshot(2880, 1800, 2.0).shrink(1280);

        assert_eq!(small.image.dimensions(), (1280, 800));
        assert_eq!(small.mouse_size(), (1440.0, 900.0));
        assert_eq!(small.grid_to_mouse(500, 500).unwrap(), (720, 450));
    }

    #[test]
    fn crops_using_mouse_coordinates() {
        let shot = screenshot(200, 100, 2.0);
        let area = Frame { x: 10.0, y: 10.0, width: 30.0, height: 20.0 };
        assert_eq!(shot.crop(area).dimensions(), (60, 40));

        // The part beyond the edge is cut off.
        let past_edge = Frame { x: 90.0, y: 40.0, width: 30.0, height: 20.0 };
        assert_eq!(shot.crop(past_edge).dimensions(), (20, 20));
    }

    #[test]
    fn jpeg_has_the_right_header() {
        let jpeg = screenshot(64, 64, 1.0).to_jpeg().unwrap();

        assert_eq!(&jpeg[..3], &[0xFF, 0xD8, 0xFF]);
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
