mod executor;

use anyhow::Result;

fn main() -> Result<()> {
    println!("Moving mouse...");

    executor::mouse::move_mouse(500, 300)?;

    println!("Mouse moved successfully!");

    Ok(())
}
