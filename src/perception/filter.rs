use super::element::UiElement;

const INTERACTIVE_ROLES: [&str; 15] = [
    "AXButton",
    "AXCheckBox",
    "AXComboBox",
    "AXDisclosureTriangle",
    "AXLink",
    "AXMenuBarItem",
    "AXMenuButton",
    "AXMenuItem",
    "AXPopUpButton",
    "AXRadioButton",
    "AXSearchField",
    "AXSlider",
    "AXTab",
    "AXTextArea",
    "AXTextField",
];

/// Decides whether an element is worth telling the AI about.
/// `screen` is the screen's width and height in mouse coordinates.
pub fn is_useful(element: &UiElement, screen: (f64, f64)) -> bool {
    let frame = element.frame;
    if frame.width < 2.0 || frame.height < 2.0 {
        return false;
    }

    let (x, y) = frame.centre();
    let on_screen = (0.0..screen.0).contains(&f64::from(x)) && (0.0..screen.1).contains(&f64::from(y));
    if !on_screen {
        return false;
    }

    let has_text = !element.label.is_empty() || !element.value.is_empty();

    match element.role.as_str() {
        // An empty text field is still somewhere to type.
        "AXTextField" | "AXTextArea" | "AXSearchField" | "AXComboBox" => true,
        "AXStaticText" | "AXHeading" => has_text,
        role => has_text && INTERACTIVE_ROLES.contains(&role),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::perception::element::Frame;

    const SCREEN: (f64, f64) = (1440.0, 900.0);

    fn element(role: &str, label: &str, x: f64, width: f64) -> UiElement {
        UiElement {
            role: role.to_string(),
            label: label.to_string(),
            value: String::new(),
            frame: Frame { x, y: 100.0, width, height: 20.0 },
        }
    }

    #[test]
    fn keeps_things_the_ai_can_use() {
        assert!(is_useful(&element("AXButton", "Save", 100.0, 60.0), SCREEN));
        assert!(is_useful(&element("AXTextField", "", 100.0, 60.0), SCREEN));
    }

    #[test]
    fn drops_containers_and_unnamed_buttons() {
        assert!(!is_useful(&element("AXGroup", "Toolbar", 100.0, 60.0), SCREEN));
        assert!(!is_useful(&element("AXButton", "", 100.0, 60.0), SCREEN));
    }

    #[test]
    fn drops_hidden_and_off_screen_elements() {
        assert!(!is_useful(&element("AXButton", "Save", 100.0, 0.0), SCREEN));
        assert!(!is_useful(&element("AXButton", "Save", 2000.0, 60.0), SCREEN));
        assert!(!is_useful(&element("AXButton", "Save", -500.0, 60.0), SCREEN));
    }
}
