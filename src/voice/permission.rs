use anyhow::{Context, Result, bail};
use block2::RcBlock;
use objc2::runtime::Bool;
use objc2_av_foundation::{AVAuthorizationStatus, AVCaptureDevice, AVMediaTypeAudio};
use std::{process::Command, sync::mpsc, time::Duration};

const SETTINGS: &str = "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone";
const TIME_TO_ANSWER: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Microphone {
    Allowed,
    NotAskedYet,
    Blocked,
}

/// Checks without showing anything.
pub fn check_microphone() -> Result<Microphone> {
    // SAFETY: reads a constant that macOS sets up before the program starts.
    let audio = unsafe { AVMediaTypeAudio }.context("This Mac has no microphone support")?;
    // SAFETY: `audio` is one of the kinds this accepts.
    let status = unsafe { AVCaptureDevice::authorizationStatusForMediaType(audio) };

    Ok(match status {
        AVAuthorizationStatus::Authorized => Microphone::Allowed,
        AVAuthorizationStatus::NotDetermined => Microphone::NotAskedYet,
        _ => Microphone::Blocked,
    })
}

/// Makes sure we may use the microphone, asking the user if needed. Without permission, macOS
/// doesn't report an error: it sends silence, which looks like nobody is speaking.
pub fn ensure_microphone() -> Result<()> {
    let state = match check_microphone()? {
        Microphone::NotAskedYet => ask()?,
        state => state,
    };
    if state == Microphone::Allowed {
        return Ok(());
    }

    // macOS only asks once, so after a no the user has to change it here.
    Command::new("/usr/bin/open").arg(SETTINGS).status().ok();
    bail!(
        "macOS is blocking the microphone. In the settings window that just opened, turn on the app \
         you run this from ({}), then quit and reopen that app",
        this_terminal()
    );
}

fn ask() -> Result<Microphone> {
    println!("macOS will ask whether this app may use the microphone. Choose Allow.");

    // The answer arrives on another thread.
    let (sender, receiver) = mpsc::channel();
    let answered = RcBlock::new(move |allowed: Bool| {
        sender.send(allowed.as_bool()).ok();
    });
    // SAFETY: as above, and the block only sends a value to a channel, which any thread may do.
    unsafe {
        let audio = AVMediaTypeAudio.context("This Mac has no microphone support")?;
        AVCaptureDevice::requestAccessForMediaType_completionHandler(audio, &answered);
    }

    match receiver.recv_timeout(TIME_TO_ANSWER) {
        Ok(true) => Ok(Microphone::Allowed),
        Ok(false) => Ok(Microphone::Blocked),
        Err(_) => bail!("There was no answer about the microphone"),
    }
}

/// The permission belongs to the app the terminal is in, not to RustDive.
fn this_terminal() -> String {
    match std::env::var("TERM_PROGRAM").as_deref() {
        Ok("Apple_Terminal") => "Terminal".to_string(),
        Ok("vscode") => "your code editor".to_string(),
        Ok(name) if !name.is_empty() => name.to_string(),
        _ => "your terminal".to_string(),
    }
}
