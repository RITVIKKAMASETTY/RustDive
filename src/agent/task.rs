use super::{action::Action, decide::decide};
use crate::{
    capture::{
        diff::{Change, compare},
        screenshot::capture_screen,
    },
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
    // The screen as it was before the last action, so we can see what that action did.
    let mut before_action = None;

    for step in 1..=MAX_STEPS {
        if failures >= MAX_FAILURES_IN_A_ROW {
            bail!("Stopped after {failures} failures in a row");
        }
        check_emergency_stop(&enigo)?;

        // Look
        let shot = capture_screen()?.shrink(IMAGE_WIDTH);
        if let Some(before) = before_action.take() {
            let effect = describe_change(compare(&before, &shot.image));
            println!("  Effect: {effect}");
            history.add(format!("Effect of that action: {effect}"));
        }
        let ui = UiTree::read(shot.mouse_size()).unwrap_or_else(|error| {
            println!("  Could not read the window's elements: {error:#}");
            UiTree::default()
        });

        // Decide
        println!("\nStep {step}: thinking... ({} elements)", ui.elements.len());
        let decision = match decide(groq, goal, &history.to_prompt(), &shot, &ui).await {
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
        let description = describe(&action, &ui);
        println!("  Reason: {}\n  Action: {description}", decision.reason);

        // Check
        if let Err(error) = check(&action, &ui) {
            println!("  Rejected: {error}");
            history.add(format!("{description}: rejected, {error}"));
            failures += 1;
            continue;
        }

        if let Action::Done { summary } = &action {
            println!("\nFinished: {summary}");
            return Ok(());
        }

        // Ask
        if !matches!(action, Action::Wait { .. }) {
            match ask_user(&format!("{description}\n\nWhy: {}", decision.reason))? {
                Answer::Allow => {}
                Answer::Skip => {
                    println!("  Skipped");
                    history.add(format!("{description}: the user refused this, try something else"));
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
                history.add(format!("{description}: performed"));
                failures = 0;
                before_action = Some(shot.image);
            }
            Err(error) => {
                println!("  Failed: {error:#}");
                history.add(format!("{description}: failed, {error}"));
                failures += 1;
            }
        }

        // Give the screen time to react before looking again.
        sleep(Duration::from_secs(1)).await;
    }

    bail!("Stopped after {MAX_STEPS} steps without finishing")
}

fn describe_change(change: Change) -> &'static str {
    match change {
        Change::None => "the screen did not change, so it may not have worked",
        Change::Small => "only a very small part of the screen changed",
        Change::Large => "the screen changed",
    }
}

fn check(action: &Action, ui: &UiTree) -> Result<()> {
    validate(action)?;

    if let Action::ClickElement { id } = action {
        ui.get(*id)?;
    }

    Ok(())
}

/// Describes an action using the element's name, since its number means nothing to the user
/// and changes on every step.
fn describe(action: &Action, ui: &UiTree) -> String {
    if let Action::ClickElement { id } = action
        && let Ok(element) = ui.get(*id)
    {
        return format!("click {}", element.info.to_line(*id));
    }

    action.to_string()
}
