use super::{
    check::find_problem,
    counter::{Counter, Counts},
    record::Record,
    task::Task,
};
use crate::{
    agent::{
        event::{Event, Outcome},
        task::{Mode, is_final, run_task},
    },
    inference::groq::GroqClient,
    safety::stop::StopButton,
};
use anyhow::{Context, Error, Result};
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
    let counter = counter.into_inner();
    let claimed = match result {
        Ok(Outcome::StoppedByUser) => return Ok(None),
        Err(_) if stop.is_pressed() => return Ok(None),
        Ok(Outcome::Finished(_)) => true,
        Err(error) if is_not_its_fault(&error, &counter.counts) => {
            return Err(error).context("This says nothing about the agent, so it wasn't saved");
        }
        // Giving up is a result too: the task wasn't done.
        Err(error) => {
            report(&Event::Problem(format!("Gave up: {error:#}")));
            false
        }
    };

    let problem = find_problem(&task.check);
    let usage = groq.usage().since(&usage_before);

    Ok(Some(Record {
        task: task.name.clone(),
        mode,
        model: groq.model(mode == Mode::Vision).to_string(),
        passed: problem.is_none(),
        problem,
        claimed,
        seconds: total.saturating_sub(counter.waited).as_secs_f64(),
        ai_seconds: usage.time.as_secs_f64(),
        tokens: usage.tokens(),
        counts: counter.counts,
    }))
}

/// A wrong key, a used-up day, no internet or a missing permission would stop any agent.
fn is_not_its_fault(error: &Error, counts: &Counts) -> bool {
    is_final(error) || counts.problems == counts.steps
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inference::error::GroqError;
    use anyhow::anyhow;

    #[test]
    fn only_the_agents_own_failures_count() {
        let counts = |steps, problems| Counts { steps, problems, ..Counts::default() };

        assert!(is_not_its_fault(&GroqError::DailyLimit(None).into(), &counts(4, 0)));
        assert!(is_not_its_fault(&anyhow!("No permission"), &counts(0, 0)));
        assert!(is_not_its_fault(&anyhow!("No internet"), &counts(3, 3)));
        assert!(!is_not_its_fault(&anyhow!("Stopped after 15 steps"), &counts(15, 0)));
    }
}
