use anyhow::{Context, Result, bail};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::{env, time::Duration};

const URL: &str = "https://api.groq.com/openai/v1/chat/completions";
const DEFAULT_MODEL: &str = "openai/gpt-oss-20b";

/// Holds one HTTP client so every request can reuse the same connection.
pub struct GroqClient {
    http: reqwest::Client,
    api_key: String,
    model: String,
}

impl GroqClient {
    pub fn from_env() -> Result<Self> {
        Ok(Self {
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(30))
                .build()?,
            api_key: env::var("GROQ_API_KEY").context("GROQ_API_KEY is missing from .env")?,
            model: env::var("GROQ_MODEL").unwrap_or_else(|_| DEFAULT_MODEL.to_string()),
        })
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

    async fn send(&self, body: Value) -> Result<String> {
        let response = self
            .http
            .post(URL)
            .bearer_auth(&self.api_key)
            .json(&body)
            .send()
            .await
            .context("Could not reach Groq")?;

        let status = response.status();
        let body = response.text().await?;

        if !status.is_success() {
            bail!("Groq returned {status}: {body}");
        }

        let answer: Value = serde_json::from_str(&body)?;

        let content = answer["choices"][0]["message"]["content"]
            .as_str()
            .context("Groq's reply had no text in it")?;

        Ok(content.to_string())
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
    fn a_bad_answer_is_shown_in_the_error() {
        let error = parse_json::<Decision>("Sure, I can help!").unwrap_err();

        assert!(error.to_string().contains("Sure, I can help!"));
    }
}
