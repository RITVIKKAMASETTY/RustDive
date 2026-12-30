use crate::agent::task::Mode;
use anyhow::{Result, bail};

pub const HELP: &str = "Usage:
  cargo run -- \"Open TextEdit\"      do a task
  cargo run -- --voice              say a task out loud
  cargo run -- --look               show what the agent sees, without doing anything

Options:
  --text-only    never send screenshots, only text";

#[derive(Debug, PartialEq)]
pub enum Command {
    Help,
    Look,
    Run { goal: String, mode: Mode },
    Voice { mode: Mode },
}

/// Reads the words typed after the program's name.
pub fn parse(words: impl IntoIterator<Item = String>) -> Result<Command> {
    let mut mode = Mode::Vision;
    let mut look = false;
    let mut voice = false;
    let mut goal = Vec::new();

    for word in words {
        match word.as_str() {
            "--help" | "-h" => return Ok(Command::Help),
            "--look" => look = true,
            "--voice" => voice = true,
            "--text-only" => mode = Mode::TextOnly,
            // Options come first, so dashes inside the goal itself are fine.
            option if option.starts_with("--") && goal.is_empty() => {
                bail!("Unknown option {option}\n\n{HELP}")
            }
            _ => goal.push(word),
        }
    }

    if look {
        return Ok(Command::Look);
    }

    let goal = goal.join(" ").trim().to_string();
    if voice {
        if !goal.is_empty() {
            bail!("Either type the task or use --voice, not both");
        }
        return Ok(Command::Voice { mode });
    }
    if goal.is_empty() {
        bail!("Tell me what to do\n\n{HELP}");
    }

    Ok(Command::Run { goal, mode })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(words: &[&str]) -> Result<Command> {
        parse(words.iter().map(|word| word.to_string()))
    }

    #[test]
    fn reads_a_goal_with_or_without_quotes() {
        let expected = Command::Run { goal: "Open TextEdit".to_string(), mode: Mode::Vision };

        assert_eq!(read(&["Open TextEdit"]).unwrap(), expected);
        assert_eq!(read(&["Open", "TextEdit"]).unwrap(), expected);
    }

    #[test]
    fn reads_options() {
        assert_eq!(read(&["--look"]).unwrap(), Command::Look);
        assert_eq!(read(&["--help"]).unwrap(), Command::Help);
        assert_eq!(
            read(&["--text-only", "Save"]).unwrap(),
            Command::Run { goal: "Save".to_string(), mode: Mode::TextOnly }
        );
    }

    #[test]
    fn reads_voice() {
        assert_eq!(read(&["--voice"]).unwrap(), Command::Voice { mode: Mode::Vision });
        assert_eq!(
            read(&["--voice", "--text-only"]).unwrap(),
            Command::Voice { mode: Mode::TextOnly }
        );
        assert!(read(&["--voice", "Open TextEdit"]).is_err());
    }

    #[test]
    fn rejects_mistakes() {
        assert!(read(&[]).is_err());
        assert!(read(&["  "]).is_err());
        // A misspelled --text-only must not quietly send screenshots.
        assert!(read(&["--textonly", "Save"]).is_err());
    }
}
