use super::message::{Job, Message, Request};
use crate::{
    agent::{event::Outcome, task::{Options, run_task}},
    inference::groq::GroqClient,
    memory::history::History,
    safety::{approval::Asking, stop::StopButton},
    voice::goal::listen_once,
};
use anyhow::{Context, Result};
use std::{
    io::{self, BufRead, Write},
    thread,
};

/// Does one job for the desktop window: reads it from standard input and writes messages to
/// standard output. Must run on the main thread, because macOS needs that for some key presses.
pub async fn run_worker() {
    let last_message = do_job().await.unwrap_or_else(|error| Message::Failed(format!("{error:#}")));

    send(&last_message);
}

async fn do_job() -> Result<Message> {
    let mut line = String::new();
    io::stdin().read_line(&mut line)?;
    let job: Job = serde_json::from_str(&line).context("The window sent something unexpected")?;

    let stop = StopButton::default();
    stop_when_window_says(stop.clone());

    let groq = match job.api_key {
        Some(key) => GroqClient::with_key(key)?,
        None => GroqClient::from_env()?,
    };

    match job.request {
        Request::Listen => Ok(Message::Heard(listen_once(&groq).await?)),
        Request::Run { goal, mode } => {
            let options = Options { mode, asking: Asking::Once };
            let report = |event| send(&Message::Event(event));
            let result = run_task(&groq, &goal, options, History::default(), &stop, report).await;
            send(&Message::Usage(format!("{}. {}", groq.usage(), groq.allowance())));

            Ok(match result {
                Ok(Outcome::Finished(summary)) => Message::Finished(summary),
                Ok(Outcome::StoppedByUser) => Message::Stopped,
                Err(_) if stop.is_pressed() => Message::Stopped,
                Err(error) => return Err(error),
            })
        }
    }
}

/// Anything more on standard input means stop. So does it closing, which happens if the window
/// quits or crashes, so the agent can never carry on alone.
fn stop_when_window_says(stop: StopButton) {
    thread::spawn(move || {
        io::stdin().lock().read_line(&mut String::new()).ok();
        stop.press();
    });
}

fn send(message: &Message) {
    // Messages are plain data, so they always convert. If the window is gone, nobody is listening.
    if let Ok(json) = serde_json::to_string(message) {
        let mut output = io::stdout().lock();
        writeln!(output, "{json}").and_then(|()| output.flush()).ok();
    }
}
