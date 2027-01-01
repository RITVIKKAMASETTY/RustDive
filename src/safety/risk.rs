//! Decides which actions need the user's permission, even after they've allowed the whole task.
//! When something isn't clearly harmless, it counts as risky.

use crate::{
    agent::action::{Action, KeyName, ShortcutName},
    capture::screenshot::Screenshot,
    perception::{
        element::UiElement,
        tree::{UiTree, is_text_box},
    },
};

/// Apps where one action can run commands, change the Mac or show secrets.
const SENSITIVE_APPS: [&str; 45] = [
    "terminal", "iterm", "iterm2", "warp", "ghostty", "kitty", "alacritty", "code", "cursor",
    "antigravity", "xcode", "editor", "automator", "shortcuts", "settings", "preferences", "keychain",
    "password", "passwords", "1password", "bitwarden", "wallet", "bank", "utility", "installer",
    "monitor", "rustdive", "wezterm", "hyper", "tabby", "zed", "idea", "intellij", "pycharm",
    "webstorm", "rustrover", "studio", "emacs", "vim", "sublime", "docker", "remote", "sharing", "claude",
    "codex",
];
/// Nothing in here can do harm, not even "Delete".
const HARMLESS_APPS: [&str; 1] = ["calculator"];
/// In these, Enter only starts a new line. Elsewhere it can send a message or a form.
const WRITING_APPS: [&str; 2] = ["textedit", "notes"];

/// Words on buttons that change, send, buy or confirm something.
const RISKY_WORDS: [&str; 85] = [
    "accept", "agree", "allow", "apply", "approve", "archive", "authorise", "authorize", "bin", "block", "book",
    "buy", "call", "checkout", "clear", "comment", "confirm", "continue", "deactivate", "delete", "disable",
    "discard", "donate", "don", "download", "eject", "empty", "enable", "erase", "execute", "follow", "forget", "format",
    "grant", "import", "install", "invite", "join", "leave", "login", "logoff", "logout", "merge", "move", "ok", "order",
    "overwrite", "password", "pay", "payment", "permanently", "post", "proceed", "publish", "purchase", "push",
    "quit", "reboot", "remove", "replace", "reply", "reset", "restart", "restore", "revert", "run", "send",
    "share", "shut", "sign", "signout", "signup", "submit", "subscribe", "sync", "transfer", "trash", "unfollow", "uninstall",
    "unsubscribe", "update", "upgrade", "upload", "withdraw", "yes",
];

/// Why this action needs permission, or `None` if it's harmless.
pub fn risk(action: &Action, shot: &Screenshot, ui: &UiTree) -> Option<String> {
    // These touch nothing in the app.
    if matches!(action, Action::OpenApp { .. } | Action::Wait { .. } | Action::Done { .. }) {
        return None;
    }
    if ui.app.trim().is_empty() {
        return Some("I can't tell which app is in front".to_string());
    }
    if is_sensitive(&ui.app) {
        return Some(format!("{} can change your Mac or show private things", ui.app));
    }

    match action {
        Action::ClickElement { id } => match ui.get(*id) {
            Ok(element) => risky_click(&element.info, ui),
            Err(_) => Some("I can't tell what would be clicked".to_string()),
        },
        // Even a harmless-looking file can be a program.
        Action::DoubleClick { .. } if is_any(&ui.app, &["finder"]) => {
            Some("Opening a file can run it".to_string())
        }
        Action::Click { x, y } | Action::DoubleClick { x, y } | Action::RightClick { x, y } => {
            let target = shot.grid_to_mouse(*x, *y).ok().and_then(|point| smallest_at(ui, point));
            match target {
                Some(element) => risky_click(element, ui),
                None => Some("I can't tell what's in that place".to_string()),
            }
        }
        Action::TypeText { .. } if ui.is_typing_a_password() => {
            Some("The cursor is in a password field".to_string())
        }
        // Without a text box, letters can be commands. In some mail apps, "e" archives.
        // In Finder, pasting copies files.
        Action::TypeText { .. }
        | Action::PressKey { key: KeyName::Backspace }
        | Action::Shortcut { name: ShortcutName::Cut | ShortcutName::Paste | ShortcutName::Undo }
            if !ui.has_cursor() && !is_any(&ui.app, &HARMLESS_APPS) =>
        {
            Some("I can't see a text box with the cursor in it".to_string())
        }
        Action::PressKey { key: KeyName::Enter }
            if !is_any(&ui.app, &HARMLESS_APPS) && !is_any(&ui.app, &WRITING_APPS) =>
        {
            Some("Enter can send or confirm something".to_string())
        }
        _ => None,
    }
}

pub fn is_sensitive(app: &str) -> bool {
    is_any(app, &SENSITIVE_APPS)
}

fn risky_click(element: &UiElement, ui: &UiTree) -> Option<String> {
    let from_the_app = element.role.starts_with("AX");
    let in_window = ui.window.is_some_and(|window| window.contains(element.frame.centre()));
    if !from_the_app && !in_window {
        return Some(format!("That's outside {}'s window", ui.app));
    }
    // Clicking a text box only moves the cursor, whatever is written in it.
    if from_the_app && (is_any(&ui.app, &HARMLESS_APPS) || is_text_box(&element.role)) {
        return None;
    }
    // This only opens a menu, even if it's called "Format". Its items are judged by themselves.
    if element.role == "AXMenuBarItem" {
        return None;
    }
    if element.role == "Icon" {
        return Some("I'm only guessing what this icon does".to_string());
    }

    let text = format!("{} {}", element.label, element.value);
    words(&split_joined_words(&text))
        .chain(words(&text))
        .find(|word| RISKY_WORDS.contains(&word.as_str()))
        .map(|word| format!("It says \"{word}\""))
}

/// Turns "deleteAll" into "delete All".
fn split_joined_words(text: &str) -> String {
    let mut result = String::new();
    let mut after_small = false;
    for letter in text.chars() {
        if after_small && letter.is_uppercase() {
            result.push(' ');
        }
        after_small = letter.is_lowercase();
        result.push(letter);
    }

    result
}

fn smallest_at(ui: &UiTree, point: (i32, i32)) -> Option<&UiElement> {
    ui.known()
        .into_iter()
        .filter(|element| element.frame.contains(point))
        .min_by(|a, b| {
            let area = |element: &UiElement| element.frame.width * element.frame.height;
            area(a).total_cmp(&area(b))
        })
}

fn is_any(app: &str, names: &[&str]) -> bool {
    words(app).any(|word| names.contains(&word.as_str()))
}

/// The words in a text, in small letters and without punctuation.
pub fn words(text: &str) -> impl Iterator<Item = String> {
    text.split(|letter: char| !letter.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::perception::{element::Frame, tree::HIDDEN_PASSWORD};
    use image::RgbaImage;

    fn in_app(app: &str, role: &str, label: &str, action: Action) -> Option<String> {
        let shot = Screenshot { image: RgbaImage::new(1000, 1000), scale: 1.0 };
        let element = UiElement {
            role: role.to_string(),
            label: label.to_string(),
            value: String::new(),
            frame: Frame { x: 100.0, y: 100.0, width: 50.0, height: 20.0 },
        };

        risk(&action, &shot, &UiTree::pretend(app, vec![element]))
    }

    fn click(app: &str, role: &str, label: &str) -> Option<String> {
        in_app(app, role, label, Action::ClickElement { id: 1 })
    }

    #[test]
    fn everyday_clicks_are_fine() {
        assert_eq!(click("Calculator", "AXButton", "Equals"), None);
        assert_eq!(click("Calculator", "AXButton", "Delete"), None);
        assert_eq!(click("Safari", "AXLink", "Weather in Pune"), None);
        assert_eq!(click("Mail", "AXTextField", "Subject"), None);
        assert_eq!(click("TextEdit", "AXMenuBarItem", "Format"), None);
        assert!(click("TextEdit", "AXMenuItem", "Move To…").is_some());
        // "send" must be a word, not part of one.
        assert_eq!(click("Safari", "AXLink", "Townsend museum"), None);
    }

    #[test]
    fn asks_before_anything_that_matters() {
        for label in ["Send", "Delete…", "Move to Bin", "Buy now", "Don't Save", "OK", "Sign in", "PAY £5"] {
            assert!(click("Safari", "AXButton", label).is_some(), "{label}");
            assert!(click("Safari", "ScreenText", label).is_some(), "{label}");
        }
        assert!(click("Safari", "Icon", "a magnifying glass").is_some());
    }

    #[test]
    fn always_asks_in_sensitive_or_unknown_apps() {
        for app in ["Terminal", "Antigravity IDE", "System Settings", "Visual Studio Code", "Keychain Access", ""] {
            assert!(click(app, "AXButton", "Search").is_some(), "{app}");
            assert!(in_app(app, "AXTextArea", "", Action::TypeText { text: "ls".to_string() }).is_some());
        }
    }

    #[test]
    fn a_position_is_judged_by_what_is_there() {
        let at = |x, label| in_app("Safari", "AXButton", label, Action::Click { x, y: 110 });

        assert_eq!(at(110, "Next page"), None);
        assert!(at(110, "Send").is_some());
        assert!(at(500, "Next page").is_some(), "nothing known there");
    }

    #[test]
    fn tricks_do_not_get_past() {
        for label in ["deleteAll", "delete_all", "SignOut", "Signout", "Make a payment", "✅ Allow", "“Post”"] {
            assert!(click("Safari", "AXButton", label).is_some(), "{label}");
        }
        for app in ["Zed", "Android Studio", "IntelliJ IDEA", "Screen Sharing", "TERMINAL"] {
            assert!(click(app, "AXButton", "Next").is_some(), "{app}");
        }
        // A page can name its own elements, but not the app they're in.
        assert!(click("Safari", "AXButton", "Calculator: Delete").is_some());
    }

    #[test]
    fn files_are_not_opened_or_pasted_unasked() {
        let open = Action::DoubleClick { x: 110, y: 110 };
        assert!(in_app("Finder", "AXTextField", "holiday.jpg", open).is_some());

        let paste = Action::Shortcut { name: ShortcutName::Paste };
        assert!(in_app("Finder", "AXButton", "Documents", paste.clone()).is_some());

        let shot = Screenshot { image: RgbaImage::new(10, 10), scale: 1.0 };
        assert_eq!(risk(&paste, &shot, &UiTree::pretend_typing("TextEdit", "AXTextArea", "")), None);
    }

    #[test]
    fn enter_is_only_harmless_where_it_makes_a_new_line() {
        let enter = |app| in_app(app, "AXTextArea", "", Action::PressKey { key: KeyName::Enter });

        assert_eq!(enter("TextEdit"), None);
        assert!(enter("WhatsApp").is_some());
        let tab = Action::PressKey { key: KeyName::Tab };
        assert_eq!(in_app("WhatsApp", "AXTextArea", "", tab), None);
    }

    #[test]
    fn never_types_a_password_unasked() {
        let typing_in = |app, value| {
            let shot = Screenshot { image: RgbaImage::new(10, 10), scale: 1.0 };
            risk(&Action::TypeText { text: "e".to_string() }, &shot, &UiTree::pretend_typing(app, "AXTextField", value))
        };

        assert!(typing_in("Safari", HIDDEN_PASSWORD).is_some());
        assert_eq!(typing_in("Safari", "please send"), None);
    }

    #[test]
    fn letters_can_be_commands_without_a_text_box() {
        let letter = Action::TypeText { text: "e".to_string() };

        assert!(in_app("Mail", "AXButton", "Inbox", letter.clone()).is_some());
        assert_eq!(in_app("Calculator", "AXButton", "Equals", letter), None);
        assert!(in_app("Mail", "AXButton", "", Action::PressKey { key: KeyName::Backspace }).is_some());
    }

    #[test]
    fn text_in_another_window_is_not_part_of_the_app() {
        let shot = Screenshot { image: RgbaImage::new(1000, 1000), scale: 1.0 };
        let text = |x| UiElement {
            role: "ScreenText".to_string(),
            label: "Hello".to_string(),
            value: String::new(),
            frame: Frame { x, y: 0.0, width: 10.0, height: 10.0 },
        };
        let click = |x| risk(&Action::ClickElement { id: 1 }, &shot, &UiTree::pretend("Calculator", vec![text(x)]));

        assert_eq!(click(100.0), None);
        assert!(click(1200.0).is_some());
    }
}
