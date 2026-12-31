//! Turns what's heard into tasks, for as long as the user wants.

use super::{
    ears::Ears,
    wake_word::{Heard, understand, understand_task},
};
use crate::safety::stop::StopButton;
use anyhow::Result;
use std::time::Duration;
use tokio::{sync::mpsc::UnboundedReceiver, time::timeout};

/// After just "Computer", the next sentence needs no wake word if it comes this soon.
const TIME_FOR_TASK: Duration = Duration::from_secs(10);

/// Where sentences come from. The real one is the microphone; tests use a list.
pub trait Listen {
    /// `None` means there will be no more.
    fn next(&mut self) -> impl Future<Output = Option<Result<String>>>;
}

impl Listen for Ears {
    fn next(&mut self) -> impl Future<Output = Option<Result<String>>> {
        Ears::next(self)
    }
}

impl Listen for UnboundedReceiver<Result<String>> {
    fn next(&mut self) -> impl Future<Output = Option<Result<String>>> {
        self.recv()
    }
}

/// Waits for a task. `None` means the user said goodbye. `answer` is called with something to tell
/// them. It never contains their words, because those may not have been meant for us.
pub async fn next_task(ears: &mut impl Listen, answer: impl Fn(&str)) -> Result<Option<String>> {
    let mut called = false;

    loop {
        let sentence = if called {
            match timeout(TIME_FOR_TASK, ears.next()).await {
                Ok(sentence) => sentence,
                Err(_) => {
                    called = false;
                    continue;
                }
            }
        } else {
            ears.next().await
        };
        let Some(sentence) = sentence.transpose()? else {
            return Ok(None);
        };

        let heard = match understand(&sentence) {
            Heard::NotForUs if called => understand_task(&sentence),
            heard => heard,
        };
        match heard {
            Heard::Task(task) => return Ok(Some(task)),
            Heard::Goodbye => return Ok(None),
            Heard::JustTheName => {
                called = true;
                answer("Yes?");
            }
            // Nothing is running, so there's nothing to stop.
            Heard::Stop => called = false,
            Heard::NotForUs => answer("(I heard something, but it didn't start with \"Computer\")"),
        }
    }
}

/// Does some work, and presses the stop button if the user says "Computer, stop" meanwhile.
/// Returns true if they also said goodbye.
pub async fn while_listening<T>(
    ears: &mut impl Listen,
    stop: &StopButton,
    work: impl Future<Output = T>,
) -> (T, bool) {
    let mut goodbye = false;
    let mut can_hear = true;
    tokio::pin!(work);

    loop {
        tokio::select! {
            result = &mut work => return (result, goodbye),
            sentence = ears.next(), if can_hear => match sentence {
                Some(Ok(sentence)) => match understand(&sentence) {
                    Heard::Stop => stop.press(),
                    Heard::Goodbye => {
                        goodbye = true;
                        stop.press();
                    }
                    _ => {}
                },
                // The other ways to stop still work without the microphone.
                Some(Err(_)) | None => can_hear = false,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use tokio::sync::mpsc::unbounded_channel;

    fn hear(sentences: &[&str]) -> UnboundedReceiver<Result<String>> {
        let (send, heard) = unbounded_channel();
        for sentence in sentences {
            send.send(Ok(sentence.to_string())).unwrap();
        }

        heard
    }

    #[tokio::test]
    async fn takes_tasks_until_goodbye() {
        let mut ears = hear(&[
            "Nice weather today.",
            "Computer, open TextEdit.",
            "Computer, stop.",
            "Computer, stop listening.",
            "Computer, open Calculator.",
        ]);

        assert_eq!(next_task(&mut ears, |_| {}).await.unwrap().as_deref(), Some("open TextEdit"));
        assert_eq!(next_task(&mut ears, |_| {}).await.unwrap(), None);
    }

    #[tokio::test]
    async fn the_name_can_come_first_on_its_own() {
        let answers = RefCell::new(Vec::new());
        let mut ears = hear(&["Open Mail.", "Computer?", "Open Notes."]);

        let task = next_task(&mut ears, |answer| answers.borrow_mut().push(answer.to_string())).await.unwrap();

        assert_eq!(task.as_deref(), Some("Open Notes"));
        let answers = answers.into_inner();
        assert!(answers.len() == 2 && answers[1] == "Yes?");
        // Never repeats what somebody else said.
        assert!(!answers[0].contains("Mail"));
    }

    #[tokio::test]
    async fn stop_works_during_a_task() {
        let until_stopped = |stop: StopButton| async move {
            while !stop.is_pressed() {
                tokio::task::yield_now().await;
            }
        };

        let stop = StopButton::default();
        let mut ears = hear(&["Just stop it already", "Computer, open Mail.", "Computer, stop."]);
        let (_, goodbye) = while_listening(&mut ears, &stop, until_stopped(stop.clone())).await;
        assert!(stop.is_pressed() && !goodbye);

        let stop = StopButton::default();
        let mut ears = hear(&["Computer, goodbye."]);
        let (_, goodbye) = while_listening(&mut ears, &stop, until_stopped(stop.clone())).await;
        assert!(stop.is_pressed() && goodbye);
    }

    #[tokio::test]
    async fn a_broken_microphone_does_not_end_the_task() {
        let mut ears = hear(&[]);
        let work = async {
            tokio::task::yield_now().await;
            7
        };

        assert_eq!(while_listening(&mut ears, &StopButton::default(), work).await, (7, false));
    }
}
