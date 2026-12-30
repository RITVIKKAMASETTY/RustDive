mod agent;
mod capture;
mod executor;
mod inference;
mod memory;
mod perception;
mod safety;

use agent::task::Mode;
use anyhow::{Result, bail};
use inference::groq::GroqClient;
use std::{env, thread, time::Duration};

#[tokio::main]
async fn main() -> Result<()> {
    dotenvy::dotenv().ok();

    let mut words: Vec<String> = env::args().skip(1).collect();
    if words.first().is_some_and(|word| word == "--look") {
        return look();
    }

    let mode = if words.first().is_some_and(|word| word == "--text-only") {
        words.remove(0);
        Mode::TextOnly
    } else {
        Mode::Vision
    };

    let goal = words.join(" ");
    if goal.trim().is_empty() {
        bail!("Tell me what to do, for example: cargo run -- \"Open TextEdit\"");
    }

    println!("Goal: {goal}");
    match mode {
        Mode::Vision => {
            println!("Each step sends a screenshot of your main screen and the text on it to Groq.");
        }
        Mode::TextOnly => {
            println!("Each step sends the text on your main screen to Groq, but no screenshots.");
        }
    }
    println!("To stop: choose Stop, push the mouse into the top-left corner, or press Ctrl+C here.");

    let groq = GroqClient::from_env()?;

    let result = agent::task::run_task(&groq, &goal, mode).await;

    println!("\nUsed {}", groq.usage());

    result
}

fn look() -> Result<()> {
    println!("Looking in 3 seconds, switch to the app you want to check...");
    thread::sleep(Duration::from_secs(3));

    agent::observe::print_view()
}
