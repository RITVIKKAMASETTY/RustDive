use super::counter::Counts;
use crate::agent::task::Mode;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, OpenOptions},
    io::{ErrorKind, Write},
    path::Path,
};

pub const RESULTS_FILE: &str = "benchmarks/results.jsonl";

/// The result of one run. Only numbers and names, never the text on the screen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Record {
    pub task: String,
    pub mode: Mode,
    pub model: String,
    /// Whether our own check says it was done.
    pub passed: bool,
    /// What our check found wrong. Names the app and the text it looked for, nothing else.
    #[serde(default)]
    pub problem: Option<String>,
    /// Whether the AI said it was done.
    pub claimed: bool,
    /// Without the time spent waiting for the user or for Groq's limits.
    pub seconds: f64,
    /// The part of `seconds` spent waiting for the AI.
    pub ai_seconds: f64,
    pub tokens: u64,
    pub counts: Counts,
}

/// Adds one line to the file. Earlier results stay, even if the program is stopped halfway.
pub fn save(record: &Record, file: &Path) -> Result<()> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }

    let line = serde_json::to_string(record)? + "\n";
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)
        .and_then(|mut file| file.write_all(line.as_bytes()))
        .with_context(|| format!("Could not save to {}", file.display()))
}

/// Reads every result. No file yet just means no results.
pub fn load(file: &Path) -> Result<Vec<Record>> {
    let text = match fs::read_to_string(file) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error).with_context(|| format!("Could not read {}", file.display())),
    };

    text.lines()
        .enumerate()
        .map(|(index, line)| {
            serde_json::from_str(line)
                .with_context(|| format!("Line {} of {} is damaged", index + 1, file.display()))
        })
        .collect()
}

#[cfg(test)]
pub fn example(task: &str, mode: Mode, passed: bool, seconds: f64) -> Record {
    Record {
        task: task.to_string(),
        mode,
        model: "test-model".to_string(),
        passed,
        problem: (!passed).then(|| "TextEdit should be in front, but Safari is".to_string()),
        claimed: true,
        seconds,
        ai_seconds: seconds / 2.0,
        tokens: 1000,
        counts: Counts { steps: 2, ..Counts::default() },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, process};

    #[test]
    fn keeps_earlier_results() {
        let folder = env::temp_dir().join(format!("rustdive-record-{}", process::id()));
        let file = folder.join("results.jsonl");
        assert!(load(&file).unwrap().is_empty());

        let records = [
            example("open-app", Mode::Vision, true, 4.0),
            example("open-app", Mode::TextOnly, false, 9.0),
        ];
        for record in &records {
            save(record, &file).unwrap();
        }

        assert_eq!(load(&file).unwrap(), records);
        fs::remove_dir_all(folder).unwrap();
    }
}
