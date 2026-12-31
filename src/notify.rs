use anyhow::{Context, Result, bail};
use std::process::Command;

/// Shows a macOS notification, because the terminal is often hidden behind the app being used.
pub fn notify(text: &str) -> Result<()> {
    let output = command(text).output().context("Could not show a notification")?;

    if !output.status.success() {
        bail!("Could not show a notification");
    }

    Ok(())
}

/// The text is a separate argument, not part of the script, so it can't run as code.
fn command(text: &str) -> Command {
    let mut command = Command::new("/usr/bin/osascript");
    command.args([
        "-e",
        "on run argv",
        "-e",
        r#"display notification (item 1 of argv) with title "RustDive""#,
        "-e",
        "end run",
        "--",
        text,
    ]);

    command
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_never_part_of_the_script() {
        let tricky = r#"" & (do shell script "ls") & ""#;
        let command = command(tricky);
        let words: Vec<_> = command.get_args().collect();

        assert_eq!(words.iter().filter(|word| **word == tricky).count(), 1);
        assert_eq!(words[words.len() - 2], "--");
    }
}
