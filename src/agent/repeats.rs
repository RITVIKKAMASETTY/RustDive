use super::action::Action;

/// Doing the same thing twice can be right, such as for 55. More than that is probably a mistake.
const FINE: u32 = 2;

/// Notices when the AI is stuck doing the same thing, because nobody may be watching.
#[derive(Default)]
pub struct Repeats {
    /// In words, because an element's number changes from step to step.
    last: String,
    times: u32,
}

impl Repeats {
    pub fn add(&mut self, description: &str) {
        if self.last == description {
            self.times += 1;
        } else {
            self.last = description.to_string();
            self.times = 1;
        }
    }

    /// Why this action needs permission, if it has just been done too often.
    pub fn risk(&self, action: &Action, description: &str) -> Option<String> {
        // Going down a page or through a form takes many of these.
        if matches!(action, Action::Scroll { .. } | Action::PressKey { .. }) {
            return None;
        }

        (self.times >= FINE && self.last == description)
            .then(|| format!("I just did exactly this {} times in a row", self.times))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notices_the_third_time_even_if_the_number_changes() {
        let click = |id| Action::ClickElement { id };
        let mut repeats = Repeats::default();
        repeats.add("click Next");
        assert_eq!(repeats.risk(&click(4), "click Next"), None);

        repeats.add("click Next");
        assert!(repeats.risk(&click(5), "click Next").is_some());
        assert_eq!(repeats.risk(&click(4), "click Back"), None);

        repeats.add("click Back");
        assert_eq!(repeats.risk(&click(4), "click Next"), None);
    }

    #[test]
    fn scrolling_far_is_fine() {
        let mut repeats = Repeats::default();
        (0..5).for_each(|_| repeats.add("scroll by 5"));

        assert_eq!(repeats.risk(&Action::Scroll { amount: 5 }, "scroll by 5"), None);
    }
}
