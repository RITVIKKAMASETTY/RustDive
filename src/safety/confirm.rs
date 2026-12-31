use anyhow::{Context, Result};
use tokio::process::Command;

#[derive(Debug, PartialEq)]
pub enum Answer {
    Allow,
    Skip,
    Stop,
    /// Don't allow the whole task, but ask about each action.
    AskEachStep,
}

/// What a pop-up is about, which decides its buttons.
#[derive(Debug, Clone, PartialEq)]
pub enum Question {
    Task(String),
    Action(String),
}

/// Shows the pop-up that fits the question.
pub async fn ask(question: &Question) -> Result<Answer> {
    match question {
        Question::Task(text) => show(text, r#"{"Stop", "Ask each step", "Allow task"}"#).await,
        Question::Action(text) => ask_user(text).await,
    }
}

pub async fn ask_user(question: &str) -> Result<Answer> {
    show(question, r#"{"Stop", "Skip", "Allow"}"#).await
}

/// Asks the user in a macOS dialog, so the app being controlled can get its focus back afterwards.
/// If the caller stops waiting for the answer, the dialog closes.
async fn show(question: &str, buttons: &str) -> Result<Answer> {
    // The question is passed separately, so nothing in it can be run as a script.
    let script = format!(
        r#"button returned of (display dialog (item 1 of argv) with title "RustDive" buttons {buttons} default button "Stop" giving up after 60)"#
    );
    let output = Command::new("osascript")
        .args([
            "-e",
            "on run argv",
            "-e",
            &script,
            "-e",
            "end run",
            "--",
            question,
        ])
        .kill_on_drop(true)
        .output()
        .await
        .context("Could not show the confirmation dialog")?;

    Ok(read_answer(&String::from_utf8_lossy(&output.stdout)))
}

/// Anything other than a clear answer means Stop, including no answer at all.
fn read_answer(button: &str) -> Answer {
    match button.trim() {
        "Allow" | "Allow task" => Answer::Allow,
        "Ask each step" => Answer::AskEachStep,
        "Skip" => Answer::Skip,
        _ => Answer::Stop,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_clear_answer_continues() {
        assert_eq!(read_answer("Allow\n"), Answer::Allow);
        assert_eq!(read_answer("Allow task\n"), Answer::Allow);
        assert_eq!(read_answer("Ask each step\n"), Answer::AskEachStep);
        assert_eq!(read_answer("Skip\n"), Answer::Skip);
        assert_eq!(read_answer("Stop\n"), Answer::Stop);
        assert_eq!(read_answer(""), Answer::Stop);
    }
}
