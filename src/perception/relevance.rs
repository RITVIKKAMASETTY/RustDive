use super::{element::UiElement, icons::finder::NOT_DESCRIBED};
use std::collections::HashSet;

/// Words shorter than this, such as "to" and "in", appear everywhere.
const MIN_WORD: usize = 3;

/// Chooses which lines to show the AI when they don't all fit, and returns their positions in the
/// original order. Every word costs part of a limited allowance, and most of a screen is irrelevant.
pub fn choose(elements: &[&UiElement], lines: &[String], goal: &str, max_letters: usize) -> Vec<usize> {
    let goal_words = words(goal);
    let mut order: Vec<usize> = (0..elements.len()).collect();
    // This sort keeps equal elements in order, so the top of the screen comes first.
    order.sort_by_key(|index| std::cmp::Reverse(score(elements[*index], &goal_words)));

    let mut left = max_letters;
    let mut chosen = Vec::new();
    for index in order {
        let length = lines[index].chars().count() + 1;
        if length > left {
            break;
        }
        left -= length;
        chosen.push(index);
    }
    chosen.sort_unstable();

    chosen
}

fn score(element: &UiElement, goal_words: &HashSet<String>) -> u32 {
    let kind = match element.role.as_str() {
        "AXTextField" | "AXTextArea" | "AXSearchField" | "AXComboBox" => 60,
        // An open menu was opened for a reason.
        "AXMenuItem" => 70,
        "AXStaticText" | "AXHeading" => 30,
        "ScreenText" => 25,
        "Icon" if element.label.starts_with(NOT_DESCRIBED) => 10,
        "Icon" => 20,
        // Buttons, links, checkboxes and so on.
        _ => 50,
    };
    let mentioned = !words(&element.label).is_disjoint(goal_words);

    if mentioned { kind + 100 } else { kind }
}

fn words(text: &str) -> HashSet<String> {
    text.to_lowercase()
        .split(|letter: char| !letter.is_alphanumeric())
        .filter(|word| word.chars().count() >= MIN_WORD)
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::perception::element::Frame;

    fn element(role: &str, label: &str) -> UiElement {
        let frame = Frame { x: 0.0, y: 0.0, width: 10.0, height: 10.0 };
        UiElement { role: role.to_string(), label: label.to_string(), value: String::new(), frame }
    }

    fn chosen(elements: &[UiElement], goal: &str, max_letters: usize) -> Vec<usize> {
        let lines: Vec<_> = elements.iter().map(|_| "123456789".to_string()).collect();

        choose(&elements.iter().collect::<Vec<_>>(), &lines, goal, max_letters)
    }

    #[test]
    fn keeps_what_the_goal_mentions_then_what_can_be_used() {
        let screen = [
            element("ScreenText", "Some old message"),
            element("AXButton", "Cancel"),
            element("ScreenText", "Holiday photos"),
            element("Icon", "a red square"),
            element("AXTextField", ""),
        ];

        // Each line takes ten letters.
        assert_eq!(chosen(&screen, "Open the holiday folder", 30), [1, 2, 4]);
        assert_eq!(chosen(&screen, "Open the holiday folder", 10), [2]);
        assert_eq!(chosen(&screen, "Open the holiday folder", 1000), [0, 1, 2, 3, 4]);
    }
}
