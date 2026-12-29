use anyhow::Result;
use enigo::{Button, Coordinate, Direction, Enigo, Mouse};

pub fn move_mouse(enigo: &mut Enigo, x: i32, y: i32) -> Result<()> {
    enigo.move_mouse(x, y, Coordinate::Abs)?;

    Ok(())
}

pub fn click(enigo: &mut Enigo, x: i32, y: i32) -> Result<()> {
    enigo.move_mouse(x, y, Coordinate::Abs)?;
    enigo.button(Button::Left, Direction::Click)?;

    Ok(())
}

pub fn right_click(enigo: &mut Enigo, x: i32, y: i32) -> Result<()> {
    enigo.move_mouse(x, y, Coordinate::Abs)?;
    enigo.button(Button::Right, Direction::Click)?;

    Ok(())
}
