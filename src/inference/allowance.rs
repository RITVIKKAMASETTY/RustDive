use std::{collections::BTreeMap, fmt};

/// Below this, a task may not get finished today. One task can take up to 15 requests.
const FEW: u32 = 15;

/// How many requests each model has left today, as Groq reports with every answer.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Allowance(BTreeMap<String, (u32, u32)>);

impl Allowance {
    /// Notes the numbers from a reply. Without both, it keeps what it knew.
    pub fn update(&mut self, model: &str, left: Option<&str>, limit: Option<&str>) {
        let number = |text: Option<&str>| text?.trim().parse().ok();

        if let (Some(left), Some(limit)) = (number(left), number(limit)) {
            self.0.insert(model.to_string(), (left, limit));
        }
    }
}

impl fmt::Display for Allowance {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if self.0.is_empty() {
            return write!(f, "Requests left today: unknown");
        }

        write!(f, "Requests left today:")?;
        for (index, (model, (left, limit))) in self.0.iter().enumerate() {
            let comma = if index > 0 { "," } else { "" };
            let warning = if *left < FEW { " (not much!)" } else { "" };
            write!(f, "{comma} {left} of {limit} for {model}{warning}")?;
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_latest_numbers_for_each_model() {
        let mut allowance = Allowance::default();
        assert!(allowance.to_string().contains("unknown"));

        allowance.update("text", Some("90"), Some("100"));
        allowance.update("text", Some("89"), Some("100"));
        allowance.update("vision", Some("3"), Some("100"));
        allowance.update("vision", None, Some("100"));

        assert_eq!(
            allowance.to_string(),
            "Requests left today: 89 of 100 for text, 3 of 100 for vision (not much!)"
        );
    }
}
