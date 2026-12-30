use super::{
    allowance::Allowance,
    error::{GroqError, MAX_WAIT},
    usage::Usage,
};
use anyhow::{Context, Result};
use base64::{Engine, prelude::BASE64_STANDARD};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use reqwest::{
    Response,
    header::RETRY_AFTER,
    multipart::{Form, Part},
};
use std::{
    cell::{Cell, RefCell},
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

/// What to do when Groq says to wait.
#[derive(Clone, Copy)]
pub struct Patience<'a> {
    /// Rather give up than wait longer than this.
    pub max_wait: Duration,
    /// Called with the number of seconds each time a request has to wait.
    pub on_wait: &'a dyn Fn(u64),
}

/// Holds one HTTP client so every request can reuse the same connection.
pub struct GroqClient {
    http: reqwest::Client,
    api_key: String,
    model: String,
    vision_model: String,
    speech_model: String,
    usage: Cell<Usage>,
    allowance: RefCell<Allowance>,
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
            allowance: RefCell::default(),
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

    pub fn allowance(&self) -> Allowance {
        self.allowance.borrow().clone()
    }

    fn note_allowance(&self, model: &str, response: &Response) {
        let header = |name| response.headers().get(name).and_then(|value| value.to_str().ok());

        // Despite their short names, Groq documents these two as daily numbers.
        self.allowance.borrow_mut().update(
            model,
            header("x-ratelimit-remaining-requests"),
            header("x-ratelimit-limit-requests"),
        );
    }

    /// Asks a question and returns the answer as plain text.
    pub async fn ask(&self, prompt: &str) -> Result<String> {
        self.send(json!({
            "model": self.model,
            "messages": [{ "role": "user", "content": prompt }]
        }), Patience { max_wait: MAX_WAIT, on_wait: &|_| {} })
        .await
    }

    /// Asks for JSON and converts the answer into the Rust type `T`.
    pub async fn ask_json<T: DeserializeOwned>(
        &self,
        system: &str,
        prompt: &str,
        patience: Patience<'_>,
    ) -> Result<T> {
        let answer = self
            .send(json!({
                "model": self.model,
                "response_format": { "type": "json_object" },
                "messages": [
                    { "role": "system", "content": system },
                    { "role": "user", "content": prompt }
                ]
            }), patience)
            .await?;

        parse_json(&answer)
    }

    /// Like `ask_json`, but also shows the AI a JPEG image.
    pub async fn ask_json_about_image<T: DeserializeOwned>(
        &self,
        system: &str,
        prompt: &str,
        jpeg: &[u8],
        patience: Patience<'_>,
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
            }), patience)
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

    async fn send(&self, body: Value, patience: Patience<'_>) -> Result<String> {
        let answer = self.post_with_retries(&body, patience).await?;

        let content = answer["choices"][0]["message"]["content"]
            .as_str()
            .context("Groq's reply had no text in it")?;

        Ok(content.to_string())
    }

    async fn post_with_retries(&self, body: &Value, patience: Patience<'_>) -> Result<Value> {
        let mut attempt = 1;

        loop {
            let started = Instant::now();
            let response = self
                .http
                .post(URL)
                .bearer_auth(&self.api_key)
                .json(body)
                .send()
                .await
                .context("Could not reach Groq")?;

            self.note_allowance(body["model"].as_str().unwrap_or_default(), &response);

            let error = match read_reply(response).await {
                Ok(reply) => {
                    // Only the last try counts, because waiting isn't the model's fault.
                    let mut usage = self.usage.get();
                    usage.add(&reply, started.elapsed());
                    self.usage.set(usage);

                    return Ok(reply);
                }
                Err(error) => error,
            };
            let wait = error.downcast_ref().and_then(|error| wait_time(error, attempt));
            let Some(wait) = wait.filter(|wait| attempt < MAX_TRIES && *wait <= patience.max_wait) else {
                return Err(error);
            };

            (patience.on_wait)(wait.as_secs_f64().ceil() as u64);
            sleep(wait).await;
            attempt += 1;
        }
    }
}

/// Reads the JSON Groq sent back, or why it refused.
async fn read_reply(response: Response) -> Result<Value> {
    let status = response.status();
    let retry_after = response.headers().get(RETRY_AFTER).cloned();
    let body = response.text().await?;

    if !status.is_success() {
        let retry_after = retry_after.as_ref().and_then(|value| value.to_str().ok());
        return Err(GroqError::new(status, retry_after, &body).into());
    }

    Ok(serde_json::from_str(&body)?)
}

/// Uses the wait Groq asks for, or else 1s, 2s, 4s. `None` means waiting won't help.
fn wait_time(error: &GroqError, attempt: u32) -> Option<Duration> {
    match error {
        GroqError::Busy(asked) => {
            Some(asked.unwrap_or(Duration::from_secs(1 << (attempt - 1))).min(MAX_WAIT))
        }
        _ => None,
    }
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
    fn waits_as_long_as_groq_asks() {
        let asked = GroqError::Busy(Some(Duration::from_secs(48)));

        assert_eq!(wait_time(&asked, 1), Some(Duration::from_secs(48)));
        assert_eq!(wait_time(&GroqError::Busy(None), 3), Some(Duration::from_secs(4)));
        assert_eq!(wait_time(&GroqError::BadKey, 1), None);
        assert_eq!(wait_time(&GroqError::DailyLimit(None), 1), None);
    }

    #[test]
    fn a_bad_answer_is_shown_in_the_error() {
        let error = parse_json::<Decision>("Sure, I can help!").unwrap_err();

        assert!(error.to_string().contains("Sure, I can help!"));
    }
}
