mod executor;

use anyhow::Result;
use enigo::{Enigo, Settings};
use std::{thread, time::Duration};

fn main() -> Result<()> {
    let mut enigo = Enigo::new(&Settings::default())?;

    println!("Mouse demo in 5 seconds, focus TextEdit...");
    thread::sleep(Duration::from_secs(5));

    let pause = Duration::from_secs(2);

    println!("1. Double-click");
    executor::mouse::double_click(&mut enigo, 500, 300)?;
    thread::sleep(pause);

    println!("2. Drag");
    executor::mouse::drag(&mut enigo, (400, 350), (700, 350))?;
    thread::sleep(pause);

    println!("3. Scroll down");
    executor::mouse::scroll_vertical(&mut enigo, 5)?;
    thread::sleep(pause);

    println!("4. Move 100 right");
    executor::mouse::move_by(&mut enigo, 100, 0)?;
    thread::sleep(pause);

    let (x, y) = executor::mouse::position(&enigo)?;
    println!("Mouse is now at ({x}, {y})");

    Ok(())
}
