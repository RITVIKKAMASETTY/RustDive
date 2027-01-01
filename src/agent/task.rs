use super::{
    action::Action,
    doubts::Doubts,
    effect::{View, describe_effect},
    event::{Event, Outcome},
    observe::Observer,
    world::{Brain, Mac, World},
};
use crate::{
    capture::screenshot::Screenshot,
    inference::{error::GroqError, groq::GroqClient},
    memory::history::History,
    perception::tree::UiTree,
    safety::{
        approval::{Approval, Asking, Request},
        confirm::Answer,
        risk::risk,
        stop::StopButton,
        validate::validate,
    },
};
use anyhow::{Error, Result, bail};
use serde::{Deserialize, Serialize};
use std::time::Duration;

const MAX_STEPS: u32 = 15;
const MAX_FAILURES_IN_A_ROW: u32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// Sends the AI a screenshot and the element list.
    Vision,
    /// Sends only the element list. Screenshots never leave this Mac.
    TextOnly,
}

/// How to do a task.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Options {
    pub mode: Mode,
    pub asking: Asking,
}

/// Works on the goal one action at a time: look, decide, check, ask, act, repeat.
/// `history` can mention earlier tasks. `report` is called with everything that happens along the way.
pub async fn run_task(
    groq: &GroqClient,
    goal: &str,
    options: Options,
    history: History,
    stop: &StopButton,
    report: impl Fn(Event),
) -> Result<Outcome> {
    run_loop(groq, &mut Mac::new(stop)?, goal, options, history, report).await
}

/// Asks the AI for its first action, checks it, and describes it without doing it.
pub async fn suggest(
    groq: &GroqClient,
    goal: &str,
    mode: Mode,
    report: impl Fn(Event),
) -> Result<String> {
    let mut observer = Observer::default();
    let (shot, ui) = observer.look()?;
    let suggestion = suggest_from(groq, &shot, &ui, goal, mode, &report).await?;

    Ok(format!(
        "\nFront app: {}, {} elements\nLooking:   {}\n\n{suggestion}\n\nUsed {}\n{}",
        ui.app,
        ui.elements.len(),
        observer.timings,
        groq.usage(),
        groq.allowance(),
    ))
}

pub(super) async fn suggest_from(
    brain: &impl Brain,
    shot: &Screenshot,
    ui: &UiTree,
    goal: &str,
    mode: Mode,
    report: &dyn Fn(Event),
) -> Result<String> {
    let nothing_yet = History::default().to_prompt();
    let (decision, seen_as) = brain.decide(goal, &nothing_yet, shot, ui, mode, report).await?;

    let verdict = match check(&decision.action, ui, seen_as) {
        Ok(()) => match risk(&decision.action, shot, ui) {
            Some(why) => format!("Next:   it would do this, though it looks risky. {why}. Nothing was done."),
            None => "Next:   it would do this. Nothing was done.".to_string(),
        },
        Err(error) => format!("Next:   it would be rejected, because {error}. Nothing was done."),
    };

    Ok(format!("Reason: {}\nAction: {}\n{verdict}", decision.reason, describe(&decision.action, ui)))
}

/// The loop itself. It only knows the outside through `brain` and `world`, so it can be tested.
pub(crate) async fn run_loop(
    brain: &impl Brain,
    world: &mut impl World,
    goal: &str,
    options: Options,
    mut history: History,
    report: impl Fn(Event),
) -> Result<Outcome> {
    let mut approval = Approval::new(options.asking);
    let mut doubts = Doubts::default();
    let mut failures = 0;
    // What we saw before the last action, so we can see what that action did.
    let mut before_action = None;

    for step in 1..=MAX_STEPS {
        if failures >= MAX_FAILURES_IN_A_ROW {
            bail!("Stopped after {failures} failures in a row");
        }
        world.check_stop()?;

        // Look
        let (shot, ui) = match world.look() {
            Ok(view) => view,
            // The first look failing means a permission is missing. Later on it can be a hiccup.
            Err(error) if step == 1 => return Err(error),
            Err(error) => {
                report(Event::Problem(format!("Could not look at the screen: {error:#}")));
                failures += 1;
                world.pause(Duration::from_secs(1)).await;
                continue;
            }
        };
        if let Some(before) = before_action.take() {
            let effect = describe_effect(&before, &shot, &ui);
            history.add_to_last(&format!(", and {effect}"));
            report(Event::Effect(effect));
        }

        // Decide
        report(Event::Thinking { step, elements: ui.elements.len() });
        let steps_so_far = history.to_prompt();
        let thinking = brain.decide(goal, &steps_so_far, &shot, &ui, options.mode, &report);
        // `seen_as` is text only if the AI couldn't look at the picture this time.
        let (decision, seen_as) = match world.unless_stopped(thinking).await? {
            Ok(answer) => answer,
            Err(error) if is_final(&error) => return Err(error),
            Err(error) => {
                report(Event::Problem(format!("{error:#}")));
                history.add("Your last reply could not be used. Reply with one valid JSON action.");
                failures += 1;
                world.pause(Duration::from_secs(2)).await;
                continue;
            }
        };
        let action = decision.action;
        let description = describe(&action, &ui);
        report(Event::Decided {
            reason: decision.reason.clone(),
            action: description.clone(),
        });

        // Check
        if let Err(error) = check(&action, &ui, seen_as) {
            report(Event::Rejected(error.to_string()));
            history.add(format!("{description}: rejected, {error}"));
            failures += 1;
            continue;
        }

        // This doesn't count as a failure, because the AI may be right.
        if let Some(doubt) = doubts.doubt(&action, &description) {
            report(Event::Rejected(doubt.clone()));
            history.add(format!("{description}: not done yet, because {doubt}"));
            continue;
        }

        if let Action::Done { summary } = action {
            return Ok(Outcome::Finished(summary));
        }

        // Ask
        if !matches!(action, Action::Wait { .. }) {
            let request = Request {
                goal,
                action: &description,
                reason: &decision.reason,
                app: if let Action::OpenApp { name } = &action { name } else { &ui.app },
                risk: risk(&action, &shot, &ui)
                    .or_else(|| world.user_moved_mouse().then(|| "You moved the mouse, so I paused".to_string()))
                    .or_else(|| doubts.risk(&action, &description)),
            };
            match get_permission(world, &mut approval, &request, &report).await? {
                Answer::Allow => {}
                Answer::Stop => return Ok(Outcome::StoppedByUser),
                Answer::Skip | Answer::AskEachStep => {
                    report(Event::Skipped);
                    history.add(format!("{description}: the user refused this, try something else"));
                    continue;
                }
            }
        }

        // Opening an app or waiting is safe wherever the user is. Anything else is not.
        let is_safe_anywhere = matches!(action, Action::OpenApp { .. } | Action::Wait { .. });
        let ready = if is_safe_anywhere { Ok(()) } else { world.return_to(&ui).await };
        world.check_stop()?;

        // Act
        let result = match (ready, &action) {
            (Err(error), _) => Err(error),
            (Ok(()), Action::Wait { seconds }) => world.wait(Duration::from_secs(*seconds), &ui).await,
            (Ok(()), _) => world.act(&action, &shot, &ui),
        };
        world.check_stop()?;
        match result {
            Ok(()) => {
                doubts.add(&action, &description, ui.is_typing_one_line());
                history.add(format!("{description}: performed"));
                failures = 0;
                before_action = Some(View { shot, ui });
            }
            Err(error) => {
                report(Event::Failed(format!("{error:#}")));
                history.add(format!("{description}: failed, {error}"));
                failures += 1;
            }
        }

        // Give the screen time to react before looking again.
        world.settle().await?;
    }

    bail!("Stopped after {MAX_STEPS} steps without finishing")
}

/// Asks the user, unless they've already agreed to this.
async fn get_permission(
    world: &mut impl World,
    approval: &mut Approval,
    request: &Request<'_>,
    report: &impl Fn(Event),
) -> Result<Answer> {
    let Some(mut question) = approval.question(request) else {
        return Ok(Answer::Allow);
    };
    report(Event::Asking);
    let mut answer = world.ask(&question).await?;

    if answer == Answer::AskEachStep {
        approval.ask_every_step();
        // They haven't answered for this action yet.
        if let Some(about_action) = approval.question(request) {
            question = about_action;
            answer = world.ask(&question).await?;
        }
    }
    if answer == Answer::Allow {
        report(Event::Allowed);
        approval.allow(&question, request.app);
        // Let the pop-up disappear.
        world.pause(Duration::from_millis(300)).await;
    }

    Ok(answer)
}

/// A wrong key or a used-up day won't get better by trying again.
pub(crate) fn is_final(error: &Error) -> bool {
    error.downcast_ref::<GroqError>().is_some_and(GroqError::is_final)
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
        return format!("click {}", element.info.describe());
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
