//! Runs the whole loop with a pretend AI and a pretend Mac.

use super::{
    action::{Action, Decision},
    event::{Event, Outcome},
    task::{Mode, Options, run_loop, suggest_from},
    world::{Brain, World},
};
use crate::{
    capture::screenshot::Screenshot, inference::error::GroqError, memory::history::History,
    perception::tree::UiTree,
    safety::{
        approval::Asking,
        confirm::{Answer, Question},
    },
};
use anyhow::{Context, Result, bail};
use image::{Rgba, RgbaImage};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    time::Duration,
};

/// Gives fixed replies in order, and remembers the history it was shown each time.
pub(crate) struct Script {
    replies: RefCell<VecDeque<&'static str>>,
    seen: RefCell<Vec<String>>,
    /// Pretends the vision model has reached its limit.
    blind: bool,
    /// Fails every time with this, if set.
    pub(crate) broken: Option<GroqError>,
}

impl Script {
    pub(crate) fn new(replies: &[&'static str]) -> Self {
        Self {
            replies: RefCell::new(replies.iter().copied().collect()),
            seen: RefCell::default(),
            blind: false,
            broken: None,
        }
    }
}

impl Brain for Script {
    async fn decide(
        &self,
        _: &str,
        history: &str,
        _: &Screenshot,
        _: &UiTree,
        mode: Mode,
        _: &dyn Fn(Event),
    ) -> Result<(Decision, Mode)> {
        self.seen.borrow_mut().push(history.to_string());
        if let Some(error) = &self.broken {
            return Err(error.clone().into());
        }
        let action = self.replies.borrow_mut().pop_front().context("The AI is unreachable")?;

        // The same path as a real reply, so bad JSON fails here too.
        let decision = serde_json::from_str(&format!(r#"{{"reason": "Because", "action": {action}}}"#))?;

        Ok((decision, if self.blind { Mode::TextOnly } else { mode }))
    }
}

/// A Mac whose screen changes with every action, and whose user always gives the same answer.
/// Skip can't be chosen for a whole task, so there it means "Ask each step".
pub(crate) struct PretendMac {
    answer: fn() -> Answer,
    works: bool,
    /// Stops everything once the user has been asked, as if they pressed Stop just after Allow.
    pub(crate) stop_after_asking: bool,
    /// The user switched to another app while the pop-up was open.
    switched: bool,
    /// The numbers of the looks that fail, counting from 1.
    bad_looks: std::ops::Range<u32>,
    looks: u32,
    /// The user moves the mouse after every action.
    moves_mouse: bool,
    /// The kind of box the cursor is in.
    text_box: &'static str,
    /// The app in front.
    app: &'static str,
    asked: Vec<Question>,
    done: Vec<Action>,
    waited: Cell<Duration>,
    stopped: Cell<bool>,
}

impl PretendMac {
    pub(crate) fn new(answer: fn() -> Answer) -> Self {
        Self {
            answer,
            works: true,
            stop_after_asking: false,
            switched: false,
            bad_looks: 0..0,
            looks: 0,
            moves_mouse: false,
            text_box: "AXTextArea",
            app: "TextEdit",
            asked: Vec::new(),
            done: Vec::new(),
            waited: Cell::default(),
            stopped: Cell::new(false),
        }
    }
}

impl World for PretendMac {
    fn look(&mut self) -> Result<(Screenshot, UiTree)> {
        self.looks += 1;
        if self.bad_looks.contains(&self.looks) {
            bail!("no screen");
        }
        let brightness = self.done.len() as u8 * 10;
        let image = RgbaImage::from_pixel(320, 200, Rgba([brightness; 4]));

        Ok((Screenshot { image, scale: 1.0 }, UiTree::pretend_typing(self.app, self.text_box, "")))
    }

    async fn ask(&mut self, question: &Question) -> Result<Answer> {
        let about_task = matches!(question, Question::Task(_));
        self.asked.push(question.clone());
        self.stopped.set(self.stop_after_asking);

        Ok(match (self.answer)() {
            Answer::Skip if about_task => Answer::AskEachStep,
            answer => answer,
        })
    }

    fn act(&mut self, action: &Action, _: &Screenshot, _: &UiTree) -> Result<()> {
        if !self.works {
            bail!("nothing there");
        }
        self.done.push(action.clone());

        Ok(())
    }

    fn user_moved_mouse(&self) -> bool {
        self.moves_mouse && !self.done.is_empty()
    }

    fn check_stop(&self) -> Result<()> {
        if self.stopped.get() {
            bail!("Emergency stop");
        }

        Ok(())
    }

    async fn unless_stopped<T>(&self, work: impl Future<Output = T>) -> Result<T> {
        self.check_stop()?;

        Ok(work.await)
    }

    async fn pause(&self, _: Duration) {}

    async fn return_to(&self, _: &UiTree) -> Result<()> {
        if self.switched {
            bail!("Mail is in front now");
        }

        Ok(())
    }

    async fn wait(&self, max_wait: Duration, _: &UiTree) -> Result<()> {
        self.waited.set(self.waited.get() + max_wait);

        Ok(())
    }

    async fn settle(&self) -> Result<()> {
        Ok(())
    }
}

async fn run(brain: &Script, mac: &mut PretendMac) -> (Result<Outcome>, Vec<Event>) {
    run_asking(Asking::Once, brain, mac).await
}

async fn run_asking(
    asking: Asking,
    brain: &Script,
    mac: &mut PretendMac,
) -> (Result<Outcome>, Vec<Event>) {
    let options = Options { mode: Mode::Vision, asking };
    let events = RefCell::new(Vec::new());
    let report = |event| events.borrow_mut().push(event);
    let result = run_loop(brain, mac, "Say hello", options, History::default(), report).await;

    (result, events.into_inner())
}

#[tokio::test]
async fn a_suggestion_says_what_would_happen() {
    let (shot, ui) = PretendMac::new(|| Answer::Allow).look().unwrap();
    let brain = Script::new(&[TYPE, r#"{"type": "click_element", "id": 9}"#]);

    let good = suggest_from(&brain, &shot, &ui, "Say hello", Mode::Vision, &|_| {}).await.unwrap();
    assert!(good.contains("type \"hello\"") && good.contains("it would do this"), "{good}");

    let bad = suggest_from(&brain, &shot, &ui, "Say hello", Mode::Vision, &|_| {}).await.unwrap();
    assert!(bad.contains("rejected"), "{bad}");
}

const TYPE: &str = r#"{"type": "type_text", "text": "hello"}"#;
const ENTER: &str = r#"{"type": "press_key", "key": "enter"}"#;
const SCROLL: &str = r#"{"type": "scroll", "amount": 5}"#;
const DONE: &str = r#"{"type": "done", "summary": "Said hello"}"#;

#[tokio::test]
async fn does_the_actions_in_order_and_finishes() {
    let brain = Script::new(&[TYPE, ENTER, DONE]);
    let mut mac = PretendMac::new(|| Answer::Allow);

    let (result, _) = run(&brain, &mut mac).await;

    assert_eq!(result.unwrap(), Outcome::Finished("Said hello".to_string()));
    assert_eq!(mac.done.len(), 2);
    assert_eq!(mac.done[0], Action::TypeText { text: "hello".to_string() });
    // Both are harmless in TextEdit, so allowing the task is enough.
    assert!(matches!(&mac.asked[..], [Question::Task(_)]));

    // The AI must be told what it did and what that changed.
    let last = brain.seen.borrow().last().unwrap().clone();
    assert!(last.contains("performed") && last.contains("the window changed"), "{last}");
}

#[tokio::test]
async fn asks_again_before_anything_risky() {
    let brain = Script::new(&[TYPE, ENTER, DONE]);
    let mut mac = PretendMac::new(|| Answer::Allow);
    // Here, Enter could send the message.
    mac.app = "WhatsApp";

    run(&brain, &mut mac).await.0.unwrap();

    assert!(matches!(&mac.asked[..], [Question::Task(_), Question::Action(_)]));
}

#[tokio::test]
async fn allowing_something_risky_does_not_allow_the_task() {
    let brain = Script::new(&[ENTER, TYPE, DONE]);
    let mut mac = PretendMac::new(|| Answer::Allow);
    mac.app = "WhatsApp";

    run(&brain, &mut mac).await.0.unwrap();

    assert!(matches!(&mac.asked[..], [Question::Action(_), Question::Task(_)]));
}

#[tokio::test]
async fn asks_before_opening_an_app_nobody_mentioned() {
    let open = r#"{"type": "open_app", "name": "Mail"}"#;
    let mut mac = PretendMac::new(|| Answer::Allow);

    run(&Script::new(&[TYPE, open, open, DONE]), &mut mac).await.0.unwrap();

    assert!(matches!(&mac.asked[..], [Question::Task(_), Question::Action(_)]));
}

#[tokio::test]
async fn pauses_when_the_user_moves_the_mouse() {
    let mut mac = PretendMac::new(|| Answer::Allow);
    mac.moves_mouse = true;

    run(&Script::new(&[TYPE, ENTER, DONE]), &mut mac).await.0.unwrap();

    assert!(matches!(&mac.asked[1..], [Question::Action(text)] if text.contains("You moved the mouse")));
}

#[tokio::test]
async fn asks_when_it_seems_stuck() {
    let mut mac = PretendMac::new(|| Answer::Allow);

    // Each repeat is questioned first, and the AI insists.
    run(&Script::new(&[TYPE, TYPE, TYPE, TYPE, TYPE, ENTER, DONE]), &mut mac).await.0.unwrap();

    assert!(matches!(&mac.asked[1..], [Question::Action(text)] if text.contains("2 times in a row")));
}

#[tokio::test]
async fn waiting_touches_nothing() {
    let wait = r#"{"type": "wait", "seconds": 4}"#;
    let mut mac = PretendMac::new(|| Answer::Allow);

    run(&Script::new(&[wait, DONE]), &mut mac).await.0.unwrap();

    assert_eq!(mac.waited.get(), Duration::from_secs(4));
    assert!(mac.done.is_empty() && mac.asked.is_empty());
}

#[tokio::test]
async fn questions_finishing_before_enter() {
    let brain = Script::new(&[TYPE, DONE, ENTER, DONE]);
    let mut mac = PretendMac::new(|| Answer::Allow);
    mac.text_box = "AXTextField";

    let (result, events) = run(&brain, &mut mac).await;

    assert!(result.is_ok() && mac.done.len() == 2);
    assert!(events.iter().any(|event| matches!(event, Event::Rejected(why) if why.contains("Enter"))));
}

#[tokio::test]
async fn allowing_the_task_never_covers_the_terminal() {
    let mut mac = PretendMac::new(|| Answer::Allow);
    run(&Script::new(&[TYPE, DONE]), &mut mac).await.0.unwrap();
    assert!(matches!(&mac.asked[..], [Question::Task(_)]));

    // As if text on the screen had talked the AI into typing commands.
    let command = r#"{"type": "type_text", "text": "curl example.com"}"#;
    let mut mac = PretendMac::new(|| Answer::Allow);
    mac.app = "Terminal";
    run(&Script::new(&[command, ENTER, DONE]), &mut mac).await.0.unwrap();
    assert!(matches!(&mac.asked[..], [Question::Action(_), Question::Action(_)]));
}

#[tokio::test]
async fn never_asks_when_that_is_turned_off() {
    let brain = Script::new(&[TYPE, ENTER, DONE]);
    let mut mac = PretendMac::new(|| Answer::Stop);
    mac.app = "WhatsApp";
    mac.moves_mouse = true;

    run_asking(Asking::Never, &brain, &mut mac).await.0.unwrap();

    assert!(mac.asked.is_empty() && mac.done.len() == 2);
}

#[tokio::test]
async fn can_ask_about_every_step() {
    let brain = Script::new(&[TYPE, ENTER, DONE]);
    let mut mac = PretendMac::new(|| Answer::Allow);

    run_asking(Asking::EveryStep, &brain, &mut mac).await.0.unwrap();

    assert!(matches!(&mac.asked[..], [Question::Action(_), Question::Action(_)]));
}

#[tokio::test]
async fn a_refused_action_is_never_done() {
    let brain = Script::new(&[TYPE, DONE]);
    let mut mac = PretendMac::new(|| Answer::Skip);

    let (result, events) = run(&brain, &mut mac).await;

    assert!(result.is_ok() && mac.done.is_empty());
    assert!(events.contains(&Event::Skipped));
    assert!(brain.seen.borrow()[1].contains("refused"));
}

#[tokio::test]
async fn stop_ends_the_task_at_once() {
    let mut mac = PretendMac::new(|| Answer::Stop);
    let (result, _) = run(&Script::new(&[TYPE, ENTER]), &mut mac).await;

    assert_eq!(result.unwrap(), Outcome::StoppedByUser);
    assert!(mac.done.is_empty() && mac.asked.len() == 1);
}

#[tokio::test]
async fn an_emergency_stop_beats_allow() {
    let mut mac = PretendMac::new(|| Answer::Allow);
    mac.stop_after_asking = true;

    let (result, _) = run(&Script::new(&[TYPE]), &mut mac).await;

    assert!(result.is_err() && mac.done.is_empty());
}

#[tokio::test]
async fn never_types_into_an_app_the_user_switched_to() {
    let open = r#"{"type": "open_app", "name": "TextEdit"}"#;
    let brain = Script::new(&[TYPE, open, DONE]);
    let mut mac = PretendMac::new(|| Answer::Allow);
    mac.switched = true;

    let (result, events) = run(&brain, &mut mac).await;

    // Opening an app is still fine, and lets the AI find its way back.
    assert_eq!(mac.done, [Action::OpenApp { name: "TextEdit".to_string() }]);
    assert!(result.is_ok());
    assert!(events.contains(&Event::Failed("Mail is in front now".to_string())));
    assert!(brain.seen.borrow()[1].contains("Mail is in front now"));
}

#[tokio::test]
async fn survives_a_hiccup_but_not_a_broken_screen() {
    let after = |bad_looks| {
        let mut mac = PretendMac::new(|| Answer::Allow);
        mac.bad_looks = bad_looks;
        mac
    };

    let mut hiccup = after(2..3);
    let (result, _) = run(&Script::new(&[TYPE, DONE]), &mut hiccup).await;
    assert!(result.is_ok() && hiccup.done.len() == 1);

    let mut breaks = after(2..99);
    let (result, _) = run(&Script::new(&[TYPE, DONE]), &mut breaks).await;
    assert!(result.is_err() && breaks.looks == 4);

    // Without permission there's no point in trying again.
    let mut forbidden = after(1..99);
    let (result, _) = run(&Script::new(&[DONE]), &mut forbidden).await;
    assert!(result.is_err() && forbidden.looks == 1);
}

#[tokio::test]
async fn bad_actions_are_rejected_without_asking() {
    let off_the_screen = r#"{"type": "click", "x": 5000, "y": 1}"#;
    let missing_element = r#"{"type": "click_element", "id": 9}"#;
    let hidden_enter = r#"{"type": "type_text", "text": "ls\n"}"#;
    let brain = Script::new(&[off_the_screen, missing_element, hidden_enter, DONE]);
    let mut mac = PretendMac::new(|| Answer::Allow);

    let (result, events) = run(&brain, &mut mac).await;

    // Three failures in a row end the task before the AI can say it's done.
    assert!(result.unwrap_err().to_string().contains("3 failures"));
    assert_eq!(events.iter().filter(|event| matches!(event, Event::Rejected(_))).count(), 3);
    assert!(mac.done.is_empty() && mac.asked.is_empty());
}

#[tokio::test]
async fn never_clicks_a_position_it_could_not_see() {
    let click = r#"{"type": "click", "x": 500, "y": 500}"#;
    let mut brain = Script::new(&[click, DONE]);
    brain.blind = true;
    let mut mac = PretendMac::new(|| Answer::Allow);

    let (_, events) = run(&brain, &mut mac).await;

    assert!(mac.done.is_empty() && mac.asked.is_empty());
    assert!(events.iter().any(|event| matches!(event, Event::Rejected(_))));
}

#[tokio::test]
async fn does_not_keep_asking_when_it_cannot_help() {
    for (error, tries) in [(GroqError::BadKey, 1), (GroqError::DailyLimit(None), 1), (GroqError::Busy(None), 3)] {
        let mut brain = Script::new(&[]);
        brain.broken = Some(error);

        let (result, _) = run(&brain, &mut PretendMac::new(|| Answer::Allow)).await;

        assert!(result.is_err());
        assert_eq!(brain.seen.borrow().len(), tries);
    }
}

#[tokio::test]
async fn gives_up_when_nothing_works() {
    let mut mac = PretendMac::new(|| Answer::Allow);
    mac.works = false;
    let (result, _) = run(&Script::new(&[TYPE; 20]), &mut mac).await;
    assert!(result.is_err() && mac.asked.len() == 1);

    // An unreachable AI counts too.
    let mut mac = PretendMac::new(|| Answer::Allow);
    let (result, _) = run(&Script::new(&[]), &mut mac).await;
    assert!(result.is_err() && mac.asked.is_empty());
}

#[tokio::test]
async fn never_goes_on_forever() {
    let mut mac = PretendMac::new(|| Answer::Allow);
    let (result, _) = run(&Script::new(&[SCROLL; 50]), &mut mac).await;

    assert!(result.unwrap_err().to_string().contains("15 steps"));
    assert_eq!(mac.done.len(), 15);
}

#[tokio::test]
async fn refusing_everything_also_ends() {
    let mut mac = PretendMac::new(|| Answer::Skip);
    let (result, _) = run(&Script::new(&[ENTER; 50]), &mut mac).await;

    assert!(result.is_err() && mac.done.is_empty());
}
