use serde::{Deserialize, Serialize};
use std::fmt;

/// Something that happened during a task. The terminal prints these; a window could draw them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum Event {
    Thinking { step: u32, elements: usize },
    Decided { reason: String, action: String },
    /// Groq is busy or a limit was reached, so the agent waits before asking again.
    Waiting { seconds: u64 },
    /// The vision model reached its limit, so this step uses only the text.
    WithoutPicture,
    /// A pop-up is waiting for the user's answer.
    Asking,
    Allowed,
    Skipped,
    Effect(String),
    Rejected(String),
    Failed(String),
    /// The AI couldn't be reached, or its answer made no sense.
    Problem(String),
}

/// How a task ended, when nothing went wrong.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// The AI says it's done. Its summary may also say that it couldn't continue.
    Finished(String),
    StoppedByUser,
}

impl fmt::Display for Event {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Event::Thinking { step, elements } => {
                write!(f, "\nStep {step}: thinking... ({elements} elements)")
            }
            Event::Decided { reason, action } => {
                write!(f, "  Reason: {reason}\n  Action: {action}")
            }
            Event::Effect(effect) => write!(f, "  Effect: {effect}"),
            Event::Waiting { seconds } => {
                write!(f, "  Reached Groq's limit for now, waiting {seconds}s")
            }
            Event::WithoutPicture => write!(f, "  Vision limit reached, using only text for this step"),
            Event::Asking => write!(f, "  Waiting for your answer in the pop-up"),
            Event::Allowed => write!(f, "  Allowed"),
            Event::Skipped => write!(f, "  Skipped"),
            Event::Rejected(why) => write!(f, "  Rejected: {why}"),
            Event::Failed(why) => write!(f, "  Failed: {why}"),
            Event::Problem(why) => write!(f, "  Problem: {why}"),
        }
    }
}

impl fmt::Display for Outcome {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Outcome::Finished(summary) => write!(f, "Finished: {summary}"),
            Outcome::StoppedByUser => write!(f, "Stopped by you"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_read_well_in_the_terminal() {
        let event = Event::Thinking { step: 2, elements: 40 };
        assert_eq!(event.to_string(), "\nStep 2: thinking... (40 elements)");

        let outcome = Outcome::Finished("TextEdit is open".to_string());
        assert_eq!(outcome.to_string(), "Finished: TextEdit is open");
    }
}
