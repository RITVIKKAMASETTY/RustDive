//! Checks that everything the agent needs is in place, without sending anything from the screen.

use crate::{
    inference::groq::GroqClient, perception::icons::finder::IconFinder,
    safety::permissions::check_permissions,
    voice::{
        local::LocalReader,
        permission::{Microphone, check_microphone},
    },
};
use std::fmt;

/// One line of the report.
#[derive(Debug, PartialEq)]
pub struct Check {
    name: String,
    state: State,
}

#[derive(Debug, PartialEq)]
enum State {
    Ready,
    /// The agent can't work without it. Says what to do.
    Missing(String),
    /// Nice to have. Says how to get it.
    Optional(String),
}

impl Check {
    fn new(name: impl Into<String>, ready: bool, otherwise: State) -> Self {
        Self { name: name.into(), state: if ready { State::Ready } else { otherwise } }
    }

    pub fn is_blocking(&self) -> bool {
        matches!(self.state, State::Missing(_))
    }
}

impl fmt::Display for Check {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match &self.state {
            State::Ready => write!(f, "[ok]       {}", self.name),
            State::Missing(fix) => write!(f, "[missing]  {}: {fix}", self.name),
            State::Optional(how) => write!(f, "[optional] {}: {how}", self.name),
        }
    }
}

pub async fn check_setup() -> Vec<Check> {
    let permissions = check_permissions();
    let allow = |name: &str| {
        State::Missing(format!(
            "allow your terminal in System Settings > Privacy & Security > {name}, then reopen it"
        ))
    };

    let mut checks = vec![
        Check::new("Accessibility permission", permissions.accessibility, allow("Accessibility")),
        Check::new(
            "Screen Recording permission",
            permissions.screen_recording,
            allow("Screen & System Audio Recording"),
        ),
    ];
    checks.extend(check_groq().await);
    let microphone = check_microphone().unwrap_or(Microphone::Blocked);
    checks.push(Check::new(
        "Microphone permission",
        microphone == Microphone::Allowed,
        State::Optional(match microphone {
            Microphone::NotAskedYet => "macOS will ask the first time you use --voice".to_string(),
            _ => "for spoken tasks, allow your terminal in System Settings > Privacy & Security > \
                  Microphone, then reopen it"
                .to_string(),
        }),
    ));
    checks.push(Check::new(
        "Speech model",
        LocalReader::is_available(),
        State::Optional("run scripts/download-speech-model.sh to use --listen".to_string()),
    ));
    checks.push(Check::new(
        "Icon models",
        IconFinder::is_available(),
        State::Optional("run scripts/download-models.sh to recognise icons".to_string()),
    ));

    checks
}

async fn check_groq() -> Vec<Check> {
    let groq = match GroqClient::from_env() {
        Ok(groq) => groq,
        Err(error) => return vec![missing("Groq key", format!("{error:#}"))],
    };
    let available = match groq.available_models().await {
        Ok(models) => models,
        Err(error) => return vec![missing("Groq", format!("{error:#}"))],
    };

    let mut checks = vec![Check::new("Groq key", true, State::Ready)];
    for (use_for, model) in groq.chosen_models() {
        checks.push(Check::new(
            format!("{use_for} model {model}"),
            available.iter().any(|name| name == model),
            State::Missing("Groq doesn't offer it to you, so choose another in .env".to_string()),
        ));
    }

    checks
}

fn missing(name: &str, fix: String) -> Check {
    Check::new(name, false, State::Missing(fix))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_missing_things_block_the_agent() {
        let optional = Check::new("Icons", false, State::Optional("download them".to_string()));

        assert!(missing("Groq key", "add it".to_string()).is_blocking());
        assert!(!optional.is_blocking());
        assert!(!Check::new("Groq key", true, State::Ready).is_blocking());
        assert_eq!(optional.to_string(), "[optional] Icons: download them");
    }
}
