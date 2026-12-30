mod capture;
mod executor;

use anyhow::Result;
use enigo::{Enigo, Settings};
use std::fs;

fn main() -> Result<()> {
    let shot = capture::screenshot::capture_screen()?;
    let (width, height) = shot.image.dimensions();

    println!("Captured {width} x {height} pixels, scale {}", shot.scale);

    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/screenshots");
    fs::create_dir_all(folder)?;

    let path = format!("{folder}/screenshot.png");
    shot.image.save(&path)?;

    println!("Saved to {path}");

    let (x, y) = shot.to_mouse(width / 2, height / 2)?;
    println!("Moving mouse to the screen centre: ({x}, {y})");

    let mut enigo = Enigo::new(&Settings::default())?;
    executor::mouse::move_mouse(&mut enigo, x, y)?;

    Ok(())
}
