use super::message::{Job, Message, Request};
use crate::{
    agent::{event::Outcome, task::{Options, run_task}},
    inference::groq::GroqClient,
    memory::history::History,
    safety::stop::StopButton,
    voice::{
        assistant::{next_task, while_listening},
        ears::Ears,
        goal::listen_once,
        speak::speak,
    },
};
use anyhow::{Context, Result};
use std::{
    io::{self, BufRead, Write},
    thread,
    time::Duration,
};

/// How long the window needs to hide, so the agent doesn't look at it.
const TIME_TO_HIDE: Duration = Duration::from_millis(500);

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
        Request::KeepListening { mode, asking } => {
            keep_listening(&groq, Options { mode, asking }, &stop).await?;
            Ok(Message::Finished("Stopped listening".to_string()))
        }
        Request::Run { goal, mode, asking } => {
            let options = Options { mode, asking };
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

/// Does one spoken task after another, until the user says goodbye or `quit` is pressed.
async fn keep_listening(groq: &GroqClient, options: Options, quit: &StopButton) -> Result<()> {
    let mut ears = Ears::open()?;
    let mut earlier_tasks = Vec::new();

    loop {
        send(&Message::Listening);
        let task = tokio::select! {
            task = next_task(&mut ears, |answer| send(&Message::Hint(answer.to_string()))) => task?,
            () = quit.wait_until_pressed() => None,
        };
        let Some(task) = task else { return Ok(()) };
        send(&Message::Task(task.clone()));
        tokio::time::sleep(TIME_TO_HIDE).await;

        // Saying "Computer, stop" ends only this task, so it needs its own button.
        let stop = StopButton::default();
        let history = History::after(&earlier_tasks);
        let work = run_task(groq, &task, options, history, &stop, |event| send(&Message::Event(event)));
        let (result, goodbye) = tokio::select! {
            ended = while_listening(&mut ears, &stop, work) => ended,
            () = quit.wait_until_pressed() => return Ok(()),
        };
        send(&Message::Usage(format!("{}. {}", groq.usage(), groq.allowance())));

        let good = matches!(result, Ok(Outcome::Finished(_)));
        let text = match result {
            Ok(Outcome::Finished(summary)) => summary,
            Ok(Outcome::StoppedByUser) => "Stopped".to_string(),
            Err(_) if stop.is_pressed() => "Stopped".to_string(),
            Err(error) => format!("That didn't work. {error:#}"),
        };
        earlier_tasks.push(format!("{task} ({text})"));
        send(&Message::TaskDone { good, text: text.clone() });
        // Only an extra: the window shows the result too.
        ears.while_covered(|| speak(&text)).ok();

        if goodbye {
            return Ok(());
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
