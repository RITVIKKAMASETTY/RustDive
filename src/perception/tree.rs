use super::{ax::AxElement, element::UiElement, filter::is_useful, front_app::front_app};
use anyhow::Result;
use std::time::{Duration, Instant};

// Web pages can hold thousands of elements, so every direction has a limit.
const MAX_DEPTH: usize = 40;
const MAX_VISITED: usize = 3000;
const MAX_TIME: Duration = Duration::from_secs(2);
const MAX_KEPT: usize = 150;
const MAX_VALUE_LENGTH: usize = 80;

/// An element's details, plus the live link we can use to look at it again later.
pub struct LiveElement {
    pub info: UiElement,
    handle: AxElement,
}

/// The useful elements in the front app's active window.
pub struct UiTree {
    pub app: String,
    pub elements: Vec<LiveElement>,
}

impl UiTree {
    /// `screen` is the screen's width and height in mouse coordinates.
    pub fn read(screen: (f64, f64)) -> Result<Self> {
        let app = front_app()?;

        let window = app
            .element("AXFocusedWindow")
            .or_else(|| app.element("AXMainWindow"))
            .unwrap_or_else(|| app.clone());

        Ok(Self {
            app: app.text("AXTitle").unwrap_or_default(),
            elements: walk(window, screen),
        })
    }
}

/// Visits a window's elements from top to bottom, using a to-do list instead of recursion.
fn walk(window: AxElement, screen: (f64, f64)) -> Vec<LiveElement> {
    let started = Instant::now();
    let mut to_visit = vec![(window, 0)];
    let mut found = Vec::new();
    let mut visited = 0;

    while let Some((handle, depth)) = to_visit.pop() {
        visited += 1;
        if visited > MAX_VISITED || found.len() >= MAX_KEPT || started.elapsed() > MAX_TIME {
            break;
        }

        if depth < MAX_DEPTH {
            // The list is used from the end, so reverse the children to keep their order.
            let children = handle.children().into_iter().rev();
            to_visit.extend(children.map(|child| (child, depth + 1)));
        }

        if let Some(info) = describe(&handle).filter(|info| is_useful(info, screen)) {
            found.push(LiveElement { info, handle });
        }
    }

    found
}

fn describe(handle: &AxElement) -> Option<UiElement> {
    let role = handle.text("AXRole")?;
    let frame = handle.frame()?;

    // Never read what is typed in a password field.
    let is_password = handle.text("AXSubrole").as_deref() == Some("AXSecureTextField");
    let value = if is_password {
        "(hidden password)".to_string()
    } else {
        shorten(&handle.text("AXValue").unwrap_or_default())
    };

    let label = ["AXTitle", "AXDescription", "AXPlaceholderValue", "AXHelp"]
        .iter()
        .filter_map(|name| handle.text(name))
        .find(|text| !text.trim().is_empty())
        .unwrap_or_default();

    Some(UiElement { role, label: shorten(&label), value, frame })
}

fn shorten(text: &str) -> String {
    let text = text.trim();
    if text.chars().count() <= MAX_VALUE_LENGTH {
        return text.to_string();
    }

    text.chars().take(MAX_VALUE_LENGTH).chain(['…']).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortens_long_text_safely() {
        assert_eq!(shorten("  Save  "), "Save");
        assert_eq!(shorten(&"é".repeat(100)).chars().count(), 81);
    }

    /// Reads the real front window, so it only runs when asked for:
    /// cargo test -- --ignored --nocapture
    #[test]
    #[ignore]
    fn reads_the_real_front_window() {
        let started = Instant::now();
        let tree = UiTree::read((10_000.0, 10_000.0)).unwrap();

        println!("{} elements in {:?}", tree.elements.len(), started.elapsed());
        assert!(!tree.elements.is_empty());
    }
}
