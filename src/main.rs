mod capture;
mod executor;

use anyhow::{Context, Result};
use std::{fs, time::Duration};

fn main() -> Result<()> {
    let mut latest = None;

    capture::continuous::capture_frames(10, Duration::from_millis(500), |number, shot, took| {
        let megabytes = shot.image.as_raw().len() as f64 / 1_000_000.0;
        println!("Frame {number}: {} ms, {megabytes:.1} MB", took.as_millis());

        latest = Some(shot);

        Ok(())
    })?;

    let shot = latest.context("No frames were captured")?;

    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/screenshots");
    fs::create_dir_all(folder)?;

    let path = format!("{folder}/screenshot.png");
    shot.image.save(&path)?;

    println!("Saved the last frame to {path}");

    Ok(())
}
