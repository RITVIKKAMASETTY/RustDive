use reqwest::StatusCode;
use serde_json::Value;
use std::{error::Error, fmt, time::Duration};

/// The longest wait that still makes sense while someone is watching. Per-minute limits always
/// end within this. Daily ones usually don't.
pub const MAX_WAIT: Duration = Duration::from_secs(65);

/// Why Groq refused a request, in a form the program can act on.
#[derive(Debug, Clone, PartialEq)]
pub enum GroqError {
    BadKey,
    /// Too much in one minute, or Groq is overloaded. Fine again after this long, if it said.
    Busy(Option<Duration>),
    /// The day's allowance is used up.
    DailyLimit(Option<Duration>),
    Other(StatusCode, String),
}

impl GroqError {
    /// Reads a failed reply. `retry_after` is the header where Groq says how many seconds to wait.
    pub fn new(status: StatusCode, retry_after: Option<&str>, body: &str) -> Self {
        let message = explanation(body);
        let wait = retry_after
            .and_then(|seconds| seconds.trim().parse::<f64>().ok())
            .and_then(|seconds| Duration::try_from_secs_f64(seconds).ok());

        match status {
            StatusCode::UNAUTHORIZED => Self::BadKey,
            StatusCode::TOO_MANY_REQUESTS
                if message.contains("per day") || wait.is_some_and(|wait| wait > MAX_WAIT) =>
            {
                Self::DailyLimit(wait)
            }
            StatusCode::TOO_MANY_REQUESTS => Self::Busy(wait),
            status if status.is_server_error() => Self::Busy(wait),
            status => Self::Other(status, message),
        }
    }

    /// True if trying again soon can't help.
    pub fn is_final(&self) -> bool {
        matches!(self, Self::BadKey | Self::DailyLimit(_))
    }
}

impl Error for GroqError {}

impl fmt::Display for GroqError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::BadKey => write!(f, "Groq didn't accept your API key"),
            Self::Busy(_) => write!(f, "Groq is busy, or you've reached its limit for one minute"),
            Self::DailyLimit(None) => write!(f, "You've reached Groq's limit for today"),
            Self::DailyLimit(Some(wait)) => {
                let minutes = wait.as_secs().div_ceil(60);
                write!(f, "You've reached Groq's limit for today. Try again in {minutes} min")
            }
            Self::Other(status, message) => write!(f, "Groq refused ({status}): {message}"),
        }
    }
}

/// Takes the readable sentence out of Groq's JSON, without the account number it includes.
fn explanation(body: &str) -> String {
    let message = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|reply| reply["error"]["message"].as_str().map(str::to_string))
        .unwrap_or_else(|| body.chars().take(200).collect());

    message
        .split_whitespace()
        .filter(|word| !word.contains("org_"))
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMIT: StatusCode = StatusCode::TOO_MANY_REQUESTS;

    fn body(message: &str) -> String {
        serde_json::json!({ "error": { "message": message } }).to_string()
    }

    #[test]
    fn tells_a_minute_limit_from_a_daily_one() {
        let minute = body("Limit reached on input tokens per minute (ITPM): Limit 7000");
        let day = body("Limit reached on requests per day (RPD): Limit 100");

        assert_eq!(
            GroqError::new(LIMIT, Some("48"), &minute),
            GroqError::Busy(Some(Duration::from_secs(48)))
        );
        assert!(GroqError::new(LIMIT, Some("48"), &day).is_final());
        assert!(GroqError::new(LIMIT, Some("900"), "").is_final());
    }

    #[test]
    fn knows_what_can_fix_itself() {
        assert!(GroqError::new(StatusCode::UNAUTHORIZED, None, "").is_final());
        assert_eq!(GroqError::new(StatusCode::BAD_GATEWAY, None, ""), GroqError::Busy(None));
        assert!(!GroqError::new(StatusCode::BAD_REQUEST, None, "").is_final());
    }

    #[test]
    fn hides_the_account_number_and_the_json() {
        let error = GroqError::new(
            StatusCode::BAD_REQUEST,
            None,
            &body("Bad model in organization `org_abc123` today"),
        );

        assert_eq!(error.to_string(), "Groq refused (400 Bad Request): Bad model in organization today");
    }
}
