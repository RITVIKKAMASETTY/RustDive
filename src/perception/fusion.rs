use super::element::UiElement;

/// Returns the screen text that Accessibility didn't already tell us about.
pub fn new_text(known: &[&UiElement], screen_text: Vec<UiElement>) -> Vec<UiElement> {
    screen_text
        .into_iter()
        .filter(|text| !text.label.trim().is_empty())
        .filter(|text| !known.iter().any(|element| already_covers(element, text)))
        .collect()
}

fn already_covers(element: &UiElement, text: &UiElement) -> bool {
    if !element.frame.contains(text.frame.centre()) {
        return false;
    }

    // Something about as tall as the text, such as a button, is where the text is written.
    let is_snug = element.frame.height <= text.frame.height * 2.5;

    is_snug || says_the_same(&element.label, &text.label) || says_the_same(&element.value, &text.label)
}

/// Ignores capitals, spaces and punctuation, which OCR often gets slightly wrong.
fn says_the_same(known: &str, seen: &str) -> bool {
    let (known, seen) = (simplify(known), simplify(seen));

    !known.is_empty() && !seen.is_empty() && known.contains(&seen)
}

fn simplify(text: &str) -> String {
    text.chars()
        .filter(|letter| letter.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::perception::element::Frame;

    fn element(role: &str, label: &str, y: f64, height: f64) -> UiElement {
        UiElement {
            role: role.to_string(),
            label: label.to_string(),
            value: String::new(),
            frame: Frame { x: 100.0, y, width: 200.0, height },
        }
    }

    fn count_new(known: UiElement, text: UiElement) -> usize {
        new_text(&[&known], vec![text]).len()
    }

    #[test]
    fn text_written_on_a_known_button_is_dropped() {
        let button = element("AXButton", "Save", 100.0, 24.0);

        assert_eq!(count_new(button, element("ScreenText", "Save", 105.0, 14.0)), 0);
    }

    #[test]
    fn the_same_text_in_a_large_element_is_dropped() {
        let card = element("AXLink", "Rust Documentation", 100.0, 200.0);

        assert_eq!(count_new(card, element("ScreenText", "rust  documentation.", 150.0, 14.0)), 0);
    }

    #[test]
    fn text_nobody_mentioned_is_kept() {
        let card = element("AXLink", "Picture", 100.0, 200.0);
        assert_eq!(count_new(card, element("ScreenText", "Play now", 150.0, 14.0)), 1);

        let elsewhere = element("AXButton", "Save", 100.0, 24.0);
        assert_eq!(count_new(elsewhere, element("ScreenText", "Save", 500.0, 14.0)), 1);
    }
}
