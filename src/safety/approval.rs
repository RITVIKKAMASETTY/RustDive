//! Remembers what the user has already agreed to during one task.

use super::{confirm::Question, risk::words};
use serde::{Deserialize, Serialize};

/// The AI's explanation is cut to this, so it can't push the important part out of the pop-up.
const MAX_REASON: usize = 200;
/// Longer, because the user should see what will be typed.
const MAX_ACTION: usize = 600;

/// How often the user wants to be asked.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Asking {
    /// Never, not even before something risky. The ways to stop still work.
    #[default]
    Never,
    /// Once for the whole task, then only for risky actions.
    Once,
    EveryStep,
}

/// An action the agent wants to do.
pub struct Request<'a> {
    pub goal: &'a str,
    pub action: &'a str,
    pub reason: &'a str,
    /// The app it happens in, or the one it opens.
    pub app: &'a str,
    /// Why it needs its own permission, if it does.
    pub risk: Option<String>,
}

pub struct Approval {
    asking: Asking,
    task_allowed: bool,
    /// Apps the user has already allowed something in.
    apps: Vec<String>,
}

impl Approval {
    pub fn new(asking: Asking) -> Self {
        Self { asking, task_allowed: false, apps: Vec::new() }
    }

    /// What to ask the user before this action, or `None` if they've already agreed to it.
    pub fn question(&self, request: &Request) -> Option<Question> {
        if self.asking == Asking::Never {
            return None;
        }
        let action = shorten(request.action, MAX_ACTION);

        if let Some(risk) = &request.risk {
            let why = shorten(request.reason, MAX_REASON);
            return Some(Question::Action(format!("Careful: {risk}.\n\n{action}\n\nWhy: {why}")));
        }
        if self.asking == Asking::EveryStep {
            return Some(Question::Action(format!("{action}\n\nWhy: {}", shorten(request.reason, MAX_REASON))));
        }
        if self.task_allowed {
            if self.knows(request.app, request.goal) {
                return None;
            }
            return Some(Question::Action(format!(
                "This uses {}, which your task didn't mention.\n\n{action}\n\nWhy: {}",
                shorten(request.app, MAX_REASON),
                shorten(request.reason, MAX_REASON),
            )));
        }

        Some(Question::Task(format!(
            "Allow this whole task?\n\n{}\n\nFirst step: {action}\n\n\
             I'll still ask before anything that looks risky, such as sending or deleting, \
             and before using another app.",
            shorten(request.goal, MAX_ACTION),
        )))
    }

    /// Call this when the user allows what `question` asked.
    pub fn allow(&mut self, question: &Question, app: &str) {
        if matches!(question, Question::Task(_)) {
            self.task_allowed = true;
        }
        self.apps.push(app.to_string());
    }

    fn knows(&self, app: &str, goal: &str) -> bool {
        let goal: Vec<_> = words(goal).collect();
        let named = words(app).count() > 0 && words(app).all(|word| goal.contains(&word));

        named || self.apps.iter().any(|allowed| is_same_app(allowed, app))
    }

    pub fn ask_every_step(&mut self) {
        self.asking = Asking::EveryStep;
    }
}

/// An app can have a longer and a shorter name, such as "Google Chrome" and "Chrome".
fn is_same_app(one: &str, other: &str) -> bool {
    let (one, other): (Vec<_>, Vec<_>) = (words(one).collect(), words(other).collect());
    let (short, long) = if one.len() < other.len() { (one, other) } else { (other, one) };

    !short.is_empty() && short.iter().all(|word| long.contains(word))
}

/// Puts text on one line and limits its length.
fn shorten(text: &str, max_letters: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= max_letters {
        return line;
    }

    line.chars().take(max_letters).chain(['…']).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(risk: Option<&str>) -> Request<'static> {
        Request {
            goal: "Say hello",
            action: "type \"hello\"",
            reason: "Because",
            app: "TextEdit",
            risk: risk.map(str::to_string),
        }
    }

    #[test]
    fn asks_once_then_only_when_risky() {
        let mut approval = Approval::new(Asking::Once);
        let question = approval.question(&request(None)).unwrap();
        assert!(matches!(question, Question::Task(_)));

        approval.allow(&question, "TextEdit");
        assert_eq!(approval.question(&request(None)), None);

        let Some(Question::Action(text)) = approval.question(&request(Some("It says \"send\""))) else {
            panic!("should ask about this action");
        };
        assert!(text.starts_with("Careful: It says \"send\"."));
    }

    #[test]
    fn asks_before_using_an_app_nobody_mentioned() {
        let mut approval = Approval::new(Asking::Once);
        approval.allow(&Question::Task(String::new()), "Chrome");
        let asks = |approval: &Approval, app| {
            let request = Request { goal: "Copy my notes to TextEdit", app, ..request(None) };
            approval.question(&request).is_some()
        };

        for fine in ["Google Chrome", "Chrome", "TextEdit", "Notes"] {
            assert!(!asks(&approval, fine), "{fine}");
        }
        assert!(asks(&approval, "Mail") && asks(&approval, ""));

        // Allowing it once is enough.
        approval.allow(&Question::Action(String::new()), "Mail");
        assert!(!asks(&approval, "Mail"));
    }

    #[test]
    fn can_be_turned_off() {
        let approval = Approval::new(Asking::Never);

        assert_eq!(approval.question(&request(Some("It says \"send\""))), None);
    }

    #[test]
    fn can_ask_about_every_step() {
        let mut approval = Approval::new(Asking::Once);
        approval.allow(&Question::Task(String::new()), "TextEdit");
        approval.ask_every_step();

        assert!(matches!(approval.question(&request(None)), Some(Question::Action(_))));
    }

    #[test]
    fn the_ai_cannot_flood_the_pop_up() {
        let flood = "safe\n".repeat(500);
        let request = Request { reason: &flood, ..request(Some("It says \"pay\"")) };
        let Some(Question::Action(text)) = Approval::new(Asking::Once).question(&request) else {
            panic!("should ask");
        };

        assert!(text.chars().count() < 300 && text.lines().count() == 5);
    }
}
