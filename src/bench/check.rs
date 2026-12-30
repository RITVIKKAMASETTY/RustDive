use super::task::Check;
use crate::{capture::screenshot::capture_screen, perception::tree::UiTree};
use anyhow::Result;
use std::{thread, time::Duration};

const TRIES: u32 = 5;
const BETWEEN_TRIES: Duration = Duration::from_millis(500);

/// Looks at the real screen to see if a task was done, because the AI can claim it was when it wasn't.
/// Apps can be slow to react, so it looks a few times before saying no.
pub fn is_done(check: &Check) -> Result<bool> {
    for attempt in 1..=TRIES {
        let ui = UiTree::read(capture_screen()?.mouse_size())?;
        let texts = ui.known().into_iter().flat_map(|element| [&*element.label, &*element.value]);

        if passes(check, &ui.app, texts) {
            return Ok(true);
        }
        if attempt < TRIES {
            thread::sleep(BETWEEN_TRIES);
        }
    }

    Ok(false)
}

/// Only uses text from the app's own window. Text from elsewhere on the screen could be the task
/// itself, printed in the terminal.
fn passes<'a>(check: &Check, app: &str, mut texts: impl Iterator<Item = &'a str>) -> bool {
    if !plain(app).eq(&plain(&check.app)) {
        return false;
    }

    match &check.shows {
        Some(wanted) => texts.any(|text| plain(text).contains(&plain(wanted))),
        None => true,
    }
}

/// Keeps only letters, numbers and single spaces, in lower case. Calculator, for example, puts
/// invisible characters around its result.
fn plain(text: &str) -> String {
    let text: String = text
        .chars()
        .filter(|letter| letter.is_alphanumeric() || letter.is_whitespace())
        .collect();

    text.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(shows: Option<&str>) -> Check {
        Check { app: "TextEdit".to_string(), shows: shows.map(str::to_string) }
    }

    #[test]
    fn the_right_app_must_be_in_front() {
        assert!(passes(&check(None), "TextEdit", [].into_iter()));
        assert!(!passes(&check(None), "Terminal", [].into_iter()));
        assert!(!passes(&check(Some("hello")), "Terminal", ["hello"].into_iter()));
    }

    #[test]
    fn the_text_must_be_in_the_window() {
        let wanted = check(Some("hello 4821"));

        assert!(passes(&wanted, "TextEdit", ["File", "Hello  4821\n"].into_iter()));
        assert!(!passes(&wanted, "TextEdit", ["hello 1111"].into_iter()));
        assert!(!passes(&wanted, "TextEdit", ["hello", "4821"].into_iter()));
    }

    #[test]
    fn ignores_invisible_characters_and_separators() {
        assert_eq!(plain("\u{200e}1,408"), "1408");
    }
}
