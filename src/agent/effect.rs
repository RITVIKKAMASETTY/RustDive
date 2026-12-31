//! Works out what an action did, so the AI can tell whether it worked and when it's finished.

use crate::{
    capture::{
        diff::{Change, compare},
        screenshot::Screenshot,
    },
    perception::{
        element::UiElement,
        tree::{HIDDEN_PASSWORD, UiTree, is_text_box},
    },
    safety::redact::redact,
};
use std::collections::HashSet;

const MAX_NEW_TEXTS: usize = 3;
const MAX_LETTERS: usize = 60;

/// What the agent saw at one moment.
pub struct View {
    pub shot: Screenshot,
    pub ui: UiTree,
}

/// Compares the front window before and after an action. The rest of the screen is left out, because
/// it changes by itself: our own log scrolling in a terminal used to look like every click had worked.
pub fn describe_effect(before: &View, shot: &Screenshot, ui: &UiTree) -> String {
    if before.ui.pid != ui.pid || before.ui.app != ui.app {
        return format!("{} is in front now", if ui.app.is_empty() { "another app" } else { &ui.app });
    }

    let has_open_menu = |ui: &UiTree| ui.known().iter().any(|element| element.role == "AXMenuItem");
    if has_open_menu(ui) && !has_open_menu(&before.ui) {
        return "a menu opened, and its items are in the list now".to_string();
    }

    let change = match (before.ui.window, ui.window) {
        (Some(old), Some(new)) if old == new => compare(&before.shot.crop(old), &shot.crop(new)),
        (None, None) => compare(&before.shot.image, &shot.image),
        // It moved, or a different window opened.
        _ => Change::Large,
    };
    let texts = new_texts(&before.ui, ui);
    if !texts.is_empty() {
        return format!("the window now shows {}", texts.join(", "));
    }

    match change {
        Change::None => "nothing in the window changed, so it may not have worked",
        Change::Small => "only a very small part of the window changed",
        Change::Large => "the window changed",
    }
    .to_string()
}

/// Text that wasn't in the window before. The app's own words come before OCR, which can misread.
fn new_texts(before: &UiTree, after: &UiTree) -> Vec<String> {
    let old: HashSet<_> = before.known().into_iter().flat_map(|old| [&*old.label, &*old.value]).collect();
    let in_window = |element: &UiElement| {
        after.window.is_some_and(|window| window.contains(element.frame.centre()))
    };
    let find = |wanted: fn(&str) -> bool| -> Vec<String> {
        after
            .known()
            .into_iter()
            .filter(|element| wanted(&element.role) && in_window(element))
            .map(|element| if element.value.is_empty() { &*element.label } else { &*element.value })
            .filter(|text| !text.is_empty() && *text != HIDDEN_PASSWORD && !old.contains(text))
            .take(MAX_NEW_TEXTS)
            .map(|text| format!("{:?}", redact(text).chars().take(MAX_LETTERS).collect::<String>()))
            .collect()
    };

    let from_app = find(|role| matches!(role, "AXStaticText" | "AXHeading") || is_text_box(role));
    if from_app.is_empty() { find(|role| role == "ScreenText") } else { from_app }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::perception::element::Frame;
    use image::{Rgba, RgbaImage};

    fn view(app: &str, texts: &[(&str, &str, f64)], brightness: u8) -> View {
        let elements = texts.iter().map(|(role, value, x)| UiElement {
            role: role.to_string(),
            label: String::new(),
            value: value.to_string(),
            frame: Frame { x: *x, y: 10.0, width: 10.0, height: 10.0 },
        });
        // The window covers the left 1,000 points. Only the part to its right gets brighter.
        let image = RgbaImage::from_fn(1200, 100, |x, _| Rgba([if x < 1000 { 0 } else { brightness }; 4]));

        View { shot: Screenshot { image, scale: 1.0 }, ui: UiTree::pretend(app, elements.collect()) }
    }

    fn effect(before: &View, after: &View) -> String {
        describe_effect(before, &after.shot, &after.ui)
    }

    #[test]
    fn says_what_the_window_shows_now() {
        let before = view("Calculator", &[("AXStaticText", "7+5", 10.0)], 0);
        let after = view("Calculator", &[("AXStaticText", "12", 10.0), ("ScreenText", "l2", 10.0)], 0);

        assert_eq!(effect(&before, &after), "the window now shows \"12\"");
    }

    #[test]
    fn ignores_everything_outside_the_window() {
        let before = view("Calculator", &[], 0);
        let after = view("Calculator", &[("ScreenText", "Step 5: thinking...", 1100.0)], 200);

        assert!(effect(&before, &after).contains("nothing in the window changed"));
    }

    #[test]
    fn notices_an_open_menu() {
        let after = view("TextEdit", &[("AXMenuItem", "Rename…", 10.0)], 0);

        assert!(effect(&view("TextEdit", &[], 0), &after).contains("a menu opened"));
    }

    #[test]
    fn notices_another_app() {
        assert_eq!(effect(&view("Mail", &[], 0), &view("Notes", &[], 0)), "Notes is in front now");
    }

    #[test]
    fn never_repeats_secrets() {
        let before = view("Safari", &[], 0);
        let key = view("Safari", &[("AXStaticText", "gsk_abcDEF1234567890xyz", 10.0)], 0);
        assert!(!effect(&before, &key).contains("gsk_"));

        let password = view("Safari", &[("AXTextField", HIDDEN_PASSWORD, 10.0)], 0);
        assert!(!effect(&before, &password).contains("password"));
    }
}
