//! Asks the real AI about a made-up screen, so nothing from the user's own screen is sent.
//! Uses 2 of the day's requests: cargo test -- --ignored --nocapture the_real_ai

use super::{action::Action, decide::decide, task::Mode, world::Brain};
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
