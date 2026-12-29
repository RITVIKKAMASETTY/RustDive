use anyhow::Result;
use enigo::{Direction, Enigo, Key, Keyboard};

pub fn type_text(enigo: &mut Enigo, text: &str) -> Result<()> {
    enigo.text(text)?;

    Ok(())
}

pub fn press_enter(enigo: &mut Enigo) -> Result<()> {
    enigo.key(Key::Return, Direction::Click)?;

    Ok(())
}
