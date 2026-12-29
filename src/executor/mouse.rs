use anyhow::Result;
use enigo::{Axis, Button, Coordinate, Direction, Enigo, Mouse};
use std::{thread, time::Duration};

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

pub fn middle_click(enigo: &mut Enigo, x: i32, y: i32) -> Result<()> {
    enigo.move_mouse(x, y, Coordinate::Abs)?;
    enigo.button(Button::Middle, Direction::Click)?;

    Ok(())
}

pub fn double_click(enigo: &mut Enigo, x: i32, y: i32) -> Result<()> {
    enigo.move_mouse(x, y, Coordinate::Abs)?;
    enigo.button(Button::Left, Direction::Click)?;
    enigo.button(Button::Left, Direction::Click)?;

    Ok(())
}

pub fn move_by(enigo: &mut Enigo, dx: i32, dy: i32) -> Result<()> {
    enigo.move_mouse(dx, dy, Coordinate::Rel)?;

    Ok(())
}

pub fn position(enigo: &Enigo) -> Result<(i32, i32)> {
    let position = enigo.location()?;

    Ok(position)
}

/// Positive scrolls down, negative scrolls up.
pub fn scroll_vertical(enigo: &mut Enigo, amount: i32) -> Result<()> {
    enigo.scroll(amount, Axis::Vertical)?;

    Ok(())
}

/// Positive scrolls right, negative scrolls left.
pub fn scroll_horizontal(enigo: &mut Enigo, amount: i32) -> Result<()> {
    enigo.scroll(amount, Axis::Horizontal)?;

    Ok(())
}

pub fn drag(enigo: &mut Enigo, from: (i32, i32), to: (i32, i32)) -> Result<()> {
    // macOS needs a moment to register each step before the next one.
    let pause = Duration::from_millis(50);

    enigo.move_mouse(from.0, from.1, Coordinate::Abs)?;
    thread::sleep(pause);

    enigo.button(Button::Left, Direction::Press)?;
    thread::sleep(pause);

    let moved = enigo.move_mouse(to.0, to.1, Coordinate::Abs);
    thread::sleep(pause);

    // Release the button even if the move failed, then report the move's error.
    enigo.button(Button::Left, Direction::Release)?;
    moved?;

    Ok(())
}
