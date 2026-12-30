use super::{check::is_done, counter::Counter, record::Record, task::Task};
use crate::{
    agent::{
        event::{Event, Outcome},
        task::{Mode, run_task},
    },
    inference::groq::GroqClient,
    safety::stop::StopButton,
};
use anyhow::Result;
use std::{cell::RefCell, time::Instant};

/// Lets the agent do one task, then checks the result. Returns `None` if the user stopped it,
/// because that says nothing about how good the agent is.
pub async fn run_once(
    groq: &GroqClient,
    task: &Task,
    mode: Mode,
    stop: &StopButton,
    report: impl Fn(&Event),
) -> Result<Option<Record>> {
    // `run_task` only lends out its events, so the counter needs a RefCell to be changed from there.
    let counter = RefCell::new(Counter::default());
    let usage_before = groq.usage();
    let started = Instant::now();

    let result = run_task(groq, &task.goal, mode, stop, |event| {
        counter.borrow_mut().add(&event, Instant::now());
        report(&event);
    })
    .await;

    let total = started.elapsed();
    let claimed = match result {
        Ok(Outcome::StoppedByUser) => return Ok(None),
        Err(_) if stop.is_pressed() => return Ok(None),
        Ok(Outcome::Finished(_)) => true,
        // Giving up is a result too: the task wasn't done.
        Err(error) => {
            println!("  Gave up: {error:#}");
            false
        }
    };

    let counter = counter.into_inner();
    let usage = groq.usage().since(&usage_before);

    Ok(Some(Record {
        task: task.name.clone(),
        mode,
        model: groq.model(mode == Mode::Vision).to_string(),
        passed: is_done(&task.check)?,
        claimed,
        seconds: total.saturating_sub(counter.waited).as_secs_f64(),
        ai_seconds: usage.time.as_secs_f64(),
        tokens: usage.tokens(),
        counts: counter.counts,
    }))
}
