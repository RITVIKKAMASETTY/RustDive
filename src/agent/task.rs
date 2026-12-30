use super::{action::Action, decide::decide};
use crate::{
    capture::{
        diff::{Change, compare},
        screenshot::capture_screen,
    },
    executor::run::run_action,
    inference::groq::GroqClient,
    memory::history::History,
    perception::{ocr::ScreenReader, tree::UiTree},
    safety::{
        confirm::{Answer, ask_user},
        stop::{check_emergency_stop, unless_stopped},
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

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mode {
    /// Sends the AI a screenshot and the element list.
    Vision,
    /// Sends only the element list. Screenshots never leave this Mac.
    TextOnly,
}

/// Works on the goal one action at a time: look, decide, check, ask, act, repeat.
pub async fn run_task(groq: &GroqClient, goal: &str, mode: Mode) -> Result<()> {
    let mut enigo = Enigo::new(&Settings::default())?;
    let mut history = History::default();
    let mut reader = ScreenReader::default();
    let mut failures = 0;
    // The screen as it was before the last action, so we can see what that action did.
    let mut before_action = None;

    for step in 1..=MAX_STEPS {
        if failures >= MAX_FAILURES_IN_A_ROW {
            bail!("Stopped after {failures} failures in a row");
        }
        check_emergency_stop(&enigo)?;

        // Look
        // OCR needs the full-size picture, because small text is lost when shrinking.
        let full_size = capture_screen()?;
        let screen_text = reader.read(&full_size).unwrap_or_else(|error| {
            println!("  Could not read the screen's text: {error:#}");
            Vec::new()
        });
        let shot = full_size.shrink(IMAGE_WIDTH);
        if let Some(before) = before_action.take() {
            let effect = describe_change(compare(&before, &shot.image));
            println!("  Effect: {effect}");
            history.add(format!("Effect of that action: {effect}"));
        }
        let mut ui = UiTree::read(shot.mouse_size()).unwrap_or_else(|error| {
            println!("  Could not read the window's elements: {error:#}");
            UiTree::default()
        });
        ui.add_screen_text(screen_text);

        // Decide
        println!("\nStep {step}: thinking... ({} elements)", ui.elements.len());
        let visible = (mode == Mode::Vision).then_some(&shot);
        let steps_so_far = history.to_prompt();
        let thinking = decide(groq, goal, &steps_so_far, visible, &ui);
        let decision = match unless_stopped(&enigo, thinking).await? {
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
        if let Err(error) = check(&action, &ui, mode) {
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

fn check(action: &Action, ui: &UiTree, mode: Mode) -> Result<()> {
    validate(action)?;

    let uses_position = matches!(
        action,
        Action::Click { .. } | Action::DoubleClick { .. } | Action::RightClick { .. }
    );
    if mode == Mode::TextOnly && uses_position {
        bail!("positions cannot be used without a screenshot");
    }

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_only_mode_refuses_guessed_positions() {
        let click = Action::Click { x: 500, y: 500 };

        assert!(check(&click, &UiTree::default(), Mode::Vision).is_ok());
        assert!(check(&click, &UiTree::default(), Mode::TextOnly).is_err());
    }

    #[test]
    fn refuses_elements_that_are_not_in_the_list() {
        let click = Action::ClickElement { id: 1 };

        assert!(check(&click, &UiTree::default(), Mode::Vision).is_err());
    }
}
