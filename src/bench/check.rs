use super::task::Check;
use crate::{capture::screenshot::capture_screen, perception::tree::UiTree};
use anyhow::Result;
use std::{thread, time::Duration};

const TRIES: u32 = 5;
const BETWEEN_TRIES: Duration = Duration::from_millis(500);

/// Looks at the real screen to see if a task was done, because the AI can claim it was when it wasn't.
/// Returns why not, if it wasn't.
pub fn find_problem(check: &Check) -> Option<String> {
    try_again(|| {
        let ui = UiTree::read(capture_screen()?.mouse_size())?;
        let texts = ui.known().into_iter().flat_map(|element| [&*element.label, &*element.value]);

        Ok(problem(check, &ui.app, texts))
    })
}

/// Apps can be slow to react and the screen can't always be read, so look a few times before
/// deciding. One bad look must not throw away a whole run.
fn try_again(mut look: impl FnMut() -> Result<Option<String>>) -> Option<String> {
    let mut problem = None;

    for attempt in 1..=TRIES {
        problem = look().unwrap_or_else(|error| Some(format!("the check failed: {error:#}")));
        if problem.is_none() {
            break;
        }
        if attempt < TRIES {
            thread::sleep(BETWEEN_TRIES);
        }
    }

    problem
}

/// Only uses text from the app's own window. Text from elsewhere on the screen could be the task
/// itself, printed in the terminal.
fn problem<'a>(
    check: &Check,
    app: &str,
    mut texts: impl Iterator<Item = &'a str>,
) -> Option<String> {
    if plain(app) != plain(&check.app) {
        return Some(format!("{} should be in front, but {app} is", check.app));
    }

    match &check.shows {
        Some(wanted) if !texts.any(|text| plain(text).contains(&plain(wanted))) => {
            Some(format!("{app} doesn't show \"{wanted}\""))
        }
        _ => None,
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
    use anyhow::bail;

    fn check(shows: Option<&str>) -> Check {
        Check { app: "TextEdit".to_string(), shows: shows.map(str::to_string) }
    }

    fn passes<'a>(check: &Check, app: &str, texts: impl Iterator<Item = &'a str>) -> bool {
        problem(check, app, texts).is_none()
    }

    #[test]
    fn one_bad_look_is_not_the_end() {
        let mut looks = 0;
        let result = try_again(|| {
            looks += 1;
            if looks == 1 { bail!("no app in front") } else { Ok(None) }
        });
        assert_eq!((result, looks), (None, 2));

        let never = try_again(|| bail!("no app in front")).unwrap();
        assert!(never.contains("no app in front"));
    }

    #[test]
    fn says_what_is_wrong() {
        let wrong_app = problem(&check(None), "Safari", [].into_iter()).unwrap();
        assert_eq!(wrong_app, "TextEdit should be in front, but Safari is");

        let missing = problem(&check(Some("hello")), "TextEdit", ["bye"].into_iter()).unwrap();
        assert_eq!(missing, "TextEdit doesn't show \"hello\"");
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
