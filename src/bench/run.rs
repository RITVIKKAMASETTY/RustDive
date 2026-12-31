use super::{
    check::find_problem,
    counter::{Counter, Counts},
    record::Record,
    task::{Check, Task},
};
use crate::{
    agent::{
        event::{Event, Outcome},
        task::{Mode, Options, is_final, run_loop},
        world::{Brain, Mac, World},
    },
    inference::groq::GroqClient,
    memory::history::History,
    safety::stop::StopButton,
};
use anyhow::{Context, Error, Result};
use std::{cell::RefCell, time::Instant};

/// Lets the agent do one task, then checks the result. Returns `None` if the user stopped it,
/// because that says nothing about how good the agent is.
pub async fn run_once(
    groq: &GroqClient,
    task: &Task,
    options: Options,
    stop: &StopButton,
    report: impl Fn(&Event),
) -> Result<Option<Record>> {
    let usage_before = groq.usage();
    let mut mac = Mac::new(stop)?;
    let result = measure(groq, &mut mac, task, options, report, find_problem).await;

    // However it ended, a pressed button means it was the user's choice.
    if stop.is_pressed() {
        return Ok(None);
    }
    let Some(mut record) = result? else {
        return Ok(None);
    };

    let usage = groq.usage().since(&usage_before);
    record.model = groq.model(options.mode == Mode::Vision).to_string();
    record.ai_seconds = usage.time.as_secs_f64();
    record.tokens = usage.tokens();

    Ok(Some(record))
}

/// Does the run itself, without knowing which AI it uses or whether the Mac is real.
async fn measure(
    brain: &impl Brain,
    world: &mut impl World,
    task: &Task,
    options: Options,
    report: impl Fn(&Event),
    find_problem: impl FnOnce(&Check) -> Option<String>,
) -> Result<Option<Record>> {
    // `run_loop` only lends out its events, so the counter needs a RefCell to be changed from there.
    let counter = RefCell::new(Counter::default());
    let started = Instant::now();

    let result = run_loop(brain, world, &task.goal, options, History::default(), |event| {
        counter.borrow_mut().add(&event, Instant::now());
        report(&event);
    })
    .await;

    let total = started.elapsed();
    let counter = counter.into_inner();
    let claimed = match result {
        Ok(Outcome::StoppedByUser) => return Ok(None),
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

    Ok(Some(Record {
        task: task.name.clone(),
        mode: options.mode,
        model: String::new(),
        passed: problem.is_none(),
        problem,
        claimed,
        seconds: total.saturating_sub(counter.waited).as_secs_f64(),
        ai_seconds: 0.0,
        tokens: 0,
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
    use crate::{
        agent::loop_tests::{PretendMac, Script},
        bench::task::load_tasks,
        inference::error::GroqError,
        safety::{approval::Asking, confirm::Answer},
    };
    use anyhow::anyhow;

    #[test]
    fn only_the_agents_own_failures_count() {
        let counts = |steps, problems| Counts { steps, problems, ..Counts::default() };

        assert!(is_not_its_fault(&GroqError::DailyLimit(None).into(), &counts(4, 0)));
        assert!(is_not_its_fault(&anyhow!("No permission"), &counts(0, 0)));
        assert!(is_not_its_fault(&anyhow!("No internet"), &counts(3, 3)));
        assert!(!is_not_its_fault(&anyhow!("Stopped after 15 steps"), &counts(15, 0)));
    }

    const OPEN: &str = r#"{"type": "open_app", "name": "TextEdit"}"#;
    const OPTIONS: Options = Options { mode: Mode::Vision, asking: Asking::Once };
    const DONE: &str = r#"{"type": "done", "summary": "It's open"}"#;

    async fn try_out(
        brain: &Script,
        answer: fn() -> Answer,
        problem: Option<&str>,
    ) -> Result<Option<Record>> {
        let task = load_tasks(Some("open-app")).unwrap().remove(0);
        let mut mac = PretendMac::new(answer);

        measure(brain, &mut mac, &task, OPTIONS, |_| {}, |_| problem.map(str::to_string)).await
    }

    #[tokio::test]
    async fn records_a_whole_run() {
        let script = Script::new(&[OPEN, DONE]);
        let record = try_out(&script, || Answer::Allow, None).await.unwrap().unwrap();

        assert!(record.passed && record.claimed);
        assert_eq!((&*record.task, record.counts.steps), ("open-app", 2));
    }

    #[tokio::test]
    async fn a_false_claim_does_not_pass() {
        let script = Script::new(&[DONE]);
        let record = try_out(&script, || Answer::Allow, Some("Safari is")).await.unwrap().unwrap();

        assert!(!record.passed && record.claimed);
        assert_eq!(record.problem.as_deref(), Some("Safari is"));
    }

    #[tokio::test]
    async fn records_nothing_when_it_means_nothing() {
        let stopped = try_out(&Script::new(&[OPEN]), || Answer::Stop, None).await;
        assert!(stopped.unwrap().is_none());

        let mut no_key = Script::new(&[]);
        no_key.broken = Some(GroqError::BadKey);
        assert!(try_out(&no_key, || Answer::Allow, None).await.is_err());
    }
}
