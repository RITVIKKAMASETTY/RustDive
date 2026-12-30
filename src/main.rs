mod agent;
mod capture;
mod executor;
mod inference;

use anyhow::Result;

#[tokio::main]
async fn main() -> Result<()> {
    dotenvy::dotenv().ok();

    println!("Asking Groq...");

    let answer = inference::groq::ask_groq("Explain Rust in one sentence.").await?;

    println!("{answer}");

    Ok(())
}
