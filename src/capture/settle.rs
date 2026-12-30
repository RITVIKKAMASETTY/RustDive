use super::{
    diff::{Change, compare},
    screenshot::capture_screen,
};
use anyhow::Result;
use image::RgbaImage;
use std::time::{Duration, Instant};
use tokio::time::sleep;

const BETWEEN_FRAMES: Duration = Duration::from_millis(200);
/// A playing video never stops changing, so don't wait longer than this.
const MAX_WAIT: Duration = Duration::from_secs(3);

/// Waits until the screen stops changing, such as when a window has finished opening.
pub async fn wait_until_still() -> Result<()> {
    // Apps need a moment before they react at all.
    sleep(BETWEEN_FRAMES).await;

    until_still(|| Ok(capture_screen()?.image), BETWEEN_FRAMES, MAX_WAIT).await
}

async fn until_still(
    mut capture: impl FnMut() -> Result<RgbaImage>,
    between: Duration,
    max_wait: Duration,
) -> Result<()> {
    let started = Instant::now();
    let mut before = capture()?;

    while started.elapsed() < max_wait {
        sleep(between).await;
        let now = capture()?;

        // A blinking cursor counts as still.
        if compare(&before, &now) != Change::Large {
            break;
        }
        before = now;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pretends to be a screen whose brightness changes from frame to frame, then stays the same.
    async fn frames_needed(brightness: &[u8], max_wait: Duration) -> usize {
        let mut taken = 0;
        let capture = || {
            let value = brightness[taken.min(brightness.len() - 1)];
            taken += 1;
            Ok(RgbaImage::from_pixel(200, 200, image::Rgba([value; 4])))
        };
        until_still(capture, Duration::ZERO, max_wait).await.unwrap();

        taken
    }

    #[tokio::test]
    async fn stops_as_soon_as_nothing_moves() {
        let plenty = Duration::from_secs(60);

        assert_eq!(frames_needed(&[50], plenty).await, 2);
        assert_eq!(frames_needed(&[0, 50, 100, 150], plenty).await, 5);
    }

    #[tokio::test]
    async fn gives_up_on_a_video() {
        assert_eq!(frames_needed(&[0, 100], Duration::ZERO).await, 1);
    }
}
