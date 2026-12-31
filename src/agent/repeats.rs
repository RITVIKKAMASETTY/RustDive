use super::action::Action;

/// Doing the same thing twice can be right, such as for 55. More than that is probably a mistake.
const FINE: u32 = 2;

/// Notices when the AI is stuck doing the same thing, because nobody may be watching.
#[derive(Default)]
pub struct Repeats {
    last: Option<Action>,
    times: u32,
}

impl Repeats {
    pub fn add(&mut self, action: &Action) {
        if self.last.as_ref() == Some(action) {
            self.times += 1;
        } else {
            self.last = Some(action.clone());
            self.times = 1;
        }
    }

    /// Why this action needs permission, if it has just been done too often.
    pub fn risk(&self, action: &Action) -> Option<String> {
        // Going down a page or through a form takes many of these.
        if matches!(action, Action::Scroll { .. } | Action::PressKey { .. }) {
            return None;
        }

        (self.times >= FINE && self.last.as_ref() == Some(action))
            .then(|| format!("I just did exactly this {} times in a row", self.times))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notices_the_third_time() {
        let click = Action::ClickElement { id: 4 };
        let mut repeats = Repeats::default();
        repeats.add(&click);
        assert_eq!(repeats.risk(&click), None);

        repeats.add(&click);
        assert!(repeats.risk(&click).is_some());
        assert_eq!(repeats.risk(&Action::ClickElement { id: 5 }), None);

        repeats.add(&Action::ClickElement { id: 5 });
        assert_eq!(repeats.risk(&click), None);
    }

    #[test]
    fn scrolling_far_is_fine() {
        let scroll = Action::Scroll { amount: 5 };
        let mut repeats = Repeats::default();
        (0..5).for_each(|_| repeats.add(&scroll));

        assert_eq!(repeats.risk(&scroll), None);
    }
}
