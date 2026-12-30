use super::timing::Timings;
use crate::{
    capture::screenshot::{Screenshot, capture_screen},
    perception::{element::UiElement, icons::reader::IconReader, ocr::ScreenReader, tree::UiTree, wake::Waker},
};
use anyhow::Result;
use std::{thread, time::Duration};

const IMAGE_WIDTH: u32 = 1280;
/// Fewer than this suggests the app is keeping its elements to itself.
const FEW_ELEMENTS: usize = 5;

/// Combines everything the agent can see: the picture, the front window's elements, OCR text
/// and, if the models are downloaded, icons.
#[derive(Default)]
pub struct Observer {
    reader: ScreenReader,
    icons: Icons,
    waker: Waker,
    /// How long the last look took.
    pub timings: Timings,
}

#[derive(Default)]
enum Icons {
    #[default]
    NotLoaded,
    /// The models are missing or don't work, so don't try again.
    Unavailable,
    Ready(Box<IconReader>),
}

impl Icons {
    fn read(&mut self, shot: &Screenshot, ui: &UiTree) -> Result<Vec<UiElement>> {
        if matches!(self, Self::NotLoaded) {
            // Set this first, so a failure below isn't repeated on every look.
            *self = Self::Unavailable;
            if let Some(reader) = IconReader::load()? {
                *self = Self::Ready(Box::new(reader));
            }
        }

        match self {
            Self::Ready(reader) => reader.read(shot, &ui.known()),
            _ => Ok(Vec::new()),
        }
    }
}

impl Observer {
    /// Elements and text are extras, so if one can't be read the agent carries on without it.
    pub fn look(&mut self) -> Result<(Screenshot, UiTree)> {
        let mut timings = Timings::default();

        // OCR needs the full-size picture, because small text is lost when shrinking.
        let full_size = timings.measure("screenshot", capture_screen)?;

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
        ui.add_screen_text(screen_text);

        // Icons come last, so only those that nothing else explains need describing.
        let icons = timings.measure("icons", || self.icons.read(&full_size, &ui));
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
    let (_, ui) = observer.look()?;
    let first = observer.timings.clone();

    // The first look also loads the models, so look again to see the usual speed.
    observer.look()?;

    let count = |role| ui.elements.iter().filter(|element| element.info.role == role).count();
    let (from_ocr, icons) = (count("ScreenText"), count("Icon"));

    println!("Front app: {}\n{}", ui.app, ui.to_prompt());
    println!(
        "\n{} elements: {} from Accessibility, {from_ocr} from OCR, {icons} icons",
        ui.elements.len(),
        ui.elements.len() - from_ocr - icons,
    );
    println!("First look:  {first}\nSecond look: {}", observer.timings);

    Ok(())
}
