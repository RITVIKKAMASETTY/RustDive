use anyhow::Result;
use enigo::{Coordinate, Enigo, Mouse, Settings};

pub fn move_mouse(x: i32, y: i32) -> Result<()> {
    let mut enigo = Enigo::new(&Settings::default())?;

    enigo.move_mouse(x, y, Coordinate::Abs)?;

    Ok(())
}
