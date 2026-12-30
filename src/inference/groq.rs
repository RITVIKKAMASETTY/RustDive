use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::{env, time::Duration};

const URL: &str = "https://api.groq.com/openai/v1/chat/completions";
const DEFAULT_MODEL: &str = "openai/gpt-oss-20b";

pub async fn ask_groq(prompt: &str) -> Result<String> {
    let api_key = env::var("GROQ_API_KEY").context("GROQ_API_KEY is missing from .env")?;
    let model = env::var("GROQ_MODEL").unwrap_or_else(|_| DEFAULT_MODEL.to_string());

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()?;

    let response = client
        .post(URL)
        .bearer_auth(api_key)
        .json(&json!({
            "model": model,
            "messages": [{ "role": "user", "content": prompt }]
        }))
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
