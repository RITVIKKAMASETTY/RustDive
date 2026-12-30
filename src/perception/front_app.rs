use super::ax::AxElement;
use anyhow::{Context, Result};
use std::{thread, time::Duration};
use xcap::Window;

/// Sliding to or from a full-screen app takes about a second.
const TRIES: u32 = 11;
const BETWEEN_TRIES: Duration = Duration::from_millis(200);

/// Finds the app that is currently receiving keyboard input.
///
/// While switching apps there is a moment when none is in front, so this tries a few times.
pub fn front_app() -> Result<AxElement> {
    for _ in 1..TRIES {
        if let Ok(app) = find_front_app() {
            return Ok(app);
        }
        thread::sleep(BETWEEN_TRIES);
    }

    find_front_app()
}

fn find_front_app() -> Result<AxElement> {
    if let Some(app) = AxElement::whole_system().element("AXFocusedApplication") {
        return Ok(app);
    }

    // Some apps don't answer the question above, so ask each app with a window instead.
    let mut pids: Vec<i32> = Window::all()?
        .iter()
        .filter_map(|window| window.pid().ok()?.try_into().ok())
        .collect();
    pids.sort_unstable();
    pids.dedup();

    pids.into_iter()
        .map(AxElement::app)
        .find(|app| app.flag("AXFrontmost") == Some(true))
        .context("Could not find the front app")
}
