mod agent;
mod capture;
mod executor;
mod inference;
mod memory;
mod perception;
mod safety;

use anyhow::{Result, bail};
use inference::groq::GroqClient;
use std::env;

#[tokio::main]
async fn main() -> Result<()> {
    dotenvy::dotenv().ok();

    let goal = env::args().skip(1).collect::<Vec<_>>().join(" ");
    if goal.trim().is_empty() {
        bail!("Tell me what to do, for example: cargo run -- \"Open TextEdit\"");
    }

    println!("Goal: {goal}");
    println!("Each step sends a screenshot of your main screen and the front window's text to Groq.");
    println!("To stop: choose Stop, push the mouse into the top-left corner, or press Ctrl+C here.");

    let groq = GroqClient::from_env()?;

    agent::task::run_task(&groq, &goal).await
}
