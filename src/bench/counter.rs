use crate::agent::event::Event;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

/// What happened during one run, in numbers.
#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Counts {
    pub steps: u32,
    /// Actions the user refused.
    pub skipped: u32,
    /// Actions outside the limits, so never done.
    pub rejected: u32,
    /// Actions that were tried but didn't work.
    pub failed: u32,
    /// Times the AI couldn't be reached or made no sense.
    pub problems: u32,
    /// Steps in vision mode that had to do without the picture.
    #[serde(default)]
    pub blind: u32,
}

/// Counts events as they happen, and how long was spent waiting for the user or for Groq's limits.
#[derive(Default)]
pub struct Counter {
    pub counts: Counts,
    pub waited: Duration,
    asked_at: Option<Instant>,
}

impl Counter {
    /// `now` is passed in so that tests don't have to wait.
    pub fn add(&mut self, event: &Event, now: Instant) {
        match event {
            Event::Thinking { .. } => self.counts.steps += 1,
            Event::Rejected(_) => self.counts.rejected += 1,
            Event::Failed(_) => self.counts.failed += 1,
            Event::Problem(_) => self.counts.problems += 1,
            // Groq's limits depend on the user's plan, not on the agent.
            Event::Waiting { seconds } => self.waited += Duration::from_secs(*seconds),
            Event::Asking => self.asked_at = Some(now),
            Event::Allowed => self.stop_waiting(now),
            Event::Skipped => {
                self.counts.skipped += 1;
                self.stop_waiting(now);
            }
            Event::WithoutPicture => self.counts.blind += 1,
            Event::Decided { .. } | Event::Effect(_) => {}
        }
    }

    fn stop_waiting(&mut self, now: Instant) {
        if let Some(asked_at) = self.asked_at.take() {
            self.waited += now - asked_at;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_events_and_the_time_spent_waiting() {
        let start = Instant::now();
        let mut counter = Counter::default();

        for (second, event) in [
            (0, Event::Thinking { step: 1, elements: 9 }),
            (0, Event::Waiting { seconds: 1 }),
            (2, Event::Asking),
            (5, Event::Allowed),
            (6, Event::Failed("moved".to_string())),
            (7, Event::Thinking { step: 2, elements: 9 }),
            (8, Event::Asking),
            (12, Event::Skipped),
        ] {
            counter.add(&event, start + Duration::from_secs(second));
        }

        assert_eq!(counter.counts, Counts { steps: 2, skipped: 1, failed: 1, ..Counts::default() });
        assert_eq!(counter.waited, Duration::from_secs(1 + 3 + 4));
    }
}
