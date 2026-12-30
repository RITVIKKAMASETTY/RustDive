mod cli;

use anyhow::{Result, bail};
use cli::Command;
use rustdive::{
    agent::{
        observe::print_view,
        task::{Mode, run_task, suggest},
    },
    bench::{
        record::{self, RESULTS_FILE},
        report::to_table,
        run::run_once,
        task::{Task, load_tasks, new_code},
    },
    inference::groq::GroqClient,
    safety::stop::StopButton,
    setup::check_setup,
    voice::{goal::listen_for_goal, speak::speak as say},
};
use std::{env, io, path::Path, process, thread, time::Duration};

#[tokio::main]
async fn main() -> Result<()> {
    dotenvy::dotenv().ok();

    match cli::parse(env::args().skip(1))? {
        Command::Help => {
            println!("{}", cli::HELP);
            Ok(())
        }
        Command::Look => look(),
        Command::Check => check().await,
        Command::Report => {
            println!("{}", to_table(&record::load(Path::new(RESULTS_FILE))?));
            Ok(())
        }
        Command::Bench { task, mode } => bench(task.as_deref(), mode).await,
        Command::Run { goal, mode, speak } => {
            let groq = GroqClient::from_env()?;
            run(&groq, &goal, mode, speak).await
        }
        Command::DryRun { goal, mode } => {
            let groq = GroqClient::from_env()?;
            explain_sending(mode);
            wait_to_switch();
            println!("{}", suggest(&groq, &goal, mode, |event| println!("{event}")).await?);
            Ok(())
        }
        Command::Voice { mode, speak } => {
            let groq = GroqClient::from_env()?;

            match listen_for_goal(&groq).await? {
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
    explain(mode);

    let stop = StopButton::default();
    tokio::spawn(stop_on_ctrl_c(stop.clone()));

    let result = run_task(groq, goal, mode, &stop, |event| println!("{event}")).await;

    if let Ok(outcome) = &result {
        println!("\n{outcome}");
    }

    println!("\nUsed {}\n{}", groq.usage(), groq.allowance());

    if speak {
        let words = match &result {
            Ok(outcome) => outcome.to_string(),
            Err(_) => "Something went wrong. Check the terminal.".to_string(),
        };
        // Losing the voice shouldn't hide the real result.
        if let Err(error) = say(&words) {
            println!("{error:#}");
        }
    }

    result.map(|_| ())
}

/// Says what will be sent to Groq, and how to stop.
fn explain(mode: Mode) {
    explain_sending(mode);
    println!("To stop: choose Stop, push the mouse into the top-left corner, or press Ctrl+C here.");
}

fn explain_sending(mode: Mode) {
    match mode {
        Mode::Vision => {
            println!("Each step sends a screenshot of your main screen and the text on it to Groq.");
        }
        Mode::TextOnly => {
            println!("Each step sends the text on your main screen to Groq, but no screenshots.");
        }
    }
}

/// Runs benchmark tasks one after another. The user still approves every action.
async fn bench(name: Option<&str>, mode: Mode) -> Result<()> {
    let tasks = load_tasks(name)?;
    let groq = GroqClient::from_env()?;
    let results = Path::new(RESULTS_FILE);

    explain(mode);
    println!("Allow every sensible action. The time you take to answer isn't counted.");

    let stop = StopButton::default();
    tokio::spawn(stop_on_ctrl_c(stop.clone()));

    for task in tasks {
        let task = task.with_code(new_code());
        println!("\n=== {} ===\nFirst: {}\nGoal:  {}\n", task.name, task.prepare, task.goal);
        if !wait_until_prepared(&task, &stop)? {
            break;
        }

        let Some(record) = run_once(&groq, &task, mode, &stop, |event| println!("{event}")).await? else {
            println!("\nStopped by you, so this run wasn't saved");
            break;
        };
        record::save(&record, results)?;
        match &record.problem {
            None => println!("\nPassed in {:.1}s", record.seconds),
            Some(problem) => println!("\nNot passed: {problem}"),
        }
    }

    println!("\n{}\n\n{}", to_table(&record::load(results)?), groq.allowance());

    Ok(())
}

/// Returns false if the user wants to finish instead.
fn wait_until_prepared(task: &Task, stop: &StopButton) -> Result<bool> {
    loop {
        println!("Press Enter here to start, or type q and Enter to finish.");

        let mut answer = String::new();
        // Reading nothing at all means the input was closed, so there's nobody to ask.
        let closed = io::stdin().read_line(&mut answer)? == 0;
        if closed || answer.trim() == "q" || stop.is_pressed() {
            return Ok(false);
        }

        let open = task.still_open()?;
        if open.is_empty() {
            return Ok(true);
        }
        println!("{} is still open. Quit it with Command+Q first.", open.join(" and "));
    }
}

/// The first Ctrl+C stops the task tidily. A second one ends the program at once.
async fn stop_on_ctrl_c(stop: StopButton) {
    if tokio::signal::ctrl_c().await.is_ok() {
        println!("\nStopping... press Ctrl+C again to force it.");
        stop.press();
    }
    if tokio::signal::ctrl_c().await.is_ok() {
        process::exit(130);
    }
}

async fn check() -> Result<()> {
    let checks = check_setup().await;
    for check in &checks {
        println!("{check}");
    }

    if checks.iter().any(|check| check.is_blocking()) {
        bail!("Fix what's missing, then try again");
    }
    println!("\nEverything needed is ready.");

    Ok(())
}

fn look() -> Result<()> {
    wait_to_switch();

    print_view()
}

fn wait_to_switch() {
    println!("Looking in 3 seconds, switch to the app you want to use...");
    thread::sleep(Duration::from_secs(3));
}
