use super::{local::LocalReader, microphone::record_speech, recording::Recording};
use crate::{
    inference::groq::GroqClient,
    safety::{
        approval::Asking,
        confirm::{Answer, ask_user},
    },
};
use anyhow::{Result, bail};

/// Listens once and returns what was said, without checking it.
pub async fn listen_once(groq: &GroqClient) -> Result<String> {
    let recording = record_speech()?;
    let text = to_text(groq, &recording).await?;

    if !has_words(&text) {
        bail!("I couldn't make out any words");
    }

    Ok(text)
}

/// Listens for a goal and checks it was heard correctly, unless the user never wants to be asked. `None` means the user chose to stop.
pub async fn listen_for_goal(groq: &GroqClient, asking: Asking) -> Result<Option<String>> {
    if LocalReader::is_available() {
        println!("Your recording is turned into text on this Mac and never sent.");
    } else {
        println!("Your recording is sent to Groq to be turned into text.");
    }

    loop {
        println!("Listening... say what you want done, then pause.");
        let recording = record_speech()?;

        println!("Heard {:.1}s, reading it...", recording.length().as_secs_f64());
        let text = to_text(groq, &recording).await?;

        if !has_words(&text) {
            println!("I couldn't make out any words.");
            continue;
        }
        println!("Heard: {text}");

        if asking == Asking::Never {
            return Ok(Some(text));
        }
        // Speech is easy to mishear, so never start on it without checking.
        match ask_user(&format!("I heard:\n\n{text}\n\nAllow starts this. Skip lets you say it again.")).await? {
            Answer::Allow => return Ok(Some(text)),
            Answer::Skip => continue,
            Answer::Stop | Answer::AskEachStep => return Ok(None),
        }
    }
}

/// Uses the model on this Mac if it's there. Groq only allows 100 recordings a day.
async fn to_text(groq: &GroqClient, recording: &Recording) -> Result<String> {
    if LocalReader::is_available() {
        LocalReader::load()?.read(recording)
    } else {
        groq.transcribe(recording.to_wav()?).await
    }
}

fn has_words(text: &str) -> bool {
    text.chars().any(char::is_alphanumeric)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_is_not_a_goal() {
        assert!(has_words("Open TextEdit."));
        assert!(has_words("टेक्स्ट खोलो"));
        assert!(!has_words(""));
        assert!(!has_words(" ... "));
    }
}
