use anyhow::{Context, Result, bail};
use std::process::Command;

const MAX_LENGTH: usize = 300;

/// Says the text aloud with the Mac's built-in voice, and waits until it's done.
pub fn speak(text: &str) -> Result<()> {
    let short: String = text.chars().take(MAX_LENGTH).collect();

    // "--" marks the end of options, so text starting with a dash is still just text.
    let status = Command::new("say")
        .args(["--", &short])
        .status()
        .context("Could not start the Mac's voice")?;

    if !status.success() {
        bail!("The Mac's voice failed");
    }

    Ok(())
}
