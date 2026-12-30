use crate::{
    capture::screenshot::{Screenshot, capture_screen},
    perception::{element::UiElement, icons::reader::IconReader, ocr::ScreenReader, tree::UiTree},
};
use anyhow::Result;
use std::time::Instant;

const IMAGE_WIDTH: u32 = 1280;

/// Combines everything the agent can see: the picture, the front window's elements, OCR text
/// and, if the models are downloaded, icons.
#[derive(Default)]
pub struct Observer {
    reader: ScreenReader,
    icons: Icons,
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
        // OCR needs the full-size picture, because small text is lost when shrinking.
        let full_size = capture_screen()?;

        let screen_text = self.reader.read(&full_size).unwrap_or_else(|error| {
            eprintln!("  Could not read the screen's text: {error:#}");
            Vec::new()
        });

        let mut ui = UiTree::read(full_size.mouse_size()).unwrap_or_else(|error| {
            eprintln!("  Could not read the window's elements: {error:#}");
            UiTree::default()
        });
        ui.add_screen_text(screen_text);

        // Icons come last, so only those that nothing else explains need describing.
        let icons = self.icons.read(&full_size, &ui).unwrap_or_else(|error| {
            eprintln!("  Could not read the icons: {error:#}");
            Vec::new()
        });
        ui.add_icons(icons);

        Ok((full_size.shrink(IMAGE_WIDTH), ui))
    }
}

/// Shows what the agent sees, without contacting the AI or touching anything.
pub fn print_view() -> Result<()> {
    let started = Instant::now();
    let (_, ui) = Observer::default().look()?;
    let took = started.elapsed();

    let count = |role| ui.elements.iter().filter(|element| element.info.role == role).count();
    let (from_ocr, icons) = (count("ScreenText"), count("Icon"));

    println!("Front app: {}\n{}", ui.app, ui.to_prompt());
    println!(
        "\n{} elements: {} from Accessibility, {from_ocr} from OCR, {icons} icons, in {} ms",
        ui.elements.len(),
        ui.elements.len() - from_ocr - icons,
        took.as_millis()
    );

    Ok(())
}
