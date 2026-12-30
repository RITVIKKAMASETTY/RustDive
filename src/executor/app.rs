use anyhow::{Context, Result, bail};
use std::process::Command;

/// Opens an app by name, or brings it to the front if it's already open.
pub fn open_app(name: &str) -> Result<()> {
    // The name is a separate argument, not part of a shell command, so it can't run anything else.
    let output = Command::new("/usr/bin/open")
        .args(["-a", name])
        .output()
        .context("Could not run the open command")?;

    if !output.status.success() {
        bail!("there is no app called {name}");
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_when_an_app_does_not_exist() {
        let error = open_app("No Such App 4821").unwrap_err().to_string();

        assert!(error.contains("No Such App 4821"));
    }
}
