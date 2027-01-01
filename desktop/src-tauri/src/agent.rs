//! Starts and stops the agent, which runs as a separate copy of this program.

use crate::api_key::saved_key;
use rustdive::worker::message::{Job, Message, Request};
use std::{
    env,
    io::{BufRead, BufReader, Write},
    os::unix::process::CommandExt,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::{Mutex, MutexGuard, PoisonError},
    thread,
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager, State};

pub const WORKER_FLAG: &str = "--worker";
/// How long macOS needs to hide our window and bring the previous app back.
const TIME_TO_HIDE: Duration = Duration::from_millis(500);
const TIME_TO_STOP_TIDILY: Duration = Duration::from_millis(700);

/// The agent that is working now, if any.
#[derive(Default)]
pub struct Agent(Mutex<Option<Running>>);

struct Running {
    child: Child,
    /// Closing this tells the agent to stop. `None` means we already have.
    stdin: Option<ChildStdin>,
}

impl Agent {
    fn lock(&self) -> MutexGuard<'_, Option<Running>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[tauri::command]
pub async fn start(app: AppHandle, agent: State<'_, Agent>, request: Request) -> Result<(), String> {
    const BUSY: &str = "The agent is already busy";
    if agent.lock().is_some() {
        return Err(BUSY.to_string());
    }

    // Otherwise the agent would look at our own window instead of the app you want to use.
    if matches!(request, Request::Run { .. }) {
        app.hide().ok();
        tokio::time::sleep(TIME_TO_HIDE).await;
    }

    let job = Job { api_key: saved_key(), request };

    let mut running = agent.lock();
    if running.is_some() {
        return Err(BUSY.to_string());
    }

    let (worker, stdout) = launch(&job).map_err(|error| {
        app.show().ok();
        format!("Could not start the agent: {error}")
    })?;
    *running = Some(worker);

    thread::spawn(move || pass_on_messages(&app, stdout));

    Ok(())
}

/// Asks the agent to stop, then forces it if it hasn't.
#[tauri::command]
pub async fn stop(app: AppHandle) {
    let asked = {
        let agent = app.state::<Agent>();
        let mut running = agent.lock();
        running.as_mut().and_then(|worker| worker.stdin.take().map(|_| worker.child.id()))
    };
    let Some(id) = asked else { return };

    tokio::time::sleep(TIME_TO_STOP_TIDILY).await;

    // Holding the lock guarantees the process hasn't been cleaned up and its number reused.
    if let Some(worker) = app.state::<Agent>().lock().as_ref()
        && worker.child.id() == id
    {
        // SAFETY: a plain system call. The group holds only the agent and any pop-up it opened.
        unsafe { libc::killpg(id as libc::pid_t, libc::SIGKILL) };
    }
}

fn launch(job: &Job) -> std::io::Result<(Running, ChildStdout)> {
    let mut child = Command::new(env::current_exe()?)
        .arg(WORKER_FLAG)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        // Its own group, so stopping it also closes any pop-up it opened.
        .process_group(0)
        .spawn()?;

    let mut stdin = child.stdin.take().expect("stdin was piped");
    let stdout = child.stdout.take().expect("stdout was piped");
    writeln!(stdin, "{}", serde_json::to_string(job)?)?;

    Ok((Running { child, stdin: Some(stdin) }, stdout))
}

/// Sends the agent's messages to the page until the agent ends.
fn pass_on_messages(app: &AppHandle, stdout: ChildStdout) {
    let mut last = None;

    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
        match serde_json::from_str(&line) {
            Ok(
                message @ (Message::Event(_)
                | Message::Usage(_)
                | Message::Listening
                | Message::Hint(_)
                | Message::TaskDone { .. }),
            ) => show(app, &message),
            // The window stays hidden between spoken tasks, so the user's own app stays in front.
            Ok(message @ Message::Task(_)) => {
                app.hide().ok();
                show(app, &message);
            }
            // Keep the final message until the agent has really gone, so a new task can start.
            Ok(message) => last = Some(message),
            Err(_) => eprintln!("Unexpected line from the agent"),
        }
    }

    let was_stopped = {
        let agent = app.state::<Agent>();
        let mut running = agent.lock();
        let worker = running.take();
        worker.is_some_and(|mut worker| {
            worker.child.wait().ok();
            worker.stdin.is_none()
        })
    };

    let last = match last {
        _ if was_stopped => Message::Stopped,
        Some(message) => message,
        None => Message::Failed("The agent ended unexpectedly".to_string()),
    };
    show(app, &last);
    app.show().ok();
}

fn show(app: &AppHandle, message: &Message) {
    // This only fails if the window has closed, and then there is nobody to tell.
    app.emit("agent", message).ok();
}
