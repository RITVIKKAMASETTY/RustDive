use rustdive::{
    agent::task::{Mode, Options},
    safety::approval::Asking,
};
use anyhow::{Result, bail};

pub const HELP: &str = "Usage:
  cargo run -- \"Open TextEdit\"      do a task
  cargo run -- --listen             keep listening: say \"Computer, open TextEdit\"
  cargo run -- --voice              say one task out loud
  cargo run -- --check              check that everything is set up
  cargo run -- --bench              measure the agent on every benchmark task
  cargo run -- --bench open-app     measure it on one task
  cargo run -- --report             show the results so far
  cargo run -- --log                show what happened in the last run
  cargo run -- --look               show what the agent sees, without doing anything

Options:
  --dry-run      show the first action the AI would choose, without doing it
  --ask          ask once per task, and again before risky actions
  --ask-every    ask about every action
  --text-only    never send screenshots, only text
  --speak        say the result out loud";

#[derive(Debug, PartialEq)]
pub enum Command {
    Help,
    Look,
    Log,
    Check,
    Run { goal: String, options: Options, speak: bool },
    Voice { options: Options, speak: bool },
    Listen { options: Options },
    DryRun { goal: String, mode: Mode },
    Bench { task: Option<String>, options: Options },
    Report,
}

/// Reads the words typed after the program's name.
pub fn parse(words: impl IntoIterator<Item = String>) -> Result<Command> {
    let mut mode = Mode::Vision;
    let mut asking = Asking::default();
    let mut look = false;
    let mut voice = false;
    let mut listen = false;
    let mut bench = false;
    let mut dry_run = false;
    let mut report = false;
    let mut speak = false;
    let mut goal = Vec::new();

    for word in words {
        match word.as_str() {
            "--help" | "-h" => return Ok(Command::Help),
            "--log" => return Ok(Command::Log),
            "--check" => return Ok(Command::Check),
            "--look" => look = true,
            "--bench" => bench = true,
            "--dry-run" => dry_run = true,
            "--report" => report = true,
            "--listen" => listen = true,
            "--voice" => voice = true,
            "--speak" => speak = true,
            "--ask" => asking = Asking::Once,
            "--ask-every" => asking = Asking::EveryStep,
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
    if report {
        return Ok(Command::Report);
    }

    let options = Options { mode, asking };
    let goal = goal.join(" ").trim().to_string();
    // Never let a dry run turn into a real one because of another option.
    if dry_run && (listen || bench || voice || speak) {
        bail!("--dry-run only works with a typed task");
    }
    if listen {
        if bench || voice || !goal.is_empty() {
            bail!("--listen is used on its own. Say the task instead");
        }
        return Ok(Command::Listen { options });
    }
    if bench {
        if voice || speak {
            bail!("--bench can't be used with --voice or --speak");
        }
        return Ok(Command::Bench { task: (!goal.is_empty()).then_some(goal), options });
    }
    if voice {
        if !goal.is_empty() {
            bail!("Either type the task or use --voice, not both");
        }
        return Ok(Command::Voice { options, speak });
    }
    if goal.is_empty() {
        bail!("Tell me what to do\n\n{HELP}");
    }

    if dry_run {
        return Ok(Command::DryRun { goal, mode });
    }

    Ok(Command::Run { goal, options, speak })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn silent(mode: Mode) -> Options {
        Options { mode, asking: Asking::Never }
    }

    fn read(words: &[&str]) -> Result<Command> {
        parse(words.iter().map(|word| word.to_string()))
    }

    #[test]
    fn reads_a_goal_with_or_without_quotes() {
        let expected = Command::Run { goal: "Open TextEdit".to_string(), options: silent(Mode::Vision), speak: false };

        assert_eq!(read(&["Open TextEdit"]).unwrap(), expected);
        assert_eq!(read(&["Open", "TextEdit"]).unwrap(), expected);
    }

    #[test]
    fn reads_options() {
        assert_eq!(read(&["--look"]).unwrap(), Command::Look);
        assert_eq!(read(&["--log"]).unwrap(), Command::Log);
        assert_eq!(read(&["--check"]).unwrap(), Command::Check);
        assert_eq!(read(&["--help"]).unwrap(), Command::Help);
        assert_eq!(
            read(&["--text-only", "Save"]).unwrap(),
            Command::Run { goal: "Save".to_string(), options: silent(Mode::TextOnly), speak: false }
        );
    }

    #[test]
    fn asks_only_when_told_to() {
        let once = Options { mode: Mode::Vision, asking: Asking::Once };
        assert_eq!(read(&["--listen", "--ask"]).unwrap(), Command::Listen { options: once });

        let expected = Options { mode: Mode::Vision, asking: Asking::EveryStep };

        assert_eq!(read(&["--listen", "--ask-every"]).unwrap(), Command::Listen { options: expected });
    }

    #[test]
    fn reads_voice() {
        assert_eq!(read(&["--voice"]).unwrap(), Command::Voice { options: silent(Mode::Vision), speak: false });
        assert_eq!(
            read(&["--voice", "--text-only"]).unwrap(),
            Command::Voice { options: silent(Mode::TextOnly), speak: false }
        );
        assert_eq!(
            read(&["--voice", "--speak"]).unwrap(),
            Command::Voice { options: silent(Mode::Vision), speak: true }
        );
        assert!(read(&["--voice", "Open TextEdit"]).is_err());
    }

    #[test]
    fn a_dry_run_is_never_a_real_run() {
        let goal = "Save".to_string();
        assert_eq!(read(&["--dry-run", "Save"]).unwrap(), Command::DryRun { goal, mode: Mode::Vision });

        assert!(read(&["--dry-run", "--voice"]).is_err());
        assert!(read(&["--dry-run", "--bench"]).is_err());
        assert!(read(&["--dry-run"]).is_err());
    }

    #[test]
    fn reads_benchmarks() {
        assert_eq!(read(&["--report"]).unwrap(), Command::Report);
        assert_eq!(read(&["--bench"]).unwrap(), Command::Bench { task: None, options: silent(Mode::Vision) });
        assert_eq!(
            read(&["--bench", "--text-only", "open-app"]).unwrap(),
            Command::Bench { task: Some("open-app".to_string()), options: silent(Mode::TextOnly) }
        );
        assert!(read(&["--bench", "--voice"]).is_err());
    }

    #[test]
    fn reads_listen() {
        let listen = |mode| Command::Listen { options: silent(mode) };

        assert_eq!(read(&["--listen"]).unwrap(), listen(Mode::Vision));
        assert_eq!(read(&["--listen", "--text-only"]).unwrap(), listen(Mode::TextOnly));
        assert!(read(&["--listen", "Open Mail"]).is_err());
        assert!(read(&["--listen", "--dry-run"]).is_err());
    }

    #[test]
    fn rejects_mistakes() {
        assert!(read(&[]).is_err());
        assert!(read(&["  "]).is_err());
        // A misspelled --text-only must not quietly send screenshots.
        assert!(read(&["--textonly", "Save"]).is_err());
    }
}
