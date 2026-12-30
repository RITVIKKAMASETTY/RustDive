use super::{action::Action, decide::decide};
use crate::{
    capture::screenshot::capture_screen,
    executor::run::run_action,
    inference::groq::GroqClient,
    memory::history::History,
    perception::tree::UiTree,
    safety::{
        confirm::{Answer, ask_user},
        stop::check_emergency_stop,
        validate::validate,
    },
};
use anyhow::{Result, bail};
use enigo::{Enigo, Settings};
use std::time::Duration;
use tokio::time::sleep;

const MAX_STEPS: u32 = 15;
const MAX_FAILURES_IN_A_ROW: u32 = 3;
const IMAGE_WIDTH: u32 = 1280;

/// Works on the goal one action at a time: look, decide, check, ask, act, repeat.
pub async fn run_task(groq: &GroqClient, goal: &str) -> Result<()> {
    let mut enigo = Enigo::new(&Settings::default())?;
    let mut history = History::default();
    let mut failures = 0;

    for step in 1..=MAX_STEPS {
        if failures >= MAX_FAILURES_IN_A_ROW {
            bail!("Stopped after {failures} failures in a row");
        }
        check_emergency_stop(&enigo)?;

        // Look
        let shot = capture_screen()?.shrink(IMAGE_WIDTH);
        let ui = UiTree::default();

        // Decide
        println!("\nStep {step}: thinking...");
        let decision = match decide(groq, goal, &history.to_prompt(), &shot).await {
            Ok(decision) => decision,
            Err(error) => {
                println!("  Problem: {error:#}");
                history.add("Your last reply could not be used. Reply with one valid JSON action.");
                failures += 1;
                sleep(Duration::from_secs(2)).await;
                continue;
            }
        };
        let action = decision.action;
        println!("  Reason: {}\n  Action: {action}", decision.reason);

        // Check
        if let Err(error) = validate(&action) {
            println!("  Rejected: {error}");
            history.add(format!("{action}: rejected, {error}"));
            failures += 1;
            continue;
        }

        if let Action::Done { summary } = &action {
            println!("\nFinished: {summary}");
            return Ok(());
        }

        // Ask
        if !matches!(action, Action::Wait { .. }) {
            match ask_user(&format!("{action}\n\nWhy: {}", decision.reason))? {
                Answer::Allow => {}
                Answer::Skip => {
                    println!("  Skipped");
                    history.add(format!("{action}: the user refused this, try something else"));
                    continue;
                }
                Answer::Stop => {
                    println!("\nStopped by you");
                    return Ok(());
                }
            }

            // Let the dialog close and the app underneath get its focus back.
            sleep(Duration::from_millis(500)).await;
        }
        check_emergency_stop(&enigo)?;

        // Act
        match run_action(&mut enigo, &action, &shot, &ui) {
            Ok(()) => {
                history.add(format!("{action}: performed"));
                failures = 0;
            }
            Err(error) => {
                println!("  Failed: {error:#}");
                history.add(format!("{action}: failed, {error}"));
                failures += 1;
            }
        }

        // Give the screen time to react before looking again.
        sleep(Duration::from_secs(1)).await;
    }

    bail!("Stopped after {MAX_STEPS} steps without finishing")
}
