use anyhow::Result;
use enigo::{Axis, Button, Coordinate, Direction, Enigo, Mouse};
use std::{thread, time::Duration};

const GLIDE_STEPS: u32 = 30;
const GLIDE_TIME: Duration = Duration::from_millis(400);

/// Glides to a position, so the user can see where the agent is going.
pub fn move_mouse(enigo: &mut Enigo, x: i32, y: i32) -> Result<()> {
    let start = position(enigo)?;

    if start != (x, y) {
        for step in 1..=GLIDE_STEPS {
            let (x, y) = point_on_the_way(start, (x, y), step);
            enigo.move_mouse(x, y, Coordinate::Abs)?;
            thread::sleep(GLIDE_TIME / GLIDE_STEPS);
        }
    }

    Ok(())
}

/// Starts and ends slowly, like a hand does. The last step is exactly the end.
fn point_on_the_way(start: (i32, i32), end: (i32, i32), step: u32) -> (i32, i32) {
    let time = f64::from(step) / f64::from(GLIDE_STEPS);
    let progress = time * time * (3.0 - 2.0 * time);
    let between = |from: i32, to: i32| from + (f64::from(to - from) * progress).round() as i32;

    (between(start.0, end.0), between(start.1, end.1))
}

pub fn click(enigo: &mut Enigo, x: i32, y: i32) -> Result<()> {
    move_mouse(enigo, x, y)?;
    enigo.button(Button::Left, Direction::Click)?;

    Ok(())
}

pub fn right_click(enigo: &mut Enigo, x: i32, y: i32) -> Result<()> {
    move_mouse(enigo, x, y)?;
    enigo.button(Button::Right, Direction::Click)?;

    Ok(())
}

pub fn middle_click(enigo: &mut Enigo, x: i32, y: i32) -> Result<()> {
    move_mouse(enigo, x, y)?;
    enigo.button(Button::Middle, Direction::Click)?;

    Ok(())
}

pub fn double_click(enigo: &mut Enigo, x: i32, y: i32) -> Result<()> {
    move_mouse(enigo, x, y)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glides_smoothly_and_lands_exactly() {
        let (start, end) = ((100, 800), (900, 10));
        let path: Vec<_> = (1..=GLIDE_STEPS).map(|step| point_on_the_way(start, end, step)).collect();

        assert_eq!(path.last(), Some(&end));
        assert!(path.windows(2).all(|pair| pair[0].0 <= pair[1].0 && pair[0].1 >= pair[1].1));
        // Slow at first, fast in the middle.
        assert!(path[0].0 - start.0 < path[15].0 - path[14].0);
    }
}
