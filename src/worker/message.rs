//! What the desktop window and the agent say to each other, one line of JSON at a time.

use crate::{
    agent::{event::Event, task::Mode},
    safety::approval::Asking,
};
use serde::{Deserialize, Serialize};

/// The first line sent to the agent: what to do, and the key to use for Groq.
#[derive(Serialize, Deserialize)]
pub struct Job {
    /// If missing, the agent looks in its environment and `.env` instead.
    pub api_key: Option<String>,
    pub request: Request,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Request {
    Run { goal: String, mode: Mode, asking: Asking },
    /// Records one spoken task and returns its text.
    Listen,
    /// Keeps listening for "Computer, ..." and does one task after another.
    KeepListening { mode: Mode, asking: Asking },
}

/// What the agent sends back.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum Message {
    Event(Event),
    Usage(String),
    /// Ready for someone to say "Computer".
    Listening,
    /// Something to tell the user while listening.
    Hint(String),
    /// A spoken task is about to start.
    Task(String),
    /// A spoken task has ended, and listening goes on.
    TaskDone { good: bool, text: String },
    // Exactly one of these comes last.
    Finished(String),
    Heard(String),
    Stopped,
    Failed(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_job_survives_the_trip() {
        let line = r#"{"api_key": null, "request": {"type": "run", "goal": "Save", "mode": "text_only", "asking": "every_step"}}"#;
        let job: Job = serde_json::from_str(line).unwrap();

        assert!(job.api_key.is_none());
        assert_eq!(
            job.request,
            Request::Run { goal: "Save".to_string(), mode: Mode::TextOnly, asking: Asking::EveryStep }
        );
    }

    /// The window's TypeScript types rely on these exact shapes.
    #[test]
    fn messages_have_a_stable_shape() {
        let thinking = Message::Event(Event::Thinking { step: 1, elements: 40 });
        assert_eq!(
            serde_json::to_string(&thinking).unwrap(),
            r#"{"type":"event","data":{"type":"thinking","data":{"step":1,"elements":40}}}"#
        );
        assert_eq!(
            serde_json::to_string(&Message::Event(Event::Skipped)).unwrap(),
            r#"{"type":"event","data":{"type":"skipped"}}"#
        );
        assert_eq!(
            serde_json::to_string(&Message::TaskDone { good: true, text: "Done".to_string() }).unwrap(),
            r#"{"type":"task_done","data":{"good":true,"text":"Done"}}"#
        );
        assert_eq!(serde_json::to_string(&Message::Stopped).unwrap(), r#"{"type":"stopped"}"#);
    }
}
