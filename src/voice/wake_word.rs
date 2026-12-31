//! Decides whether something that was heard was meant for RustDive.

pub const WAKE_WORD: &str = "computer";
/// Words people may put in front of it.
const GREETINGS: [&str; 5] = ["hey", "ok", "okay", "hi", "hello"];
/// How commands usually start. After one of these, "computer" doesn't need a pause.
const COMMANDS: [&str; 30] = [
    "add", "cancel", "clear", "click", "close", "copy", "create", "find", "go", "look", "make", "open",
    "paste", "play", "please", "press", "put", "quit", "save", "scroll", "search", "select", "show",
    "start", "stop", "switch", "turn", "type", "use", "write",
];

#[derive(Debug, Clone, PartialEq)]
pub enum Heard {
    /// Only the wake word, so the task comes next.
    JustTheName,
    Task(String),
    /// Stop the task that's running.
    Stop,
    /// Stop listening altogether.
    Goodbye,
    /// Talk that wasn't meant for us, or noise.
    NotForUs,
}

/// Reads "Computer, open TextEdit". A wrong guess would send a screenshot to Groq, so when it isn't
/// clearly a command, it isn't one.
pub fn understand(text: &str) -> Heard {
    let mut rest = text.trim_start_matches(|letter: char| !letter.is_alphanumeric());
    if let Some((first, after)) = split_word(rest)
        && GREETINGS.contains(&&*first)
    {
        rest = after.trim_start_matches(|letter: char| !letter.is_alphanumeric());
    }

    match split_word(rest) {
        Some((word, after)) if word == WAKE_WORD => understand_command(after),
        _ => Heard::NotForUs,
    }
}

/// Reads what comes after the wake word. After "Computer?" "Yes?" this is the whole sentence.
fn understand_command(after: &str) -> Heard {
    let task = clean(after);
    let Some((first, _)) = split_word(task) else {
        return Heard::JustTheName;
    };

    // "Computer, science..." has a pause. "Computer science..." is just someone talking.
    let paused = after.starts_with(|letter: char| !letter.is_alphanumeric() && letter != ' ' && letter != '\'');
    if !paused && !COMMANDS.contains(&&*first) {
        return Heard::NotForUs;
    }

    understand_task(task)
}

/// Reads a sentence that's known to be meant for us.
pub fn understand_task(text: &str) -> Heard {
    let task = clean(text);

    match task.to_lowercase().as_str() {
        "" => Heard::JustTheName,
        "stop" | "cancel" | "stop it" | "stop that" | "please stop" => Heard::Stop,
        "goodbye" | "good bye" | "bye" | "stop listening" => Heard::Goodbye,
        _ => Heard::Task(task.to_string()),
    }
}

fn clean(text: &str) -> &str {
    text.trim_start_matches(|letter: char| !letter.is_alphanumeric())
        .trim_end_matches(|letter: char| letter.is_whitespace() || ".,!?".contains(letter))
}

/// Returns the first word in lower case, and everything after it.
fn split_word(text: &str) -> Option<(String, &str)> {
    let end = text.find(|letter: char| !letter.is_alphanumeric()).unwrap_or(text.len());
    let (word, rest) = text.split_at(end);

    (!word.is_empty()).then(|| (word.to_lowercase(), rest))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(text: &str) -> Heard {
        Heard::Task(text.to_string())
    }

    #[test]
    fn finds_the_task() {
        assert_eq!(understand("Computer, open TextEdit."), task("open TextEdit"));
        assert_eq!(understand("Hey computer! Open TextEdit"), task("Open TextEdit"));
        assert_eq!(understand("computer open calculator"), task("open calculator"));
        assert_eq!(understand("Computer... what's 2.5 times 3?"), task("what's 2.5 times 3"));
    }

    #[test]
    fn ignores_other_talk() {
        for text in [
            "",
            "you",
            "Thank you.",
            "Open TextEdit",
            "I like my computer, open or closed",
            "Computer science is hard",
            "Computers are great",
            "The computer, stop it",
            "Computer's broken again",
        ] {
            assert_eq!(understand(text), Heard::NotForUs, "{text}");
        }
    }

    #[test]
    fn knows_the_special_words() {
        assert_eq!(understand("Computer?"), Heard::JustTheName);
        assert_eq!(understand("Computer, stop."), Heard::Stop);
        assert_eq!(understand("computer stop"), Heard::Stop);
        assert_eq!(understand("Computer, stop listening."), Heard::Goodbye);
        assert_eq!(understand("Computer, stop the music"), task("stop the music"));
        assert_eq!(understand_task("Open TextEdit."), task("Open TextEdit"));
    }
}
