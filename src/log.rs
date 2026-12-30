//! Shows what happens in the terminal and keeps a copy of the last run, for working out later what
//! went wrong. The copy stays on this Mac.

use crate::safety::redact::redact;
use anyhow::{Context, Result};
use std::{
    cell::RefCell,
    fs::{self, File},
    io::{ErrorKind, Write},
    path::Path,
};

pub const LOG_FILE: &str = "logs/last-run.txt";

pub struct Log(RefCell<Option<File>>);

impl Log {
    /// Starts a new log, replacing the last one. If it can't be saved, the run goes on without.
    pub fn start(file: &Path) -> Self {
        let open = || -> Result<File> {
            if let Some(folder) = file.parent() {
                fs::create_dir_all(folder)?;
            }
            Ok(File::create(file)?)
        };

        Self(RefCell::new(open().inspect_err(|error| eprintln!("No log: {error}")).ok()))
    }

    /// Prints a line and saves it, with anything that looks like a key hidden in the copy.
    pub fn say(&self, text: impl ToString) {
        let text = text.to_string();
        println!("{text}");
        self.note(&text);
    }

    /// Saves a line without printing it.
    pub fn note(&self, text: &str) {
        if let Some(file) = self.0.borrow_mut().as_mut() {
            // Written straight away, so it's there even after a crash.
            writeln!(file, "{}", redact(text)).ok();
        }
    }
}

pub fn read_last(file: &Path) -> Result<String> {
    match fs::read_to_string(file) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok("Nothing has been run yet.".to_string()),
        result => result.with_context(|| format!("Could not read {}", file.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, process};

    #[test]
    fn keeps_only_the_last_run_and_no_keys() {
        let folder = env::temp_dir().join(format!("rustdive-log-{}", process::id()));
        let file = folder.join("last.txt");
        assert!(read_last(&file).unwrap().contains("Nothing"));

        Log::start(&file).say("first run");
        let log = Log::start(&file);
        log.say("second run");
        log.note("typed gsk_abcDEF1234567890xyz");

        let text = read_last(&file).unwrap();
        assert!(text.contains("second run") && !text.contains("first run"));
        assert!(text.contains("typed") && !text.contains("gsk_abc"));

        fs::remove_dir_all(folder).unwrap();
    }
}
