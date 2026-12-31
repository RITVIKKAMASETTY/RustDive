mod cli;

use anyhow::{Result, bail};
use cli::Command;
use rustdive::{
    agent::{
        observe::print_view,
        task::{Mode, Options, run_task, suggest},
    },
    bench::{
        record::{self, RESULTS_FILE},
        report::to_table,
        run::run_once,
        task::{Task, load_tasks, new_code},
    },
    inference::groq::GroqClient,
    log::{LOG_FILE, Log, read_last},
    memory::history::History,
    notify::notify,
    safety::{approval::Asking, stop::StopButton},
    setup::check_setup,
    voice::{
        assistant::{next_task, while_listening},
        ears::Ears,
        goal::listen_for_goal,
        speak::speak as say,
    },
};
use std::{env, io, path::Path, thread, time::Duration};

#[tokio::main]
async fn main() -> Result<()> {
    dotenvy::dotenv().ok();

    match cli::parse(env::args().skip(1))? {
        Command::Help => {
            println!("{}", cli::HELP);
            Ok(())
        }
        Command::Look => look(),
        Command::Log => {
            println!("{}", read_last(Path::new(LOG_FILE))?);
            Ok(())
        }
        Command::Check => check().await,
        Command::Report => {
            println!("{}", to_table(&record::load(Path::new(RESULTS_FILE))?));
            Ok(())
        }
        // Everything else uses the AI, so keep a log of it.
        command => {
            let log = Log::start(Path::new(LOG_FILE));
            let result = use_ai(command, &log).await;
            if let Err(error) = &result {
                // Rust prints this one by itself.
                log.note(&format!("Error: {error:?}"));
            }

            result
        }
    }
}

async fn use_ai(command: Command, log: &Log) -> Result<()> {
    let groq = GroqClient::from_env()?;

    match command {
        Command::Run { goal, options, speak } => {
            run(&groq, &goal, options, History::default(), speak, log, &stop_button()).await?;
            Ok(())
        }
        Command::Listen { options } => listen(&groq, options, log).await,
        Command::Bench { task, options } => bench(&groq, task.as_deref(), options, log).await,
        Command::DryRun { goal, mode } => {
            log.say(format!("Dry run, goal: {goal}"));
            explain_sending(mode, log);
            wait_to_switch();
            log.say(suggest(&groq, &goal, mode, |event| log.say(event)).await?);
            Ok(())
        }
        Command::Voice { options, speak } => match listen_for_goal(&groq).await? {
            Some(goal) => {
                run(&groq, &goal, options, History::default(), speak, log, &stop_button()).await?;
                Ok(())
            }
            None => {
                log.say("Stopped by you");
                Ok(())
            }
        },
        _ => unreachable!("main handles everything that doesn't need the AI"),
    }
}

/// Makes a stop button that Ctrl+C presses.
fn stop_button() -> StopButton {
    let stop = StopButton::default();
    tokio::spawn(stop_on_ctrl_c(stop.clone()));

    stop
}

/// Keeps listening and does one task after another. The user approves each task and anything risky.
async fn listen(groq: &GroqClient, options: Options, log: &Log) -> Result<()> {
    log.say("Loading the speech model...");
    let mut ears = Ears::open()?;

    explain(options, log);
    log.say("Your voice is turned into text on this Mac and never sent. Only your tasks are.");
    log.say("\nSay \"Computer\" and then a task, such as: Computer, open TextEdit.");
    log.say("Say \"Computer, stop\" to stop a task, or \"Computer, goodbye\" to finish.");

    let mut earlier_tasks = Vec::new();

    loop {
        log.say("\nListening...");
        let task = tokio::select! {
            task = next_task(&mut ears, |answer| log.say(answer)) => task?,
            _ = tokio::signal::ctrl_c() => None,
        };
        let Some(task) = task else { break };

        let stop = StopButton::default();
        let ctrl_c = tokio::spawn(stop_on_ctrl_c(stop.clone()));
        let work = run(groq, &task, options, History::after(&earlier_tasks), false, log, &stop);
        let (result, goodbye) = while_listening(&mut ears, &stop, work).await;
        // Each task counts its own presses, so an old one mustn't force the program to end.
        ctrl_c.abort();
        // One failed task is no reason to stop listening.
        let words = result.unwrap_or_else(|error| {
            if stop.is_pressed() {
                return "Stopped".to_string();
            }
            log.say(format!("Error: {error:#}"));
            format!("That didn't work. {error}")
        });
        earlier_tasks.push(format!("{task} ({words})"));
        if let Err(error) = ears.while_covered(|| say(&words)) {
            log.say(format!("{error:#}"));
        }
        if goodbye {
            break;
        }
    }
    log.say("Goodbye");

    Ok(())
}

/// Does one task and returns its result in words.
async fn run(
    groq: &GroqClient,
    goal: &str,
    options: Options,
    history: History,
    speak: bool,
    log: &Log,
    stop: &StopButton,
) -> Result<String> {
    log.say(format!("Goal: {goal}"));
    explain(options, log);

    let result = run_task(groq, goal, options, history, stop, |event| log.say(event)).await;

    if let Ok(outcome) = &result {
        log.say(format!("\n{outcome}"));
    }

    log.say(format!("\nUsed {}\n{}", groq.usage(), groq.allowance()));

    let words = match &result {
        Ok(outcome) => outcome.to_string(),
        Err(_) => "Something went wrong. Check the terminal.".to_string(),
    };
    show_notification(&words, log);

    if speak {
        // Losing the voice shouldn't hide the real result.
        if let Err(error) = say(&words) {
            log.say(format!("{error:#}"));
        }
    }

    result.map(|_| words)
}

/// Only an extra, so failing to show it changes nothing.
fn show_notification(text: &str, log: &Log) {
    if let Err(error) = notify(text) {
        log.say(format!("{error:#}"));
    }
}

/// Says what will be sent to Groq, when the user is asked, and how to stop.
fn explain(options: Options, log: &Log) {
    explain_sending(options.mode, log);
    log.say(match options.asking {
        Asking::Once => "You allow the task once. I'll ask again before anything that looks risky.",
        Asking::EveryStep => "I'll ask you before every action.",
    });
    log.say("To stop: choose Stop, push the mouse into the top-left corner, or press Ctrl+C here.");
}

fn explain_sending(mode: Mode, log: &Log) {
    match mode {
        Mode::Vision => {
            log.say("Each step sends a screenshot of your main screen and the text on it to Groq.");
        }
        Mode::TextOnly => {
            log.say("Each step sends the text on your main screen to Groq, but no screenshots.");
        }
    }
}

/// Runs benchmark tasks one after another. The user approves each task and anything risky.
async fn bench(groq: &GroqClient, name: Option<&str>, options: Options, log: &Log) -> Result<()> {
    let tasks = load_tasks(name)?;
    let results = Path::new(RESULTS_FILE);

    explain(options, log);
    log.say("Allow the task and every sensible action. The time you take to answer isn't counted.");

    let stop = stop_button();

    for task in tasks {
        let task = task.with_code(new_code());
        log.say(format!("\n=== {} ===\nFirst: {}\nGoal:  {}\n", task.name, task.prepare, task.goal));
        if !wait_until_prepared(&task, &stop, log)? {
            break;
        }

        let Some(record) = run_once(groq, &task, options, &stop, |event| log.say(event)).await? else {
            log.say("\nStopped by you, so this run wasn't saved");
            break;
        };
        record::save(&record, results)?;
        let verdict = match &record.problem {
            None => format!("Passed in {:.1}s", record.seconds),
            Some(problem) => format!("Not passed: {problem}"),
        };
        log.say(format!("\n{verdict}"));
        show_notification(&format!("{}: {verdict}", task.name), log);
    }

    log.say(format!("\n{}\n\n{}", to_table(&record::load(results)?), groq.allowance()));

    Ok(())
}

/// Returns false if the user wants to finish instead.
fn wait_until_prepared(task: &Task, stop: &StopButton, log: &Log) -> Result<bool> {
    loop {
        log.say("Press Enter here to start, or type q and Enter to finish.");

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
        log.say(format!("{} is still open. Quit it with Command+Q first.", open.join(" and ")));
    }
}

/// The first Ctrl+C stops the task tidily. A second one ends the program at once.
async fn stop_on_ctrl_c(stop: StopButton) {
    if tokio::signal::ctrl_c().await.is_ok() {
        println!("\nStopping... press Ctrl+C again to force it.");
        stop.press();
    }
    if tokio::signal::ctrl_c().await.is_ok() {
        // Ends at once, without the usual tidying up. Whisper crashes if that happens mid-sentence.
        // SAFETY: a plain system call that never returns.
        unsafe { libc::_exit(130) };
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
