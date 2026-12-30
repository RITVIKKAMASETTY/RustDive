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
    inference::groq::GroqClient,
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

/// Chooses the next action. The real one is an AI model; tests use a fixed list.
pub(crate) trait Brain {
    async fn decide(
        &self,
        goal: &str,
        history: &str,
        shot: &Screenshot,
        ui: &UiTree,
        mode: Mode,
        report: &dyn Fn(Event),
    ) -> Result<Decision>;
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
    ) -> Result<Decision> {
        let visible = (mode == Mode::Vision).then_some(shot);

        decide(self, goal, history, visible, ui, &|seconds| report(Event::Waiting { seconds })).await
    }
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
