/// Where something is on the screen, in mouse coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Frame {
    pub fn centre(&self) -> (i32, i32) {
        (
            (self.x + self.width / 2.0) as i32,
            (self.y + self.height / 2.0) as i32,
        )
    }

    pub fn contains(&self, (x, y): (i32, i32)) -> bool {
        let (x, y) = (f64::from(x), f64::from(y));

        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }
}

/// One thing on the screen, as described by macOS.
#[derive(Debug, Clone, PartialEq)]
pub struct UiElement {
    pub role: String,
    pub label: String,
    pub value: String,
    pub frame: Frame,
}

impl UiElement {
    /// A short line for the AI, such as: [3] Button "Save"
    pub fn to_line(&self, id: usize) -> String {
        let role = self.role.strip_prefix("AX").unwrap_or(&self.role);
        let mut line = format!("[{id}] {role} {:?}", self.label);

        if !self.value.is_empty() && self.value != self.label {
            line.push_str(&format!(" value={:?}", self.value));
        }

        line
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: Frame = Frame { x: 100.0, y: 200.0, width: 80.0, height: 20.0 };

    #[test]
    fn finds_the_centre() {
        assert_eq!(FRAME.centre(), (140, 210));
        assert!(FRAME.contains(FRAME.centre()));
        assert!(!FRAME.contains((180, 210)));
    }

    #[test]
    fn describes_itself_in_one_line() {
        let mut element = UiElement {
            role: "AXTextField".to_string(),
            label: "Search".to_string(),
            value: String::new(),
            frame: FRAME,
        };
        assert_eq!(element.to_line(3), r#"[3] TextField "Search""#);

        element.value = "two\nlines".to_string();
        assert_eq!(element.to_line(3), r#"[3] TextField "Search" value="two\nlines""#);
    }
}
