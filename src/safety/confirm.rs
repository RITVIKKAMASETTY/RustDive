use anyhow::{Context, Result};
use tokio::process::Command;

#[derive(Debug, PartialEq)]
pub enum Answer {
    Allow,
    Skip,
    Stop,
}

/// Asks the user in a macOS dialog, so the app being controlled can get its focus back afterwards.
/// If the caller stops waiting for the answer, the dialog closes.
pub async fn ask_user(question: &str) -> Result<Answer> {
    let output = Command::new("osascript")
        .args([
            "-e",
            "on run argv",
            "-e",
            r#"button returned of (display dialog (item 1 of argv) with title "RustDive" buttons {"Stop", "Skip", "Allow"} default button "Stop" giving up after 60)"#,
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

/// Anything other than a clear Allow or Skip means Stop, including no answer at all.
fn read_answer(button: &str) -> Answer {
    match button.trim() {
        "Allow" => Answer::Allow,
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
        assert_eq!(read_answer("Skip\n"), Answer::Skip);
        assert_eq!(read_answer("Stop\n"), Answer::Stop);
        assert_eq!(read_answer(""), Answer::Stop);
    }
}
