use super::{ax::AxElement, front_app::front_app};
use anyhow::{Context, Result};
use std::collections::HashSet;

/// Settings that make an app share its elements: the first is for Electron apps, such as VS Code,
/// and the second for Chrome and similar browsers.
const SETTINGS: [&str; 2] = ["AXManualAccessibility", "AXEnhancedUserInterface"];

/// Apps built on web technology keep their buttons and text hidden from Accessibility until asked,
/// to save work. This asks them, and puts the setting back when it goes away.
#[derive(Default)]
pub struct Waker {
    tried: HashSet<i32>,
    changed: Vec<(AxElement, &'static str)>,
}

impl Waker {
    /// Asks the front app to share its elements. Returns true if it agreed just now, so it's worth
    /// reading them again. Each app is only asked once.
    pub fn wake_front_app(&mut self) -> Result<bool> {
        let app = front_app()?;
        let pid = app.pid().context("The front app has closed")?;
        if !self.tried.insert(pid) {
            return Ok(false);
        }

        for name in SETTINGS {
            // If it's already on, something else needs it, so it isn't ours to turn off later.
            if app.flag(name) == Some(true) {
                continue;
            }

            // Chrome reports an error although it worked, and Electron always reads as off, so
            // either sign of success counts.
            let accepted = app.set_flag(name, true);
            if accepted || app.flag(name) == Some(true) {
                self.changed.push((app, name));
                return Ok(true);
            }
        }

        Ok(false)
    }
}

/// Rust calls this by itself when the agent has finished, even if it finished with an error.
impl Drop for Waker {
    fn drop(&mut self) {
        for (app, name) in &self.changed {
            app.set_flag(name, false);
        }
    }
}
