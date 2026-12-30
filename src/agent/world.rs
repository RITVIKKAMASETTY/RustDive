use super::{
    action::{Action, Decision},
    decide::decide,
    event::Event,
    observe::Observer,
    task::Mode,
};
use crate::{
    capture::{screenshot::Screenshot, settle::wait_until_still},
    executor::run::run_action,
    inference::{
        error::{GroqError, MAX_WAIT},
        groq::{GroqClient, Patience},
    },
    perception::tree::UiTree,
    safety::{
        confirm::{Answer, ask_user},
        stop::{StopButton, check_emergency_stop, unless_stopped},
    },
};
use anyhow::Result;
use enigo::{Enigo, Settings};
use std::time::Duration;
use tokio::time::sleep;

/// Rather than wait longer than this for the vision model, ask the text model.
const MAX_WAIT_FOR_VISION: Duration = Duration::from_secs(3);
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
    /// Asks the user whether an action is fine.
    fn ask(&mut self, question: &str) -> Result<Answer>;
    fn act(&mut self, action: &Action, shot: &Screenshot, ui: &UiTree) -> Result<()>;
    /// Fails if the user wants everything to stop.
    fn check_stop(&self) -> Result<()>;
    /// Does some work, but gives up on it if the user wants everything to stop.
    async fn unless_stopped<T>(&self, work: impl Future<Output = T>) -> Result<T>;
    async fn pause(&self, time: Duration);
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
            let can_do_without = ui.elements.len() >= ENOUGH_ELEMENTS;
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

/// The user's real Mac.
pub(crate) struct Mac<'a> {
    enigo: Enigo,
    observer: Observer,
    stop: &'a StopButton,
}

impl<'a> Mac<'a> {
    pub fn new(stop: &'a StopButton) -> Result<Self> {
        Ok(Self {
            enigo: Enigo::new(&Settings::default())?,
            observer: Observer::default(),
            stop,
        })
    }
}

impl World for Mac<'_> {
    fn look(&mut self) -> Result<(Screenshot, UiTree)> {
        self.observer.look()
    }

    fn ask(&mut self, question: &str) -> Result<Answer> {
        ask_user(question)
    }

    fn act(&mut self, action: &Action, shot: &Screenshot, ui: &UiTree) -> Result<()> {
        run_action(&mut self.enigo, action, shot, ui)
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

    async fn settle(&self) -> Result<()> {
        self.unless_stopped(wait_until_still()).await?
    }
}
