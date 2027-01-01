use super::{ax::AxElement, element::{Frame, UiElement}, filter::is_useful, front_app::front_app, fusion::new_text, relevance::choose};
use anyhow::{Context, Result, bail};
use std::time::{Duration, Instant};

// Web pages can hold thousands of elements, so every direction has a limit.
const MAX_DEPTH: usize = 40;
const MAX_VISITED: usize = 3000;
const MAX_TIME: Duration = Duration::from_secs(2);
const MAX_KEPT: usize = 150;
const MAX_SCREEN_TEXT: usize = 100;
const MAX_MENU_ITEMS: usize = 60;
const MAX_VALUE_LENGTH: usize = 80;
pub const HIDDEN_PASSWORD: &str = "(hidden password)";
/// The most text to send the AI about elements, roughly 1,200 tokens. Groq's free plan allows
/// 7,000 a minute, and the picture and instructions take about 2,500.
const MAX_PROMPT_LETTERS: usize = 3000;

/// An element's details, plus a live link for looking at it again later.
/// Text and icons found in the screenshot have no link, because they came from a picture.
pub struct LiveElement {
    pub info: UiElement,
    handle: Option<AxElement>,
    /// Whether typing would go here.
    has_cursor: bool,
}

impl LiveElement {
    /// The line for the AI, such as: [3] TextField "Search" (has the cursor)
    fn to_line(&self, id: usize) -> String {
        let line = self.info.to_line(id);

        if self.has_cursor { line + " (has the cursor)" } else { line }
    }

    fn from_picture(info: UiElement) -> Self {
        Self { info, handle: None, has_cursor: false }
    }

    /// True for OCR text and icons, which can only be checked by comparing pictures.
    pub fn is_from_picture(&self) -> bool {
        self.handle.is_none()
    }

    /// Chooses a menu item. This works even if a pop-up has closed the menu in the meantime.
    pub fn press_menu_item(&self) -> Result<()> {
        let handle = self.handle.as_ref().context("the menu item can't be reached")?;
        let now = describe(handle).context("the menu item is no longer there")?;

        if now.label != self.info.label {
            bail!("the menu has changed since the item was chosen");
        }
        if !handle.press() {
            bail!("the app didn't accept this menu item");
        }

        Ok(())
    }

    /// Looks at the element again, because it may have moved or changed since the AI saw it.
    pub fn current_centre(&self) -> Result<(i32, i32)> {
        let Some(handle) = &self.handle else {
            return Ok(self.info.frame.centre());
        };
        let now = describe(handle).context("the element is no longer there")?;

        if now.role != self.info.role || now.label != self.info.label {
            bail!("the element has changed since it was chosen");
        }
        if now.frame.width < 2.0 || now.frame.height < 2.0 {
            bail!("the element is hidden now");
        }

        Ok(now.frame.centre())
    }
}

/// The useful elements in the front app's active window.
#[derive(Default)]
pub struct UiTree {
    pub app: String,
    /// The app's process number, for noticing when another app comes to the front.
    pub pid: Option<i32>,
    /// Where the window is. Text found in the screenshot can be outside it, in another app.
    pub window: Option<Frame>,
    pub elements: Vec<LiveElement>,
}

impl UiTree {
    /// `screen` is the screen's width and height in mouse coordinates.
    pub fn read(screen: (f64, f64)) -> Result<Self> {
        let mut tree = Self::read_app(&front_app()?, screen);
        // Nobody can use these until the page is scrolled, so don't offer them.
        let pid = tree.pid;
        tree.elements.retain(|element| what_covers(pid, element.info.frame.centre()).is_none());

        Ok(tree)
    }

    fn read_app(app: &AxElement, screen: (f64, f64)) -> Self {
        let window = front_window(app);

        Self {
            app: app.text("AXTitle").unwrap_or_default(),
            pid: app.pid(),
            window: window.frame(),
            elements: walk(window, screen),
        }
    }

    /// Fails if the keyboard would now reach something other than what the AI saw. A window can open,
    /// or the cursor can move, in the seconds it takes to decide.
    pub fn check_keyboard_target(&self) -> Result<()> {
        let Some(pid) = self.pid else { return Ok(()) };

        if front_window(&AxElement::app(pid)).frame() != self.window {
            bail!("the window changed while I was deciding");
        }
        let text_box = self.elements.iter().find(|element| element.has_cursor);
        // Only a clear no counts, because some apps don't say.
        if let Some(handle) = text_box.and_then(|text_box| text_box.handle.as_ref())
            && handle.flag("AXFocused") == Some(false)
        {
            bail!("the cursor moved while I was deciding");
        }

        Ok(())
    }

    /// Adds the app's menus, such as File and Edit, and the items of any that are open.
    pub fn add_menus(&mut self, screen: (f64, f64)) {
        let Some(bar) = self.pid.and_then(|pid| AxElement::app(pid).element("AXMenuBar")) else {
            return;
        };
        let mut items = Vec::new();
        // The first one is the Apple menu, which can restart or lock the Mac.
        for menu in bar.children().into_iter().skip(1) {
            read_menu(menu, screen, &mut items);
        }

        self.elements.extend(items);
    }

    /// How many elements describe the window itself. Menus are always there and say little about it.
    pub fn count_in_window(&self) -> usize {
        self.elements.iter().filter(|element| !element.info.role.starts_with("AXMenu")).count()
    }

    /// Adds text found by OCR, skipping anything already in the list.
    pub fn add_screen_text(&mut self, screen_text: Vec<UiElement>) {
        let extra = new_text(&self.known(), screen_text);

        self.elements.extend(
            extra
                .into_iter()
                .take(MAX_SCREEN_TEXT)
                .map(LiveElement::from_picture),
        );
    }

    /// Adds icons found in the screenshot, which must already be free of duplicates.
    pub fn add_icons(&mut self, icons: Vec<UiElement>) {
        self.elements
            .extend(icons.into_iter().map(LiveElement::from_picture));
    }

    /// Whether typing would go into a text box.
    pub fn has_cursor(&self) -> bool {
        self.elements.iter().any(|element| element.has_cursor)
    }

    /// Whether typing would go into a box for a single line, such as an address bar.
    pub fn is_typing_one_line(&self) -> bool {
        self.elements.iter().any(|element| element.has_cursor && element.info.role != "AXTextArea")
    }

    pub fn is_typing_a_password(&self) -> bool {
        self.elements.iter().any(|element| element.has_cursor && element.info.value == HIDDEN_PASSWORD)
    }

    /// A made-up window for tests.
    #[cfg(test)]
    pub fn pretend(app: &str, elements: Vec<UiElement>) -> Self {
        let elements = elements.into_iter().map(LiveElement::from_picture).collect();

        let window = Frame { x: 0.0, y: 0.0, width: 1000.0, height: 1000.0 };

        Self { app: app.to_string(), pid: None, window: Some(window), elements }
    }

    /// A window with one text box that has the cursor.
    #[cfg(test)]
    pub fn pretend_typing(app: &str, role: &str, value: &str) -> Self {
        let field = UiElement {
            role: role.to_string(),
            label: String::new(),
            value: value.to_string(),
            frame: Frame { x: 0.0, y: 0.0, width: 100.0, height: 20.0 },
        };
        let mut tree = Self::pretend(app, vec![field]);
        tree.elements[0].has_cursor = true;

        tree
    }

    pub fn known(&self) -> Vec<&UiElement> {
        self.elements.iter().map(|element| &element.info).collect()
    }

    /// Finds an element by the number the AI sees, which starts at 1.
    pub fn get(&self, id: usize) -> Result<&LiveElement> {
        id.checked_sub(1)
            .and_then(|index| self.elements.get(index))
            .with_context(|| format!("there is no element [{id}]"))
    }

    /// The part of the list worth sending to the AI for this goal. Numbers stay the same.
    pub fn to_prompt_for(&self, goal: &str) -> String {
        let lines: Vec<_> = self
            .elements
            .iter()
            .enumerate()
            .map(|(index, element)| element.to_line(index + 1))
            .collect();
        let chosen = choose(&self.known(), &lines, goal, MAX_PROMPT_LETTERS);
        if chosen.len() == lines.len() {
            return self.to_prompt();
        }

        let shown: Vec<_> = chosen.iter().map(|index| &*lines[*index]).collect();
        let hidden = lines.len() - shown.len();

        format!("{}\n({hidden} less relevant elements are not shown)", shown.join("\n"))
    }

    /// The whole numbered list.
    pub fn to_prompt(&self) -> String {
        if self.elements.is_empty() {
            return "None available, use the screenshot.".to_string();
        }

        self.elements
            .iter()
            .enumerate()
            .map(|(index, element)| element.to_line(index + 1))
            .collect::<Vec<_>>()
            .join("\n")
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
            let has_cursor = is_text_box(&info.role) && handle.flag("AXFocused") == Some(true);
            found.push(LiveElement { info, handle: Some(handle), has_cursor });
        }
    }

    found
}

fn front_window(app: &AxElement) -> AxElement {
    app.element("AXFocusedWindow")
        .or_else(|| app.element("AXMainWindow"))
        .unwrap_or_else(|| app.clone())
}

/// The name of another app's window, or the Dock, if it's on top of this place. macOS lists elements
/// even when something covers them, and a click would hit whatever is on top.
pub fn what_covers(pid: Option<i32>, point: (i32, i32)) -> Option<String> {
    // If either is unknown, there's nothing to compare.
    let owner = AxElement::at(point)?.owner()?;
    if pid? == owner.pid()? {
        return None;
    }

    Some(owner.text("AXTitle").filter(|name| !name.is_empty()).unwrap_or_else(|| "another app".to_string()))
}

/// Adds a menu, or an item in one. Goes deeper only into the part that's open.
fn read_menu(handle: AxElement, screen: (f64, f64), items: &mut Vec<LiveElement>) {
    if items.len() >= MAX_MENU_ITEMS || handle.flag("AXEnabled") == Some(false) {
        return;
    }
    let Some(info) = describe(&handle).filter(|info| is_useful(info, screen)) else { return };
    let is_open = handle.flag("AXSelected") == Some(true);
    items.push(LiveElement { info, handle: Some(handle.clone()), has_cursor: false });

    if is_open {
        for item in handle.children().iter().flat_map(AxElement::children) {
            read_menu(item, screen, items);
        }
    }
}

fn describe(handle: &AxElement) -> Option<UiElement> {
    let role = handle.text("AXRole")?;
    let frame = handle.frame()?;

    // Never read what is typed in a password field.
    let is_password = handle.text("AXSubrole").as_deref() == Some("AXSecureTextField");
    let value = if is_password {
        HIDDEN_PASSWORD.to_string()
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

pub fn is_text_box(role: &str) -> bool {
    matches!(role, "AXTextField" | "AXTextArea" | "AXSearchField" | "AXComboBox")
}

fn is_invisible(letter: char) -> bool {
    matches!(letter, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
}

fn shorten(text: &str) -> String {
    // Calculator puts invisible marks around its numbers, and pages can use them to hide words.
    let text: String = text.chars().filter(|letter| !is_invisible(*letter)).collect();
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
        assert_eq!(shorten("\u{200e}12"), "12");
        assert_eq!(shorten("Se\u{200b}nd"), "Send");
        assert_eq!(shorten(&"é".repeat(100)).chars().count(), 81);
    }

    #[test]
    fn numbers_elements_from_one() {
        let info = UiElement {
            role: "AXButton".to_string(),
            label: "Save".to_string(),
            value: String::new(),
            frame: Frame { x: 0.0, y: 0.0, width: 10.0, height: 10.0 },
        };
        let tree = UiTree {
            app: "Test".to_string(),
            pid: None,
            window: None,
            elements: vec![LiveElement { info, handle: Some(AxElement::whole_system()), has_cursor: false }],
        };

        assert_eq!(tree.to_prompt(), "[1] Button \"Save\"");
        assert_eq!(tree.get(1).unwrap().info.label, "Save");
        assert_eq!(
            LiveElement { has_cursor: true, ..LiveElement::from_picture(tree.elements[0].info.clone()) }
                .to_line(1),
            "[1] Button \"Save\" (has the cursor)"
        );
        assert!(tree.get(0).is_err());
        assert!(tree.get(2).is_err());
    }

    #[test]
    fn a_busy_screen_is_shortened_for_the_ai() {
        let mut tree = UiTree::default();
        tree.add_screen_text(
            (0..100)
                .map(|number| UiElement {
                    role: "ScreenText".to_string(),
                    label: format!("Line {number} of a very long page of text about nothing"),
                    value: String::new(),
                    frame: Frame { x: 0.0, y: f64::from(number) * 20.0, width: 300.0, height: 10.0 },
                })
                .collect(),
        );

        let prompt = tree.to_prompt_for("Read line 99 of the page");
        assert!(prompt.chars().count() < MAX_PROMPT_LETTERS + 100);
        assert!(prompt.contains("not shown") && prompt.starts_with("[1] "));
        assert_eq!(tree.elements.len(), 100);
    }

    /// Only prints numbers, not what's in the menus.
    #[test]
    #[ignore]
    fn reads_the_real_menu_bar() {
        let started = Instant::now();
        let mut tree = UiTree { pid: front_app().unwrap().pid(), ..UiTree::default() };
        tree.add_menus((10_000.0, 10_000.0));

        println!("{} menus in {:?}", tree.elements.len(), started.elapsed());
        assert!(!tree.elements.is_empty() && tree.count_in_window() == 0);
    }

    /// Only prints the names of apps: cargo test -- --ignored --nocapture sees_the_dock
    #[test]
    #[ignore]
    fn sees_the_dock_on_top() {
        let covers: Vec<_> = (0..90).map(|row| what_covers(Some(0), (720, row * 10))).collect();
        let names: std::collections::BTreeSet<_> = covers.iter().flatten().collect();

        println!("On top down the middle of the screen: {names:?}");
        assert!(names.iter().any(|name| *name == "Dock"), "the Dock may be hidden");
    }

    /// Changes nothing and prints nothing private.
    #[test]
    #[ignore]
    fn a_window_nobody_touched_is_still_the_target() {
        let started = Instant::now();
        let tree = UiTree::read((1440.0, 900.0)).unwrap();
        println!("{} elements in {:?}", tree.elements.len(), started.elapsed());

        tree.check_keyboard_target().unwrap();
    }

    /// Web pages run in helper programs, so check that `owner` still leads back to the browser.
    /// Only prints numbers: APP_PID=123 cargo test -- --ignored --nocapture every_element_has
    #[test]
    #[ignore]
    fn every_element_has_the_right_owner() {
        let pid = std::env::var("APP_PID").unwrap().parse().unwrap();
        let tree = UiTree::read_app(&AxElement::app(pid), (10_000.0, 10_000.0));
        let started = Instant::now();
        let handles: Vec<_> = tree.elements.iter().filter_map(|element| element.handle.as_ref()).collect();

        let own = handles.iter().filter(|handle| handle.pid() == Some(pid)).count();
        let owners: Vec<_> = handles.iter().map(|handle| handle.owner().and_then(|app| app.pid())).collect();
        let right = owners.iter().filter(|owner| **owner == Some(pid)).count();
        let unknown = owners.iter().filter(|owner| owner.is_none()).count();
        let links = tree.known().iter().filter(|element| element.role == "AXLink").count();

        println!(
            "{} elements, {links} links: {own} in the app itself, owner right for {right}, unknown {unknown}, {:?}",
            handles.len(),
            started.elapsed()
        );
        assert_eq!(right + unknown, handles.len());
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
