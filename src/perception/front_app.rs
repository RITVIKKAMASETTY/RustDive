use super::ax::AxElement;
use anyhow::{Context, Result};
use xcap::Window;

/// Finds the app that is currently receiving keyboard input.
pub fn front_app() -> Result<AxElement> {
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
