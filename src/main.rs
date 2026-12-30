mod capture;
mod executor;

use anyhow::Result;
use std::fs;

fn main() -> Result<()> {
    let image = capture::screenshot::capture_screen()?;

    println!("Captured {} x {} pixels", image.width(), image.height());

    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/screenshots");
    fs::create_dir_all(folder)?;

    let path = format!("{folder}/screenshot.png");
    image.save(&path)?;

    println!("Saved to {path}");

    Ok(())
}
