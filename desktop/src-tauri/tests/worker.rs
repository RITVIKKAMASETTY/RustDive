//! Checks the separate agent process without letting it see or touch anything.

use std::{
    io::Write,
    process::{Command, Stdio},
};

#[test]
fn a_bad_job_is_reported_instead_of_crashing() {
    let mut worker = Command::new(env!("CARGO_BIN_EXE_rustdive-desktop"))
        .arg("--worker")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();

    worker.stdin.take().unwrap().write_all(b"not a job\n").unwrap();

    let output = worker.wait_with_output().unwrap();
    let text = String::from_utf8(output.stdout).unwrap();

    assert!(output.status.success());
    assert_eq!(text.lines().count(), 1);
    assert!(text.starts_with(r#"{"type":"failed""#), "{text}");
}
