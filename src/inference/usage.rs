use serde_json::Value;
use std::{fmt, time::Duration};

/// Adds up what the AI requests cost, so different approaches can be compared.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Usage {
    requests: u32,
    input_tokens: u64,
    output_tokens: u64,
    time: Duration,
}

impl Usage {
    /// Adds one answered request, using the token counts in Groq's reply.
    pub fn add(&mut self, reply: &Value, time: Duration) {
        self.requests += 1;
        self.input_tokens += reply["usage"]["prompt_tokens"].as_u64().unwrap_or(0);
        self.output_tokens += reply["usage"]["completion_tokens"].as_u64().unwrap_or(0);
        self.time += time;
    }
}

impl fmt::Display for Usage {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let average = self.time.as_secs_f64() / f64::from(self.requests.max(1));

        write!(
            f,
            "{} AI requests, {} tokens in, {} tokens out, {average:.1}s each on average",
            self.requests, self.input_tokens, self.output_tokens
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn adds_up_requests() {
        let mut usage = Usage::default();
        let reply = json!({ "usage": { "prompt_tokens": 1000, "completion_tokens": 50 } });
        usage.add(&reply, Duration::from_secs(1));
        usage.add(&reply, Duration::from_secs(2));

        assert_eq!(
            usage.to_string(),
            "2 AI requests, 2000 tokens in, 100 tokens out, 1.5s each on average"
        );
    }

    #[test]
    fn copes_with_nothing_to_count() {
        assert!(Usage::default().to_string().starts_with("0 AI requests"));
    }
}
