use super::{app, keyboard, mouse};
use crate::{
    agent::action::{Action, KeyName, ShortcutName},
    capture::{
        diff::{Change, compare},
        screenshot::{Screenshot, capture_screen},
    },
    perception::{element::Frame, tree::UiTree},
    safety::validate::validate,
};
use anyhow::{Result, bail};
use enigo::{Enigo, Key};
use std::{thread, time::Duration};

/// Carries out one action. `shot` and `ui` are what the AI was looking at.
pub fn run_action(
    enigo: &mut Enigo,
    action: &Action,
    shot: &Screenshot,
    ui: &UiTree,
) -> Result<()> {
    validate(action)?;

    match action {
        Action::ClickElement { id } => {
            let element = ui.get(*id)?;
            if element.info.role == "AXMenuItem" {
                return element.press_menu_item();
            }
            if element.is_from_picture() {
                check_area_unchanged(shot, element.info.frame)?;
            }

            let (x, y) = element.current_centre()?;
            mouse::click(enigo, x, y)
        }
        Action::OpenApp { name } => app::open_app(name),
        Action::Click { x, y } => {
            let (x, y) = shot.grid_to_mouse(*x, *y)?;
            mouse::click(enigo, x, y)
        }
        Action::DoubleClick { x, y } => {
            let (x, y) = shot.grid_to_mouse(*x, *y)?;
            mouse::double_click(enigo, x, y)
        }
        Action::RightClick { x, y } => {
            let (x, y) = shot.grid_to_mouse(*x, *y)?;
            mouse::right_click(enigo, x, y)
        }
        Action::TypeText { text } => keyboard::type_text(enigo, text),
        Action::PressKey { key } => keyboard::press_key(enigo, to_enigo_key(*key)),
        Action::Shortcut { name } => match name {
            ShortcutName::SelectAll => keyboard::select_all(enigo),
            ShortcutName::Copy => keyboard::copy(enigo),
            ShortcutName::Cut => keyboard::cut(enigo),
            ShortcutName::Paste => keyboard::paste(enigo),
            ShortcutName::Undo => keyboard::undo(enigo),
            ShortcutName::New => keyboard::command(enigo, 'n'),
            ShortcutName::NewTab => keyboard::command(enigo, 't'),
            ShortcutName::Save => keyboard::command(enigo, 's'),
            ShortcutName::Find => keyboard::command(enigo, 'f'),
        },
        Action::Scroll { amount } => mouse::scroll_vertical(enigo, *amount),
        Action::Wait { seconds } => {
            thread::sleep(Duration::from_secs(*seconds));
            Ok(())
        }
        Action::Done { .. } => Ok(()),
    }
}

/// OCR text can't be looked up again, so make sure that part of the screen still looks the same.
fn check_area_unchanged(shot: &Screenshot, area: Frame) -> Result<()> {
    let now = capture_screen()?.shrink(shot.image.width());

    if compare(&shot.crop(area), &now.crop(area)) != Change::None {
        bail!("that part of the screen has changed since it was chosen");
    }

    Ok(())
}

fn to_enigo_key(key: KeyName) -> Key {
    match key {
        KeyName::Enter => Key::Return,
        KeyName::Tab => Key::Tab,
        KeyName::Escape => Key::Escape,
        KeyName::Backspace => Key::Backspace,
        KeyName::Up => Key::UpArrow,
        KeyName::Down => Key::DownArrow,
        KeyName::Left => Key::LeftArrow,
        KeyName::Right => Key::RightArrow,
    }
}
