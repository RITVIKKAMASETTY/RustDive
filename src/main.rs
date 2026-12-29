mod executor;

use anyhow::Result;
use enigo::{Enigo, Settings};
use std::{thread, time::Duration};

fn main() -> Result<()> {
    let mut enigo = Enigo::new(&Settings::default())?;

    println!("Right-clicking at (500, 300) in 5 seconds...");

    thread::sleep(Duration::from_secs(5));

    executor::mouse::right_click(&mut enigo, 500, 300)?;

    println!("Right-clicked!");

    Ok(())
}
