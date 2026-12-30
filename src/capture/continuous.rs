use super::screenshot::{Screenshot, capture_screen};
use anyhow::Result;
use std::{
    thread,
    time::{Duration, Instant},
};

/// Captures `count` frames, starting one every `interval`, and hands each to `on_frame`
/// along with how long the capture took.
pub fn capture_frames(
    count: u32,
    interval: Duration,
    mut on_frame: impl FnMut(u32, Screenshot, Duration) -> Result<()>,
) -> Result<()> {
    for number in 1..=count {
        let started = Instant::now();

        let shot = capture_screen()?;
        on_frame(number, shot, started.elapsed())?;

        // Wait only for whatever is left of the interval.
        if number < count {
            thread::sleep(interval.saturating_sub(started.elapsed()));
        }
    }

    Ok(())
}
