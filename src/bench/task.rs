use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::{collections::HashSet, process::Command, time::SystemTime};

/// The list is built into the program, so results are always from the tasks it was made with.
const TASKS: &str = include_str!("../../benchmarks/tasks.json");

/// Something for the agent to do, and how to tell if it really did it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Task {
    pub name: String,
    /// What the user must do first, so that every run starts the same way.
    pub prepare: String,
    /// Apps that must not be running at the start.
    #[serde(default)]
    pub closed: Vec<String>,
    pub goal: String,
    pub check: Check,
}

/// What must be true at the end.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Check {
    /// The app that must be in front.
    pub app: String,
    /// Text that must be somewhere in its window.
    pub shows: Option<String>,
}

impl Task {
    /// The apps that should have been quit but are still running.
    pub fn still_open(&self) -> Result<Vec<&str>> {
        let mut open = Vec::new();
        for app in &self.closed {
            if is_running(app)? {
                open.push(app.as_str());
            }
        }

        Ok(open)
    }

    /// Swaps `{code}` for a number, so text left over from an earlier run can't pass the check.
    pub fn with_code(mut self, code: u32) -> Self {
        let fill = |text: &str| text.replace("{code}", &code.to_string());

        self.goal = fill(&self.goal);
        self.check.shows = self.check.shows.as_deref().map(fill);

        self
    }
}

fn is_running(app: &str) -> Result<bool> {
    // `-x` means the whole name must match.
    let result = Command::new("/usr/bin/pgrep").args(["-x", app]).output()?;

    Ok(result.status.success())
}

/// Four digits that differ from run to run. They only need to be different, not secret.
pub fn new_code() -> u32 {
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();

    1000 + (now.as_millis() % 9000) as u32
}

/// Returns every task, or only the one called `name`.
pub fn load_tasks(name: Option<&str>) -> Result<Vec<Task>> {
    let tasks: Vec<Task> = serde_json::from_str(TASKS).context("benchmarks/tasks.json is wrong")?;

    let mut names = HashSet::new();
    if let Some(task) = tasks.iter().find(|task| !names.insert(&task.name)) {
        bail!("Two tasks are called {}", task.name);
    }

    let Some(name) = name else {
        return Ok(tasks);
    };
    let known: Vec<_> = tasks.iter().map(|task| task.name.clone()).collect();

    match tasks.into_iter().find(|task| task.name == name) {
        Some(task) => Ok(vec![task]),
        None => bail!("There is no task called {name}. Choose from: {}", known.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_task_list_is_usable() {
        for task in load_tasks(None).unwrap() {
            let task = task.with_code(1234);

            assert!(!task.goal.is_empty() && !task.prepare.is_empty());
            assert!(!task.goal.contains('{'), "{} has an unfilled gap", task.name);
        }
    }

    #[test]
    fn finds_one_task_by_name() {
        assert_eq!(load_tasks(Some("open-app")).unwrap().len(), 1);

        let error = load_tasks(Some("fly")).unwrap_err().to_string();
        assert!(error.contains("open-app"), "should list the real names: {error}");
    }

    #[test]
    fn notices_apps_that_are_still_open() {
        // Finder is always running on a Mac.
        assert!(is_running("Finder").unwrap());
        assert!(!is_running("No Such App 4821").unwrap());
    }

    #[test]
    fn the_goal_and_check_get_the_same_code() {
        let task = load_tasks(Some("type-text")).unwrap().remove(0).with_code(4821);

        assert!(task.goal.ends_with("benchmark 4821"));
        assert_eq!(task.check.shows.as_deref(), Some("benchmark 4821"));
        assert!((1000..10_000).contains(&new_code()));
    }
}
