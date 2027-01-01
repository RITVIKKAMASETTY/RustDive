use super::{
    action::{Action, Decision},
    decide::decide,
    event::Event,
    observe::Observer,
    task::Mode,
};
use crate::{
    capture::{screenshot::Screenshot, settle::{wait_for_change, wait_until_still}},
    executor::{mouse, run::run_action},
    inference::{
        error::{GroqError, MAX_WAIT},
        groq::{GroqClient, Patience},
    },
    perception::{ax::AxElement, front_app::front_app, tree::UiTree},
    safety::{
        confirm::{self, Answer, Question},
        stop::{StopButton, check_emergency_stop, unless_stopped},
    },
};
use anyhow::{Result, bail};
use enigo::{Enigo, Settings};
use std::time::{Duration, Instant};
use tokio::time::sleep;

/// Rather than wait longer than this for the vision model, ask the text model.
const MAX_WAIT_FOR_VISION: Duration = Duration::from_secs(3);
/// How long the app may take to come back after a pop-up closes.
const MAX_RETURN: Duration = Duration::from_secs(2);
/// How far, in points, the mouse can drift before it counts as the user moving it.
const MAX_BUMP: u32 = 30;
/// With fewer elements than this, only the picture says what's on the screen.
const ENOUGH_ELEMENTS: usize = 10;

/// Chooses the next action. The real one is an AI model; tests use a fixed list.
pub(crate) trait Brain {
    /// Also returns the mode really used, because positions can't be trusted without a picture.
    async fn decide(
        &self,
        goal: &str,
        history: &str,
        shot: &Screenshot,
        ui: &UiTree,
        mode: Mode,
        report: &dyn Fn(Event),
    ) -> Result<(Decision, Mode)>;
}

/// Everything outside the agent: the screen, the mouse and keyboard, and the user.
/// Tests use a pretend one, so nothing on the Mac is touched.
pub(crate) trait World {
    fn look(&mut self) -> Result<(Screenshot, UiTree)>;
    /// Asks the user whether an action or the whole task is fine.
    async fn ask(&mut self, question: &Question) -> Result<Answer>;
    fn act(&mut self, action: &Action, shot: &Screenshot, ui: &UiTree) -> Result<()>;
    /// Whether the mouse isn't where we left it, so the user is probably using the Mac.
    fn user_moved_mouse(&self) -> bool;
    /// Fails if the user wants everything to stop.
    fn check_stop(&self) -> Result<()>;
    /// Does some work, but gives up on it if the user wants everything to stop.
    async fn unless_stopped<T>(&self, work: impl Future<Output = T>) -> Result<T>;
    async fn pause(&self, time: Duration);
    /// Waits for the app the AI was looking at to be in front again, now that the pop-up is gone.
    /// Fails if it's another app, because typing or clicking there could do anything.
    async fn return_to(&self, ui: &UiTree) -> Result<()>;
    /// Waits until something happens in the window, but no longer than this.
    async fn wait(&self, max_wait: Duration, ui: &UiTree) -> Result<()>;
    /// Waits until the screen has reacted to an action.
    async fn settle(&self) -> Result<()>;
}

impl Brain for GroqClient {
    async fn decide(
        &self,
        goal: &str,
        history: &str,
        shot: &Screenshot,
        ui: &UiTree,
        mode: Mode,
        report: &dyn Fn(Event),
    ) -> Result<(Decision, Mode)> {
        let on_wait = |seconds| report(Event::Waiting { seconds });
        let patient = Patience { max_wait: MAX_WAIT, on_wait: &on_wait };
        let hurried = Patience { max_wait: MAX_WAIT_FOR_VISION, on_wait: &on_wait };

        if mode == Mode::Vision {
            let can_do_without = ui.count_in_window() >= ENOUGH_ELEMENTS;
            let patience = if can_do_without { hurried } else { patient };

            match decide(self, goal, history, Some(shot), ui, patience).await {
                Ok(decision) => return Ok((decision, Mode::Vision)),
                // Each model has its own limits, so the text model may still be free.
                Err(error) if can_do_without && is_limit(&error) => report(Event::WithoutPicture),
                Err(error) => return Err(error),
            }
        }

        let decision = decide(self, goal, history, None, ui, patient).await?;

        Ok((decision, Mode::TextOnly))
    }
}

fn is_limit(error: &anyhow::Error) -> bool {
    matches!(error.downcast_ref(), Some(GroqError::Busy(_) | GroqError::DailyLimit(_)))
}

/// Ignores small bumps of the desk.
fn is_far(before: (i32, i32), now: (i32, i32)) -> bool {
    before.0.abs_diff(now.0).max(before.1.abs_diff(now.1)) > MAX_BUMP
}

/// The user's real Mac.
pub(crate) struct Mac<'a> {
    enigo: Enigo,
    observer: Observer,
    stop: &'a StopButton,
    mouse_was_at: Option<(i32, i32)>,
    /// A pop-up has just closed, and macOS doesn't always go back to the right app.
    just_asked: bool,
}

impl<'a> Mac<'a> {
    pub fn new(stop: &'a StopButton) -> Result<Self> {
        Ok(Self {
            enigo: Enigo::new(&Settings::default())?,
            observer: Observer::default(),
            stop,
            mouse_was_at: None,
            just_asked: false,
        })
    }
}

impl World for Mac<'_> {
    fn look(&mut self) -> Result<(Screenshot, UiTree)> {
        self.just_asked = false;
        self.observer.look()
    }

    async fn ask(&mut self, question: &Question) -> Result<Answer> {
        let answer = self.unless_stopped(confirm::ask(question)).await?;
        // They needed the mouse to answer.
        self.mouse_was_at = mouse::position(&self.enigo).ok();
        self.just_asked = true;

        answer
    }

    fn act(&mut self, action: &Action, shot: &Screenshot, ui: &UiTree) -> Result<()> {
        self.just_asked = false;
        let result = run_action(&mut self.enigo, action, shot, ui);
        self.mouse_was_at = mouse::position(&self.enigo).ok();

        result
    }

    fn user_moved_mouse(&self) -> bool {
        match (self.mouse_was_at, mouse::position(&self.enigo)) {
            (Some(before), Ok(now)) => is_far(before, now),
            _ => false,
        }
    }

    fn check_stop(&self) -> Result<()> {
        check_emergency_stop(&self.enigo, self.stop)
    }

    async fn unless_stopped<T>(&self, work: impl Future<Output = T>) -> Result<T> {
        unless_stopped(&self.enigo, self.stop, work).await
    }

    async fn pause(&self, time: Duration) {
        sleep(time).await;
    }

    async fn return_to(&self, ui: &UiTree) -> Result<()> {
        // If we never knew which app it was, there's nothing to compare.
        let Some(pid) = ui.pid else { return Ok(()) };
        let started = Instant::now();

        loop {
            let front = front_app()?;
            if front.pid() == Some(pid) {
                return Ok(());
            }
            // Only after our own pop-up. Otherwise the user chose to switch, so leave them alone.
            if self.just_asked {
                AxElement::app(pid).set_flag("AXFrontmost", true);
            }
            if started.elapsed() > MAX_RETURN {
                let name = front.text("AXTitle").unwrap_or_default();
                bail!("{name} is in front now instead of {}", ui.app);
            }
            sleep(Duration::from_millis(100)).await;
        }
    }

    async fn wait(&self, max_wait: Duration, ui: &UiTree) -> Result<()> {
        self.unless_stopped(wait_for_change(ui.window, max_wait)).await?
    }

    async fn settle(&self) -> Result<()> {
        self.unless_stopped(wait_until_still()).await?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bump_is_not_the_user_taking_over() {
        assert!(!is_far((100, 100), (110, 95)));
        assert!(is_far((100, 100), (100, 200)) && is_far((100, 100), (0, 100)));
    }
}
