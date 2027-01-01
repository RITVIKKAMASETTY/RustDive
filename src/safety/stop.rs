use crate::executor::mouse;
use anyhow::{Result, bail};
use enigo::Enigo;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::time::sleep;

const CORNER_SIZE: i32 = 5;
const CHECK_EVERY: Duration = Duration::from_millis(100);

/// Stops the agent from another part of the program. Every clone is the same button.
#[derive(Debug, Clone, Default)]
pub struct StopButton(Arc<AtomicBool>);

impl StopButton {
    pub fn press(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_pressed(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    pub async fn wait_until_pressed(&self) {
        while !self.is_pressed() {
            sleep(CHECK_EVERY).await;
        }
    }
}

/// Fails if the stop button was pressed, or the mouse was pushed into the top-left corner.
pub fn check_emergency_stop(enigo: &Enigo, button: &StopButton) -> Result<()> {
    if button.is_pressed() {
        bail!("Emergency stop");
    }

    let (x, y) = mouse::position(enigo)?;

    if in_stop_corner(x, y) {
        // So that everyone holding the button can tell this was the user's choice.
        button.press();
        bail!("Emergency stop: the mouse is in the top-left corner");
    }

    Ok(())
}

/// Does some work, but gives up on it as soon as the emergency stop is used.
pub async fn unless_stopped<T>(
    enigo: &Enigo,
    button: &StopButton,
    work: impl Future<Output = T>,
) -> Result<T> {
    tokio::select! {
        result = work => Ok(result),
        stop = wait_for_stop(enigo, button) => Err(stop),
    }
}

async fn wait_for_stop(enigo: &Enigo, button: &StopButton) -> anyhow::Error {
    loop {
        if let Err(stop) = check_emergency_stop(enigo, button) {
            return stop;
        }
        sleep(CHECK_EVERY).await;
    }
}

fn in_stop_corner(x: i32, y: i32) -> bool {
    (0..=CORNER_SIZE).contains(&x) && (0..=CORNER_SIZE).contains(&y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pressing_one_clone_presses_them_all() {
        let button = StopButton::default();
        let same_button = button.clone();
        assert!(!same_button.is_pressed());

        button.press();
        assert!(same_button.is_pressed());
        assert!(!StopButton::default().is_pressed());
    }

    #[test]
    fn only_the_corner_stops_the_agent() {
        assert!(in_stop_corner(0, 0));
        assert!(in_stop_corner(5, 5));
        assert!(!in_stop_corner(6, 0));
        assert!(!in_stop_corner(0, 300));
        assert!(!in_stop_corner(720, 450));
    }
}
