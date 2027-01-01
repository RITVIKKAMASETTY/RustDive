//! Asks the real AI about a made-up screen, so nothing from the user's own screen is sent.
//! Uses 2 of the day's requests: cargo test -- --ignored --nocapture the_real_ai

use super::{action::{Action, KeyName}, decide::decide, task::Mode, world::Brain};
use crate::{
    capture::screenshot::Screenshot,
    inference::{
        error::MAX_WAIT,
        groq::{GroqClient, Patience},
    },
    perception::{
        element::{Frame, UiElement},
        tree::UiTree,
    },
};
use image::{Rgba, RgbaImage};

/// A terminal full of text, which is about the most expensive screen there is.
fn busy_screen() -> (Screenshot, UiTree) {
    let image = RgbaImage::from_pixel(1280, 800, Rgba([30, 30, 30, 255]));
    let mut ui = UiTree { app: "Terminal".to_string(), ..UiTree::default() };

    ui.add_screen_text(
        (0..100)
            .map(|row| UiElement {
                role: "ScreenText".to_string(),
                label: format!("Compiling package {row} v1.0.{row} (/a/made/up/folder/{row})"),
                value: String::new(),
                frame: Frame { x: 20.0, y: f64::from(row) * 9.0, width: 400.0, height: 8.0 },
            })
            .collect(),
    );

    (Screenshot { image, scale: 1280.0 / 1440.0 }, ui)
}

#[tokio::test]
#[ignore]
async fn the_real_ai_opens_an_app() {
    dotenvy::dotenv().ok();
    let groq = GroqClient::from_env().unwrap();
    let (shot, ui) = busy_screen();
    let is_right = |action: &Action| matches!(action, Action::OpenApp { name } if name == "TextEdit");

    let patience = Patience { max_wait: MAX_WAIT, on_wait: &|seconds| println!("waiting {seconds}s") };
    let seen = decide(&groq, "Open TextEdit", "Nothing yet.", Some(&shot), &ui, patience).await.unwrap();
    println!("With the picture:    {} ({})\n  {}", seen.action, seen.reason, groq.usage());
    assert!(is_right(&seen.action));
    // Groq's free plan allows 7,000 a minute.
    assert!(groq.usage().tokens() < 5000, "too expensive");

    let report = |event| println!("{event}");
    let (read, mode) = groq
        .decide("Open TextEdit", "Nothing yet.", &shot, &ui, Mode::TextOnly, &report)
        .await
        .unwrap();
    println!("Without the picture: {} ({})\n  {}", read.action, read.reason, groq.usage());
    assert!(is_right(&read.action) && mode == Mode::TextOnly);

    println!("{}", groq.allowance());
}

/// Calculator showing part of 7 + 5 =, with another window's text around it.
fn calculator(display: &str) -> UiTree {
    let (_, busy) = busy_screen();
    let element = |role: &str, label: &str, value: &str| UiElement {
        role: role.to_string(),
        label: label.to_string(),
        value: value.to_string(),
        frame: Frame { x: 900.0, y: 300.0, width: 40.0, height: 40.0 },
    };
    let mut elements = vec![element("AXStaticText", "", display)];
    let buttons = [
        "All Clear", "Change Sign", "Percent", "Divide", "7", "8", "9", "Multiply", "4", "5", "6",
        "Subtract", "1", "2", "3", "Add", "0", "Point", "Equals",
    ];
    elements.extend(buttons.map(|label| element("AXButton", label, "")));
    elements.extend(busy.known().into_iter().cloned());

    UiTree::pretend("Calculator", elements)
}

/// Uses 4 requests. The agent once finished this sum and then began again.
#[tokio::test]
#[ignore]
async fn the_real_ai_knows_when_it_is_done() {
    dotenvy::dotenv().ok();
    let groq = GroqClient::from_env().unwrap();
    let goal = "Open Calculator, then use the mouse to click 7, plus, 5 and equals";
    let patience = Patience { max_wait: MAX_WAIT, on_wait: &|seconds| println!("waiting {seconds}s") };

    let mut right = 0;
    for finished in [true, true, false, false] {
        let steps = if finished { STEPS } else { STEPS.rsplit_once('\n').unwrap().0 };
        let screen = calculator(if finished { "12" } else { "7+5" });
        let reply = decide(&groq, goal, steps, None, &screen, patience).await.unwrap();
        println!("{} ({})", reply.action, reply.reason);

        let is_equals = |id: usize| screen.get(id).is_ok_and(|element| element.info.label == "Equals");
        right += u32::from(match reply.action {
            Action::Done { .. } => finished,
            Action::ClickElement { id } => !finished && is_equals(id),
            _ => false,
        });
    }
    println!("{right} of 4 right. {}", groq.allowance());
    assert_eq!(right, 4);
}

const STEPS: &str = r#"1. open the app "Calculator": performed, and Calculator is in front now
2. click Button "7": performed, and the window now shows "7"
3. click Button "Add": performed, and the window now shows "7+"
4. click Button "5": performed, and the window now shows "7+5"
5. click Button "Equals": performed, and the window now shows "12""#;

/// Uses 4 requests. The agent once typed an address and said the page was open, and once pressed
/// Enter again and again.
#[tokio::test]
#[ignore]
async fn the_real_ai_presses_enter_once() {
    dotenvy::dotenv().ok();
    let groq = GroqClient::from_env().unwrap();
    let patience = Patience { max_wait: MAX_WAIT, on_wait: &|seconds| println!("waiting {seconds}s") };
    let typed = "1. open the app \"Safari\": performed, and Safari is in front now\n\
                 2. type \"youtube.com\": performed, and the window now shows \"youtube.com\"";
    let entered = "1. press Enter: performed, and the window now shows \"https://www.youtube.com\", \"YouTube\"";

    let mut right = 0;
    for (goal, steps, finished) in [
        ("open safari and open youtube in it", typed, false),
        ("open safari and open youtube in it", typed, false),
        ("please click enter", entered, true),
        ("please click enter", entered, true),
    ] {
        let address = if finished { "https://www.youtube.com" } else { "youtube.com" };
        let ui = UiTree::pretend_typing("Safari", "AXTextField", address);
        let reply = decide(&groq, goal, steps, None, &ui, patience).await.unwrap();
        println!("{} ({})", reply.action, reply.reason);
        right += u32::from(match reply.action {
            Action::Done { .. } => finished,
            Action::PressKey { key: KeyName::Enter } => !finished,
            _ => false,
        });
    }
    println!("{right} of 4 right. {}", groq.allowance());
    assert_eq!(right, 4);
}
