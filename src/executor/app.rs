use crate::perception::front_app::front_app;
use anyhow::{Context, Result, bail};
use std::{
    process::Command,
    thread,
    time::{Duration, Instant},
};

/// Some apps take several seconds to appear.
const MAX_WAIT: Duration = Duration::from_secs(5);
const CHECK_EVERY: Duration = Duration::from_millis(200);

/// The front app's process number and name.
type FrontApp = Option<(i32, String)>;

/// Opens an app by name, or brings it to the front if it's already open. Then waits until it's in
/// front, so the AI doesn't get asked about the screen as it was before.
pub fn open_app(name: &str) -> Result<()> {
    let before = current_app();

    // The name is a separate argument, not part of a shell command, so it can't run anything else.
    let output = Command::new("/usr/bin/open")
        .args(["-a", name])
        .output()
        .context("Could not run the open command")?;

    if !output.status.success() {
        bail!("there is no app called {name}");
    }

    // If it never appears, carry on anyway: the AI will see that in the next look.
    let started = Instant::now();
    while started.elapsed() < MAX_WAIT && !has_arrived(name, &before, &current_app()) {
        thread::sleep(CHECK_EVERY);
    }

    Ok(())
}

fn current_app() -> FrontApp {
    let app = front_app().ok()?;

    Some((app.pid()?, app.text("AXTitle").unwrap_or_default()))
}

/// An app's name in the menu bar can differ from its full name, such as "Code" for "Visual Studio
/// Code", so a different app coming to the front counts too.
fn has_arrived(name: &str, before: &FrontApp, now: &FrontApp) -> bool {
    let Some((pid, title)) = now else { return false };
    let changed = before.as_ref().is_some_and(|(old, _)| old != pid);

    changed || title.eq_ignore_ascii_case(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_when_the_app_is_in_front() {
        let app = |pid, title: &str| Some((pid, title.to_string()));
        let terminal = app(1, "Terminal");

        assert!(!has_arrived("TextEdit", &terminal, &terminal));
        assert!(!has_arrived("TextEdit", &terminal, &None));
        assert!(has_arrived("TextEdit", &terminal, &app(2, "TextEdit")));
        assert!(has_arrived("Visual Studio Code", &terminal, &app(3, "Code")));
        // It was in front all along.
        assert!(has_arrived("terminal", &terminal, &terminal));
    }

    #[test]
    fn says_when_an_app_does_not_exist() {
        let error = open_app("No Such App 4821").unwrap_err().to_string();

        assert!(error.contains("No Such App 4821"));
    }
}
