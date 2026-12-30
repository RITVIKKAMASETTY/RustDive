use anyhow::Result;
use enigo::{Direction, Enigo, Key, Keyboard};

pub fn type_text(enigo: &mut Enigo, text: &str) -> Result<()> {
    enigo.text(text)?;

    Ok(())
}

pub fn press_enter(enigo: &mut Enigo) -> Result<()> {
    press_key(enigo, Key::Return)
}

pub fn press_key(enigo: &mut Enigo, key: Key) -> Result<()> {
    enigo.key(key, Direction::Click)?;

    Ok(())
}

/// Holds the modifiers, taps the key, then releases the modifiers.
/// Example: `shortcut(enigo, &[Key::Meta, Key::Shift], Key::Unicode('z'))`
pub fn shortcut(enigo: &mut Enigo, modifiers: &[Key], key: Key) -> Result<()> {
    let result = hold_and_tap(enigo, modifiers, key);

    // Release every modifier even if something failed, so none stay stuck.
    let mut release_result = Ok(());
    for modifier in modifiers.iter().rev() {
        let released = enigo.key(*modifier, Direction::Release);
        if released.is_err() {
            release_result = released;
        }
    }

    result?;
    release_result?;

    Ok(())
}

fn hold_and_tap(enigo: &mut Enigo, modifiers: &[Key], key: Key) -> Result<()> {
    for modifier in modifiers {
        enigo.key(*modifier, Direction::Press)?;
    }

    press_key(enigo, key)
}

/// Presses Command and a letter.
pub fn command(enigo: &mut Enigo, letter: char) -> Result<()> {
    shortcut(enigo, &[Key::Meta], Key::Unicode(letter))
}

pub fn select_all(enigo: &mut Enigo) -> Result<()> {
    command(enigo, 'a')
}

pub fn copy(enigo: &mut Enigo) -> Result<()> {
    command(enigo, 'c')
}

pub fn cut(enigo: &mut Enigo) -> Result<()> {
    command(enigo, 'x')
}

pub fn paste(enigo: &mut Enigo) -> Result<()> {
    command(enigo, 'v')
}

pub fn undo(enigo: &mut Enigo) -> Result<()> {
    command(enigo, 'z')
}

pub fn spotlight(enigo: &mut Enigo) -> Result<()> {
    shortcut(enigo, &[Key::Meta], Key::Space)
}
