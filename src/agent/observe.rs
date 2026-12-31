use super::timing::Timings;
use crate::{
    capture::screenshot::{Screenshot, capture_screen},
    perception::{
        icons::finder::{IconFinder, NOT_DESCRIBED},
        ocr::ScreenReader,
        tree::UiTree,
        wake::Waker,
    },
};
use anyhow::Result;
use std::{thread, time::Duration};

const IMAGE_WIDTH: u32 = 1280;
/// Fewer than this suggests the app is keeping its elements to itself.
const FEW_ELEMENTS: usize = 5;

/// Combines everything the agent can see: the picture, the front window's elements, OCR text
/// and, if the models are downloaded, icons.
pub struct Observer {
    reader: ScreenReader,
    icons: Option<IconFinder>,
    waker: Waker,
    /// How long the last look took.
    pub timings: Timings,
}

impl Default for Observer {
    fn default() -> Self {
        Self {
            reader: ScreenReader::default(),
            icons: IconFinder::start(),
            waker: Waker::default(),
            timings: Timings::default(),
        }
    }
}

impl Observer {
    /// Elements and text are extras, so if one can't be read the agent carries on without it.
    pub fn look(&mut self) -> Result<(Screenshot, UiTree)> {
        let mut timings = Timings::default();

        // OCR needs the full-size picture, because small text is lost when shrinking.
        let full_size = timings.measure("screenshot", capture_screen)?;

        // The icon models have their own thread, so they can search while we do the rest.
        if let Some(finder) = &mut self.icons {
            finder.search(&full_size);
        }

        let screen_text = timings.measure("OCR", || self.reader.read(&full_size));
        let screen_text = screen_text.unwrap_or_else(|error| {
            eprintln!("  Could not read the screen's text: {error:#}");
            Vec::new()
        });

        let ui = timings.measure("Accessibility", || self.read_elements(full_size.mouse_size()));
        let mut ui = ui.unwrap_or_else(|error| {
            eprintln!("  Could not read the window's elements: {error:#}");
            UiTree::default()
        });
        // Before the OCR text, so the words in the menus aren't listed twice.
        timings.measure("menus", || ui.add_menus(full_size.mouse_size()));
        ui.add_screen_text(screen_text);

        // Collect the icons last, so only those that nothing else explains need describing.
        // The time shown is just the extra wait.
        let icons = timings.measure("icons", || match &mut self.icons {
            Some(finder) => finder.collect(&full_size, &ui.known()),
            None => Ok(Vec::new()),
        });
        let icons = icons.unwrap_or_else(|error| {
            eprintln!("  Could not read the icons: {error:#}");
            Vec::new()
        });
        ui.add_icons(icons);
        self.timings = timings;

        Ok((full_size.shrink(IMAGE_WIDTH), ui))
    }

    fn read_elements(&mut self, screen: (f64, f64)) -> Result<UiTree> {
        let mut ui = UiTree::read(screen)?;

        if ui.elements.len() < FEW_ELEMENTS && self.waker.wake_front_app()? {
            // The app needs a moment to build its list.
            for _ in 0..10 {
                thread::sleep(Duration::from_millis(200));
                ui = UiTree::read(screen)?;
                if ui.elements.len() >= FEW_ELEMENTS {
                    break;
                }
            }
        }

        Ok(ui)
    }
}

/// Shows what the agent sees, without contacting the AI or touching anything.
pub fn print_view() -> Result<()> {
    let mut observer = Observer::default();
    let (_, mut ui) = observer.look()?;
    let first = observer.timings.clone();

    // Look again to see the usual speed, and give the icon models time to load and describe.
    for _ in 0..5 {
        thread::sleep(Duration::from_secs(1));
        ui = observer.look()?.1;

        let icons = ui.elements.iter().filter(|element| element.info.role == "Icon");
        let mut labels = icons.map(|icon| &icon.info.label).peekable();
        if labels.peek().is_some() && labels.all(|label| !label.starts_with(NOT_DESCRIBED)) {
            break;
        }
    }


    let count = |role| ui.elements.iter().filter(|element| element.info.role == role).count();
    let (from_ocr, icons) = (count("ScreenText"), count("Icon"));

    println!("Front app: {}\n{}", ui.app, ui.to_prompt());
    println!(
        "\n{} elements: {} from Accessibility, {from_ocr} from OCR, {icons} icons",
        ui.elements.len(),
        ui.elements.len() - from_ocr - icons,
    );
    println!("First look: {first}\nLast look:  {}", observer.timings);

    Ok(())
}
