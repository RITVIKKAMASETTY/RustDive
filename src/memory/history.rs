use std::collections::VecDeque;

const MAX_ENTRIES: usize = 10;

/// Remembers the most recent steps, so the AI knows what it has already tried.
#[derive(Default)]
pub struct History {
    entries: VecDeque<String>,
    total: usize,
}

impl History {
    pub fn add(&mut self, entry: impl Into<String>) {
        self.total += 1;
        self.entries.push_back(format!("{}. {}", self.total, entry.into()));

        if self.entries.len() > MAX_ENTRIES {
            self.entries.pop_front();
        }
    }

    /// The remembered steps as text for the AI, oldest first.
    pub fn to_prompt(&self) -> String {
        if self.entries.is_empty() {
            return "Nothing yet.".to_string();
        }

        self.entries.iter().cloned().collect::<Vec<_>>().join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_empty_and_lists_steps_in_order() {
        let mut history = History::default();
        assert_eq!(history.to_prompt(), "Nothing yet.");

        history.add("click: done");
        history.add("type: skipped");
        assert_eq!(history.to_prompt(), "1. click: done\n2. type: skipped");
    }

    #[test]
    fn forgets_the_oldest_steps_but_keeps_counting() {
        let mut history = History::default();
        for number in 1..=12 {
            history.add(format!("step {number}"));
        }

        let prompt = history.to_prompt();
        assert_eq!(prompt.lines().count(), 10);
        assert!(prompt.starts_with("3. step 3"));
        assert!(prompt.ends_with("12. step 12"));
    }
}
