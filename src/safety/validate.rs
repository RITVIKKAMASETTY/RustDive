use crate::agent::action::Action;
use anyhow::{Result, bail};

pub const GRID_MAX: u32 = 1000;
const MAX_TEXT_LENGTH: usize = 500;
const MAX_APP_NAME: usize = 60;
const MAX_SCROLL: i32 = 20;
const MAX_WAIT_SECONDS: u64 = 10;

/// Checks an action from the AI before anything touches the mouse or keyboard.
pub fn validate(action: &Action) -> Result<()> {
    match action {
        Action::Click { x, y } | Action::DoubleClick { x, y } | Action::RightClick { x, y } => {
            if *x > GRID_MAX || *y > GRID_MAX {
                bail!("position ({x}, {y}) is outside the 0-{GRID_MAX} grid");
            }
        }
        Action::TypeText { text } => {
            if text.is_empty() {
                bail!("there is no text to type");
            }
            if text.chars().count() > MAX_TEXT_LENGTH {
                bail!("text is longer than {MAX_TEXT_LENGTH} characters");
            }
            // A hidden newline would press Enter without being a press_key action.
            if text.chars().any(char::is_control) {
                bail!("text contains newlines or control characters");
            }
        }
        Action::OpenApp { name } => {
            // No slashes, so it can only be the name of an installed app, not a file somewhere.
            let is_allowed = |letter: char| letter.is_alphanumeric() || " .-+&'".contains(letter);
            let starts_well = name.starts_with(char::is_alphanumeric);

            if !starts_well || name.chars().count() > MAX_APP_NAME || !name.chars().all(is_allowed) {
                bail!("{name:?} is not a valid app name");
            }
        }
        Action::Scroll { amount } => {
            if *amount == 0 || !(-MAX_SCROLL..=MAX_SCROLL).contains(amount) {
                bail!("scroll amount {amount} must be between -{MAX_SCROLL} and {MAX_SCROLL}, not 0");
            }
        }
        Action::Wait { seconds } => {
            if *seconds > MAX_WAIT_SECONDS {
                bail!("waiting {seconds}s is over the {MAX_WAIT_SECONDS}s limit");
            }
        }
        Action::ClickElement { id } => {
            if *id == 0 {
                bail!("element numbers start at 1");
            }
        }
        // These only allow values from a fixed list, so parsing already checked them.
        Action::PressKey { .. } | Action::Shortcut { .. } | Action::Done { .. } => {}
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn type_text(text: &str) -> Action {
        Action::TypeText { text: text.to_string() }
    }

    #[test]
    fn accepts_sensible_actions() {
        assert!(validate(&Action::Click { x: 0, y: 1000 }).is_ok());
        assert!(validate(&type_text("Rust documentation")).is_ok());
        assert!(validate(&Action::Scroll { amount: -5 }).is_ok());
    }

    #[test]
    fn rejects_element_zero() {
        assert!(validate(&Action::ClickElement { id: 0 }).is_err());
        assert!(validate(&Action::ClickElement { id: 1 }).is_ok());
    }

    #[test]
    fn rejects_positions_off_the_grid() {
        assert!(validate(&Action::Click { x: 1001, y: 0 }).is_err());
        assert!(validate(&Action::RightClick { x: 0, y: 5000 }).is_err());
    }

    #[test]
    fn rejects_unsafe_text() {
        assert!(validate(&type_text("")).is_err());
        assert!(validate(&type_text("ls\n")).is_err());
        assert!(validate(&type_text(&"a".repeat(501))).is_err());
    }

    #[test]
    fn only_opens_apps_by_name() {
        let open = |name: &str| validate(&Action::OpenApp { name: name.to_string() });

        for name in ["TextEdit", "Visual Studio Code", "zoom.us", "1Password"] {
            assert!(open(name).is_ok(), "{name}");
        }
        for name in ["", " ", "/tmp/Bad.app", "../Bad", "-n", "Text\nEdit", &"a".repeat(61)] {
            assert!(open(name).is_err(), "{name:?}");
        }
    }

    #[test]
    fn rejects_extreme_scrolls_and_waits() {
        assert!(validate(&Action::Scroll { amount: 0 }).is_err());
        assert!(validate(&Action::Scroll { amount: i32::MIN }).is_err());
        assert!(validate(&Action::Wait { seconds: 11 }).is_err());
    }
}
