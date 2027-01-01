use super::action::{Action, KeyName};

/// Doing the same thing twice can be right, such as for 55. More than that is probably a mistake.
const FINE: u32 = 2;

/// Notices when the AI is probably making a mistake, because nobody may be watching.
#[derive(Default)]
pub struct Doubts {
    /// The last thing done. In words, because an element's number changes from step to step.
    last: String,
    times: u32,
    /// The last thing done was filling in a box that needs Enter, such as an address bar.
    needs_enter: bool,
    /// The AI has already been told, so next time it gets its way.
    raised: bool,
}

impl Doubts {
    /// Call this after every action. `in_one_line_box` is where the cursor was.
    pub fn add(&mut self, action: &Action, description: &str, in_one_line_box: bool) {
        if self.last == description {
            self.times += 1;
        } else {
            self.last = description.to_string();
            self.times = 1;
        }
        self.needs_enter = in_one_line_box && matches!(action, Action::TypeText { .. });
        self.raised = false;
    }

    /// What to tell the AI instead of doing this. It can insist by choosing the same again.
    pub fn doubt(&mut self, action: &Action, description: &str) -> Option<String> {
        if self.raised {
            return None;
        }
        // Typing or confirming the same thing again is rarely right, even once.
        let fine = match action {
            Action::TypeText { .. } | Action::PressKey { key: KeyName::Enter } => 1,
            _ => FINE,
        };

        let doubt = if matches!(action, Action::Done { .. }) {
            self.needs_enter.then(|| {
                "text was typed but Enter wasn't pressed, so nothing has been opened or searched yet. \
                 Press Enter if the goal needs that. Otherwise use done again"
                    .to_string()
            })
        } else {
            (self.is_repeat(action, description) && self.times >= fine).then(|| {
                "this has just been done. If the goal is complete, use done. If it's really needed once \
                 more, choose it again"
                    .to_string()
            })
        };
        self.raised = doubt.is_some();

        doubt
    }

    /// Why this action needs the user's permission, if it has just been done too often.
    pub fn risk(&self, action: &Action, description: &str) -> Option<String> {
        (self.is_repeat(action, description) && self.times >= FINE)
            .then(|| format!("I just did exactly this {} times in a row", self.times))
    }

    fn is_repeat(&self, action: &Action, description: &str) -> bool {
        // Going down a page or through a form takes many of these.
        let is_moving = match action {
            Action::Scroll { .. } | Action::Wait { .. } => true,
            Action::PressKey { key } => *key != KeyName::Enter,
            _ => false,
        };

        !is_moving && self.last == description
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENTER: Action = Action::PressKey { key: KeyName::Enter };

    fn click(id: usize) -> Action {
        Action::ClickElement { id }
    }

    fn typing() -> Action {
        Action::TypeText { text: "youtube.com".to_string() }
    }

    #[test]
    fn notices_the_third_time_even_if_the_number_changes() {
        let mut doubts = Doubts::default();
        doubts.add(&click(4), "click Next", false);
        assert_eq!(doubts.risk(&click(4), "click Next"), None);
        assert_eq!(doubts.doubt(&click(4), "click Next"), None);

        doubts.add(&click(4), "click Next", false);
        assert!(doubts.risk(&click(5), "click Next").is_some());
        assert_eq!(doubts.risk(&click(4), "click Back"), None);
        assert!(doubts.doubt(&click(5), "click Next").is_some());

        doubts.add(&click(4), "click Back", false);
        assert_eq!(doubts.risk(&click(4), "click Next"), None);
    }

    #[test]
    fn scrolling_far_is_fine() {
        let scroll = Action::Scroll { amount: 5 };
        let mut doubts = Doubts::default();
        (0..5).for_each(|_| doubts.add(&scroll, "scroll by 5", false));

        assert_eq!(doubts.risk(&scroll, "scroll by 5"), None);
        assert_eq!(doubts.doubt(&scroll, "scroll by 5"), None);
    }

    #[test]
    fn an_address_is_not_open_until_enter() {
        let done = Action::Done { summary: "Opened".to_string() };
        let mut doubts = Doubts::default();

        doubts.add(&typing(), "type", true);
        assert!(doubts.doubt(&done, "finish").is_some());
        // It may insist, because filling in a form can be the whole goal.
        assert_eq!(doubts.doubt(&done, "finish"), None);

        // A document has many lines, so there Enter means nothing special.
        doubts.add(&typing(), "type", false);
        assert_eq!(doubts.doubt(&done, "finish"), None);

        doubts.add(&typing(), "type", true);
        doubts.add(&ENTER, "press Enter", true);
        assert_eq!(doubts.doubt(&done, "finish"), None);
    }

    #[test]
    fn enter_is_not_pressed_twice_by_mistake() {
        let mut doubts = Doubts::default();
        doubts.add(&ENTER, "press Enter", false);

        assert!(doubts.doubt(&ENTER, "press Enter").is_some());
        assert_eq!(doubts.doubt(&ENTER, "press Enter"), None);
    }
}
