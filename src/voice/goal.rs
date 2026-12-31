use super::microphone::record_speech;
use crate::{
    inference::groq::GroqClient,
    safety::confirm::{Answer, ask_user},
};
use anyhow::{Result, bail};

/// Listens once and returns what was said, without checking it.
pub async fn listen_once(groq: &GroqClient) -> Result<String> {
    let recording = record_speech()?;
    let text = groq.transcribe(recording.to_wav()?).await?;

    if !has_words(&text) {
        bail!("I couldn't make out any words");
    }

    Ok(text)
}

/// Listens for a goal and checks it was heard correctly. `None` means the user chose to stop.
pub async fn listen_for_goal(groq: &GroqClient) -> Result<Option<String>> {
    println!("Your recording is sent to Groq to be turned into text.");

    loop {
        println!("Listening... say what you want done, then pause.");
        let recording = record_speech()?;

        println!("Heard {:.1}s, reading it...", recording.length().as_secs_f64());
        let text = groq.transcribe(recording.to_wav()?).await?;

        if !has_words(&text) {
            println!("I couldn't make out any words.");
            continue;
        }
        println!("Heard: {text}");

        // Speech is easy to mishear, so never start on it without checking.
        match ask_user(&format!("I heard:\n\n{text}\n\nAllow starts this. Skip lets you say it again.")).await? {
            Answer::Allow => return Ok(Some(text)),
            Answer::Skip => continue,
            Answer::Stop => return Ok(None),
        }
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
