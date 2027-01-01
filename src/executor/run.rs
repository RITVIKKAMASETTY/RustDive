use super::{app, keyboard, mouse};
use crate::{
    agent::action::{Action, KeyName, ShortcutName},
    capture::{
        diff::{Change, compare},
        screenshot::{Screenshot, capture_screen},
    },
    perception::{element::Frame, tree::{UiTree, what_covers}},
    safety::validate::validate,
};
use anyhow::{Result, bail};
use enigo::{Enigo, Key};

/// Carries out one action. `shot` and `ui` are what the AI was looking at.
pub fn run_action(
    enigo: &mut Enigo,
    action: &Action,
    shot: &Screenshot,
    ui: &UiTree,
) -> Result<()> {
    validate(action)?;
    if uses_keyboard(action) {
        ui.check_keyboard_target()?;
    }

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
            // Text from the picture was visible, so nothing covers that.
            if !element.is_from_picture()
                && let Some(app) = what_covers(ui.pid, (x, y))
            {
                bail!("{app} covers it, so scroll or move something first");
            }
            mouse::click(enigo, x, y)
        }
        Action::OpenApp { name } => app::open_app(name),
        Action::Click { x, y } => {
            let (x, y) = find_position(shot, *x, *y)?;
            mouse::click(enigo, x, y)
        }
        Action::DoubleClick { x, y } => {
            let (x, y) = find_position(shot, *x, *y)?;
            mouse::double_click(enigo, x, y)
        }
        Action::RightClick { x, y } => {
            let (x, y) = find_position(shot, *x, *y)?;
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
        // These don't touch anything, so the loop takes care of them.
        Action::Wait { .. } | Action::Done { .. } => Ok(()),
    }
}

fn uses_keyboard(action: &Action) -> bool {
    matches!(action, Action::TypeText { .. } | Action::PressKey { .. } | Action::Shortcut { .. })
}

/// Turns a position from the AI into one for the mouse, if the same thing is still there.
fn find_position(shot: &Screenshot, x: u32, y: u32) -> Result<(i32, i32)> {
    let point = shot.grid_to_mouse(x, y)?;
    check_area_unchanged(shot, area_around(point))?;

    Ok(point)
}

/// About the size of a button.
fn area_around((x, y): (i32, i32)) -> Frame {
    const SIZE: f64 = 40.0;
    let start = |middle: i32| (f64::from(middle) - SIZE / 2.0).max(0.0);

    Frame { x: start(x), y: start(y), width: SIZE, height: SIZE }
}

/// Positions and OCR text can't be looked up again, so make sure that part of the screen still looks the same.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_the_area_around_a_position() {
        let middle = area_around((500, 300));
        assert!(middle.contains((500, 300)) && middle.centre() == (500, 300));

        // Never outside the screen, even in a corner.
        let corner = area_around((3, 3));
        assert!(corner.x == 0.0 && corner.y == 0.0 && corner.contains((3, 3)));
    }
}
