mod agent;
mod capture;
mod executor;
mod inference;
mod memory;
mod safety;

use anyhow::Result;
use inference::groq::GroqClient;

#[tokio::main]
async fn main() -> Result<()> {
    dotenvy::dotenv().ok();

    let groq = GroqClient::from_env()?;

    println!("Asking Groq...");

    let answer = groq.ask("Explain Rust in one sentence.").await?;

    println!("{answer}");

    Ok(())
}
