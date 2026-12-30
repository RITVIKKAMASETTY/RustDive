const KEY_PREFIXES: [&str; 8] = [
    "gsk_", "sk-", "sk_", "ghp_", "gho_", "github_pat_", "AKIA", "xox",
];
const MIN_KEY_LENGTH: usize = 16;
/// Long mixes of letters and digits are nearly always keys, tokens or hashes.
const RANDOM_LOOKING_LENGTH: usize = 32;

/// Hides API keys and card numbers in text that is about to leave this Mac.
/// This catches common formats, not every possible secret.
pub fn redact(text: &str) -> String {
    let no_cards = replace_runs(text, |c| c.is_ascii_digit() || c == ' ' || c == '-', |run| {
        is_card_number(run).then_some("[hidden card number]")
    });

    replace_runs(&no_cards, |c| c.is_ascii_alphanumeric() || c == '_' || c == '-', |run| {
        is_key(run).then_some("[hidden key]")
    })
}

/// Finds stretches of matching characters and swaps those that `replacement` returns text for.
fn replace_runs(
    text: &str,
    belongs: impl Fn(char) -> bool,
    replacement: impl Fn(&str) -> Option<&'static str>,
) -> String {
    let mut result = String::new();
    let mut rest = text;

    while let Some(start) = rest.find(&belongs) {
        let (before, from_run) = rest.split_at(start);
        let end = from_run.find(|c| !belongs(c)).unwrap_or(from_run.len());
        let (run, after) = from_run.split_at(end);

        result.push_str(before);
        result.push_str(replacement(run).unwrap_or(run));
        rest = after;
    }

    result + rest
}

fn is_key(run: &str) -> bool {
    let known_format = run.len() >= MIN_KEY_LENGTH
        && KEY_PREFIXES.iter().any(|prefix| run.starts_with(prefix));

    let looks_random = run.len() >= RANDOM_LOOKING_LENGTH
        && run.contains(|c: char| c.is_ascii_digit())
        && run.contains(|c: char| c.is_ascii_alphabetic());

    known_format || looks_random
}

/// Card numbers have 13-19 digits and pass the Luhn checksum.
fn is_card_number(run: &str) -> bool {
    let digits: Vec<u32> = run.chars().filter_map(|c| c.to_digit(10)).collect();
    if !(13..=19).contains(&digits.len()) {
        return false;
    }

    let sum: u32 = digits
        .iter()
        .rev()
        .enumerate()
        .map(|(index, digit)| match (index % 2, digit * 2) {
            (0, _) => *digit,
            (_, doubled) if doubled > 9 => doubled - 9,
            (_, doubled) => doubled,
        })
        .sum();

    sum % 10 == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_api_keys() {
        assert_eq!(redact("GROQ_API_KEY=gsk_abcDEF1234567890xyz"), "GROQ_API_KEY=[hidden key]");
        assert_eq!(redact("token 0123456789abcdef0123456789abcdef!"), "token [hidden key]!");
    }

    #[test]
    fn hides_card_numbers() {
        // A well-known test number, not a real card.
        assert!(!redact("Card: 4242 4242 4242 4242").contains("4242"));
        assert!(!redact("Card: 4242-4242-4242-4242.").contains("4242"));
    }

    #[test]
    fn leaves_ordinary_text_alone() {
        for text in ["Save", "Call 555 0100 today", "naïve café – 100%", "sk-ip", "2026-12-30", ""] {
            assert_eq!(redact(text), text);
        }
    }
}
