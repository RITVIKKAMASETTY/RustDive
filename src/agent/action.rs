use serde::Deserialize;
use std::fmt;

/// One reply from the AI: what to do next, and why.
#[derive(Debug, Deserialize)]
pub struct Decision {
    pub reason: String,
    pub action: Action,
}

/// Everything the AI is allowed to ask for. Anything else fails to parse.
///
/// Positions use a 0-1000 grid: (0, 0) is the top-left of the screen and
/// (1000, 1000) is the bottom-right, whatever the screen's real size.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Action {
    /// Clicks an element from the numbered list, which is more exact than a position.
    ClickElement { id: usize },
    OpenApp { name: String },
    Click { x: u32, y: u32 },
    DoubleClick { x: u32, y: u32 },
    RightClick { x: u32, y: u32 },
    TypeText { text: String },
    PressKey { key: KeyName },
    Shortcut { name: ShortcutName },
    Scroll { amount: i32 },
    Wait { seconds: u64 },
    Done { summary: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyName {
    Enter,
    Tab,
    Escape,
    Backspace,
    Up,
    Down,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShortcutName {
    SelectAll,
    Copy,
    Cut,
    Paste,
    Undo,
    New,
    NewTab,
    Save,
    Find,
    Spotlight,
}

impl fmt::Display for Action {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Action::ClickElement { id } => write!(f, "click element [{id}]"),
            Action::OpenApp { name } => write!(f, "open the app \"{name}\""),
            Action::Click { x, y } => write!(f, "click at ({x}, {y})"),
            Action::DoubleClick { x, y } => write!(f, "double-click at ({x}, {y})"),
            Action::RightClick { x, y } => write!(f, "right-click at ({x}, {y})"),
            Action::TypeText { text } => write!(f, "type \"{text}\""),
            Action::PressKey { key } => write!(f, "press {key:?}"),
            Action::Shortcut { name } => write!(f, "use shortcut {name:?}"),
            Action::Scroll { amount } => write!(f, "scroll by {amount}"),
            Action::Wait { seconds } => write!(f, "wait {seconds}s"),
            Action::Done { summary } => write!(f, "finish: {summary}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_click() {
        let json = r#"{"reason": "Open it", "action": {"type": "click", "x": 500, "y": 250}}"#;
        let decision: Decision = serde_json::from_str(json).unwrap();

        assert_eq!(decision.reason, "Open it");
        assert_eq!(decision.action, Action::Click { x: 500, y: 250 });
    }

    #[test]
    fn reads_a_named_key() {
        let action: Action = serde_json::from_str(r#"{"type": "press_key", "key": "enter"}"#).unwrap();

        assert_eq!(action, Action::PressKey { key: KeyName::Enter });
    }

    #[test]
    fn the_ai_is_told_about_every_shortcut() {
        // The names listed in the instructions must all be ones we understand.
        for name in ["select_all", "copy", "cut", "paste", "undo", "new", "new_tab", "save", "find", "spotlight"] {
            let json = format!(r#"{{"type": "shortcut", "name": "{name}"}}"#);

            assert!(serde_json::from_str::<Action>(&json).is_ok(), "{name}");
            assert!(crate::agent::decide::SYSTEM_PROMPT.contains(name), "{name}");
        }
    }

    #[test]
    fn rejects_unknown_actions_and_keys() {
        assert!(serde_json::from_str::<Action>(r#"{"type": "delete_files"}"#).is_err());
        assert!(serde_json::from_str::<Action>(r#"{"type": "press_key", "key": "power"}"#).is_err());
    }
}
