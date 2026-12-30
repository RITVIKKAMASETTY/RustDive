mod agent;
mod capture;
mod cli;
mod executor;
mod inference;
mod memory;
mod perception;
mod safety;
mod voice;

use agent::task::{Mode, run_task};
use anyhow::Result;
use cli::Command;
use inference::groq::GroqClient;
use std::{env, thread, time::Duration};

#[tokio::main]
async fn main() -> Result<()> {
    dotenvy::dotenv().ok();

    match cli::parse(env::args().skip(1))? {
        Command::Help => {
            println!("{}", cli::HELP);
            Ok(())
        }
        Command::Look => look(),
        Command::Run { goal, mode, speak } => {
            let groq = GroqClient::from_env()?;
            run(&groq, &goal, mode, speak).await
        }
        Command::Voice { mode, speak } => {
            let groq = GroqClient::from_env()?;

            match voice::goal::listen_for_goal(&groq).await? {
                Some(goal) => run(&groq, &goal, mode, speak).await,
                None => {
                    println!("Stopped by you");
                    Ok(())
                }
            }
        }
    }
}

async fn run(groq: &GroqClient, goal: &str, mode: Mode, speak: bool) -> Result<()> {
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

    let result = run_task(groq, goal, mode, |event| println!("{event}")).await;

    if let Ok(outcome) = &result {
        println!("\n{outcome}");
    }

    println!("\nUsed {}", groq.usage());

    if speak {
        let words = match &result {
            Ok(outcome) => outcome.to_string(),
            Err(_) => "Something went wrong. Check the terminal.".to_string(),
        };
        // Losing the voice shouldn't hide the real result.
        if let Err(error) = voice::speak::speak(&words) {
            println!("{error:#}");
        }
    }

    result.map(|_| ())
}

fn look() -> Result<()> {
    println!("Looking in 3 seconds, switch to the app you want to check...");
    thread::sleep(Duration::from_secs(3));

    agent::observe::print_view()
}
