use std::collections::VecDeque;

/// Enough for a whole task. Forgetting its first steps made the AI do them again.
const MAX_ENTRIES: usize = 15;
const MAX_TASKS: usize = 3;

/// Remembers the most recent steps, so the AI knows what it has already tried.
#[derive(Default)]
pub struct History {
    /// Tasks done before this one, so "now close it" makes sense.
    earlier_tasks: Vec<String>,
    entries: VecDeque<String>,
    total: usize,
}

impl History {
    /// Starts a new task that may refer to earlier ones. Only the last few are kept.
    pub fn after(earlier_tasks: &[String]) -> Self {
        let skip = earlier_tasks.len().saturating_sub(MAX_TASKS);

        Self { earlier_tasks: earlier_tasks[skip..].to_vec(), ..Self::default() }
    }

    pub fn add(&mut self, entry: impl Into<String>) {
        self.total += 1;
        self.entries.push_back(format!("{}. {}", self.total, entry.into()));

        if self.entries.len() > MAX_ENTRIES {
            self.entries.pop_front();
        }
    }

    /// Adds something to the latest step, such as what it did.
    pub fn add_to_last(&mut self, text: &str) {
        if let Some(last) = self.entries.back_mut() {
            last.push_str(text);
        }
    }

    /// The remembered steps as text for the AI, oldest first.
    pub fn to_prompt(&self) -> String {
        let mut lines = Vec::new();
        if !self.earlier_tasks.is_empty() {
            lines.push("Earlier tasks, already over. Only the current goal needs doing:".to_string());
            lines.extend(self.earlier_tasks.iter().map(|task| format!("- {task}")));
            lines.push("For the current goal:".to_string());
        }
        if self.entries.is_empty() {
            lines.push("Nothing yet.".to_string());
        }
        lines.extend(self.entries.iter().cloned());

        lines.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mentions_the_last_few_tasks() {
        let tasks = ["one", "two", "three", "four"].map(str::to_string);
        let prompt = History::after(&tasks).to_prompt();

        assert!(!prompt.contains("one") && prompt.contains("- two") && prompt.contains("- four"));
        assert!(prompt.ends_with("Nothing yet."));
        assert_eq!(History::after(&[]).to_prompt(), "Nothing yet.");
    }

    #[test]
    fn starts_empty_and_lists_steps_in_order() {
        let mut history = History::default();
        assert_eq!(history.to_prompt(), "Nothing yet.");

        history.add("click: done");
        history.add("type: ");
        history.add_to_last("skipped");
        assert_eq!(history.to_prompt(), "1. click: done\n2. type: skipped");
    }

    #[test]
    fn forgets_the_oldest_steps_but_keeps_counting() {
        let mut history = History::default();
        for number in 1..=17 {
            history.add(format!("step {number}"));
        }

        let prompt = history.to_prompt();
        assert_eq!(prompt.lines().count(), 15);
        assert!(prompt.starts_with("3. step 3"));
        assert!(prompt.ends_with("17. step 17"));
    }
}
