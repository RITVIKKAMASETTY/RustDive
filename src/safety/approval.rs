//! Remembers what the user has already agreed to during one task.

use super::confirm::Question;
use serde::{Deserialize, Serialize};

/// The AI's explanation is cut to this, so it can't push the important part out of the pop-up.
const MAX_REASON: usize = 200;
/// Longer, because the user should see what will be typed.
const MAX_ACTION: usize = 600;

/// How often the user wants to be asked.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Asking {
    /// Once for the whole task, then only for risky actions.
    #[default]
    Once,
    EveryStep,
}

/// An action the agent wants to do.
pub struct Request<'a> {
    pub goal: &'a str,
    pub action: &'a str,
    pub reason: &'a str,
    /// Why it needs its own permission, if it does.
    pub risk: Option<String>,
}

pub struct Approval {
    asking: Asking,
    task_allowed: bool,
}

impl Approval {
    pub fn new(asking: Asking) -> Self {
        Self { asking, task_allowed: false }
    }

    /// What to ask the user before this action, or `None` if they've already agreed to it.
    pub fn question(&self, request: &Request) -> Option<Question> {
        let action = shorten(request.action, MAX_ACTION);

        if let Some(risk) = &request.risk {
            let why = shorten(request.reason, MAX_REASON);
            return Some(Question::Action(format!("Careful: {risk}.\n\n{action}\n\nWhy: {why}")));
        }
        if self.asking == Asking::EveryStep {
            return Some(Question::Action(format!("{action}\n\nWhy: {}", shorten(request.reason, MAX_REASON))));
        }
        if self.task_allowed {
            return None;
        }

        Some(Question::Task(format!(
            "Allow this whole task?\n\n{}\n\nFirst step: {action}\n\n\
             I'll still ask before anything that looks risky, such as sending or deleting.",
            shorten(request.goal, MAX_ACTION),
        )))
    }

    pub fn allow_task(&mut self) {
        self.task_allowed = true;
    }

    pub fn ask_every_step(&mut self) {
        self.asking = Asking::EveryStep;
    }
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
            risk: risk.map(str::to_string),
        }
    }

    #[test]
    fn asks_once_then_only_when_risky() {
        let mut approval = Approval::new(Asking::Once);
        assert!(matches!(approval.question(&request(None)), Some(Question::Task(_))));

        approval.allow_task();
        assert_eq!(approval.question(&request(None)), None);

        let Some(Question::Action(text)) = approval.question(&request(Some("It says \"send\""))) else {
            panic!("should ask about this action");
        };
        assert!(text.starts_with("Careful: It says \"send\"."));
    }

    #[test]
    fn can_ask_about_every_step() {
        let mut approval = Approval::new(Asking::Once);
        approval.allow_task();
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
