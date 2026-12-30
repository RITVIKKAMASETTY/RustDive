use super::usage::Usage;
use anyhow::{Context, Result, bail};
use base64::{Engine, prelude::BASE64_STANDARD};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use reqwest::{
    Response, StatusCode,
    header::RETRY_AFTER,
    multipart::{Form, Part},
};
use std::{
    cell::Cell,
    env,
    time::{Duration, Instant},
};
use tokio::time::sleep;

const URL: &str = "https://api.groq.com/openai/v1/chat/completions";
const SPEECH_URL: &str = "https://api.groq.com/openai/v1/audio/transcriptions";
const MODELS_URL: &str = "https://api.groq.com/openai/v1/models";
const DEFAULT_MODEL: &str = "openai/gpt-oss-20b";
const DEFAULT_VISION_MODEL: &str = "qwen/qwen3.8-27b";
const DEFAULT_SPEECH_MODEL: &str = "whisper-large-v3-turbo";

const MAX_TRIES: u32 = 3;
const MAX_WAIT: Duration = Duration::from_secs(30);

/// Holds one HTTP client so every request can reuse the same connection.
pub struct GroqClient {
    http: reqwest::Client,
    api_key: String,
    model: String,
    vision_model: String,
    speech_model: String,
    usage: Cell<Usage>,
}

impl GroqClient {
    pub fn from_env() -> Result<Self> {
        Self::with_key(env::var("GROQ_API_KEY").context("GROQ_API_KEY is missing from .env")?)
    }

    pub fn with_key(api_key: String) -> Result<Self> {
        Ok(Self {
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(30))
                .build()?,
            api_key,
            model: env::var("GROQ_MODEL").unwrap_or_else(|_| DEFAULT_MODEL.to_string()),
            vision_model: env::var("GROQ_VISION_MODEL")
                .unwrap_or_else(|_| DEFAULT_VISION_MODEL.to_string()),
            speech_model: env::var("GROQ_SPEECH_MODEL")
                .unwrap_or_else(|_| DEFAULT_SPEECH_MODEL.to_string()),
            usage: Cell::default(),
        })
    }

    /// The model that answers questions with or without a picture.
    pub fn model(&self, with_picture: bool) -> &str {
        if with_picture { &self.vision_model } else { &self.model }
    }

    /// The models this program will use, and what for.
    pub fn chosen_models(&self) -> [(&'static str, &str); 3] {
        [("Text", &self.model), ("Vision", &self.vision_model), ("Speech", &self.speech_model)]
    }

    /// Asks Groq which models this key can use. Free, and sends nothing but the key.
    pub async fn available_models(&self) -> Result<Vec<String>> {
        let response = self
            .http
            .get(MODELS_URL)
            .bearer_auth(&self.api_key)
            .send()
            .await
            .context("Could not reach Groq")?;
        let reply = read_reply(response).await?;
        let models = reply["data"].as_array().context("Groq sent no list of models")?;

        Ok(models.iter().filter_map(|model| model["id"].as_str().map(str::to_string)).collect())
    }

    pub fn usage(&self) -> Usage {
        self.usage.get()
    }

    /// Asks a question and returns the answer as plain text.
    pub async fn ask(&self, prompt: &str) -> Result<String> {
        self.send(json!({
            "model": self.model,
            "messages": [{ "role": "user", "content": prompt }]
        }))
        .await
    }

    /// Asks for JSON and converts the answer into the Rust type `T`.
    pub async fn ask_json<T: DeserializeOwned>(&self, system: &str, prompt: &str) -> Result<T> {
        let answer = self
            .send(json!({
                "model": self.model,
                "response_format": { "type": "json_object" },
                "messages": [
                    { "role": "system", "content": system },
                    { "role": "user", "content": prompt }
                ]
            }))
            .await?;

        parse_json(&answer)
    }

    /// Like `ask_json`, but also shows the AI a JPEG image.
    pub async fn ask_json_about_image<T: DeserializeOwned>(
        &self,
        system: &str,
        prompt: &str,
        jpeg: &[u8],
    ) -> Result<T> {
        let image_url = format!("data:image/jpeg;base64,{}", BASE64_STANDARD.encode(jpeg));

        let answer = self
            .send(json!({
                "model": self.vision_model,
                "response_format": { "type": "json_object" },
                "messages": [
                    { "role": "system", "content": system },
                    { "role": "user", "content": [
                        { "type": "text", "text": prompt },
                        { "type": "image_url", "image_url": { "url": image_url } }
                    ]}
                ]
            }))
            .await?;

        parse_json(&answer)
    }

    /// Turns a WAV recording into text.
    pub async fn transcribe(&self, wav: Vec<u8>) -> Result<String> {
        let file = Part::bytes(wav).file_name("speech.wav").mime_str("audio/wav")?;
        let form = Form::new()
            .part("file", file)
            .text("model", self.speech_model.clone())
            .text("response_format", "json");

        let response = self
            .http
            .post(SPEECH_URL)
            .bearer_auth(&self.api_key)
            .multipart(form)
            .send()
            .await
            .context("Could not reach Groq")?;

        let reply = read_reply(response).await?;
        let text = reply["text"].as_str().context("Groq's reply had no text in it")?;

        Ok(text.trim().to_string())
    }

    async fn send(&self, body: Value) -> Result<String> {
        let started = Instant::now();
        let response = self.post_with_retries(&body).await?;
        let answer = read_reply(response).await?;

        let mut usage = self.usage.get();
        usage.add(&answer, started.elapsed());
        self.usage.set(usage);

        let content = answer["choices"][0]["message"]["content"]
            .as_str()
            .context("Groq's reply had no text in it")?;

        Ok(content.to_string())
    }

    async fn post_with_retries(&self, body: &Value) -> Result<Response> {
        let mut attempt = 1;

        loop {
            let response = self
                .http
                .post(URL)
                .bearer_auth(&self.api_key)
                .json(body)
                .send()
                .await
                .context("Could not reach Groq")?;

            let status = response.status();
            if attempt == MAX_TRIES || !is_temporary(status) {
                return Ok(response);
            }

            let retry_after = response
                .headers()
                .get(RETRY_AFTER)
                .and_then(|value| value.to_str().ok());
            let Some(wait) = wait_time(retry_after, attempt) else {
                return Ok(response);
            };

            eprintln!("  Groq is busy ({status}), trying again in {:.1}s", wait.as_secs_f64());
            sleep(wait).await;
            attempt += 1;
        }
    }
}

/// Reads the JSON Groq sent back, or its explanation of what went wrong.
async fn read_reply(response: Response) -> Result<Value> {
    let status = response.status();
    let body = response.text().await?;

    if !status.is_success() {
        bail!("Groq returned {status}: {body}");
    }

    Ok(serde_json::from_str(&body)?)
}

/// Being too fast or a problem on Groq's side can fix itself. A wrong key can't.
fn is_temporary(status: StatusCode) -> bool {
    status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error()
}

/// Uses the wait Groq asks for, or else 1s, 2s, 4s. `None` means it's too long to be worth it.
fn wait_time(retry_after: Option<&str>, attempt: u32) -> Option<Duration> {
    let asked = retry_after
        .and_then(|seconds| seconds.trim().parse::<f64>().ok())
        .and_then(|seconds| Duration::try_from_secs_f64(seconds).ok());

    let wait = asked.unwrap_or(Duration::from_secs(1 << (attempt - 1)));

    (wait <= MAX_WAIT).then_some(wait)
}

fn parse_json<T: DeserializeOwned>(answer: &str) -> Result<T> {
    serde_json::from_str(answer).with_context(|| format!("The AI's reply was not usable: {answer}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::action::{Action, Decision};

    #[test]
    fn json_answer_becomes_a_decision() {
        let answer = r#"{"reason": "Finished", "action": {"type": "done", "summary": "ok"}}"#;
        let decision: Decision = parse_json(answer).unwrap();

        assert_eq!(decision.action, Action::Done { summary: "ok".to_string() });
    }

    #[test]
    fn only_retries_temporary_problems() {
        assert!(is_temporary(StatusCode::TOO_MANY_REQUESTS));
        assert!(is_temporary(StatusCode::SERVICE_UNAVAILABLE));
        assert!(!is_temporary(StatusCode::UNAUTHORIZED));
        assert!(!is_temporary(StatusCode::OK));
    }

    #[test]
    fn waits_as_long_as_groq_asks_within_reason() {
        assert_eq!(wait_time(Some("7"), 1), Some(Duration::from_secs(7)));
        assert_eq!(wait_time(None, 1), Some(Duration::from_secs(1)));
        assert_eq!(wait_time(Some("soon"), 3), Some(Duration::from_secs(4)));
        assert_eq!(wait_time(Some("3600"), 1), None);
    }

    #[test]
    fn a_bad_answer_is_shown_in_the_error() {
        let error = parse_json::<Decision>("Sure, I can help!").unwrap_err();

        assert!(error.to_string().contains("Sure, I can help!"));
    }
}
