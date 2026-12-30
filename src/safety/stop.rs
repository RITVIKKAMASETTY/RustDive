use crate::executor::mouse;
use anyhow::{Result, bail};
use enigo::Enigo;
use std::time::Duration;
use tokio::time::sleep;

const CORNER_SIZE: i32 = 5;
const CHECK_EVERY: Duration = Duration::from_millis(100);

/// Emergency stop: fails if the user has pushed the mouse into the top-left corner.
pub fn check_emergency_stop(enigo: &Enigo) -> Result<()> {
    let (x, y) = mouse::position(enigo)?;

    if in_stop_corner(x, y) {
        bail!("Emergency stop: the mouse is in the top-left corner");
    }

    Ok(())
}

/// Does some work, but gives up on it as soon as the emergency stop is used.
pub async fn unless_stopped<T>(enigo: &Enigo, work: impl Future<Output = T>) -> Result<T> {
    tokio::select! {
        result = work => Ok(result),
        stop = wait_for_stop(enigo) => Err(stop),
    }
}

async fn wait_for_stop(enigo: &Enigo) -> anyhow::Error {
    loop {
        if let Err(stop) = check_emergency_stop(enigo) {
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
    fn only_the_corner_stops_the_agent() {
        assert!(in_stop_corner(0, 0));
        assert!(in_stop_corner(5, 5));
        assert!(!in_stop_corner(6, 0));
        assert!(!in_stop_corner(0, 300));
        assert!(!in_stop_corner(720, 450));
    }
}
