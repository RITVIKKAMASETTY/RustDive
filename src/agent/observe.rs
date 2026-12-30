use crate::{
    capture::screenshot::{Screenshot, capture_screen},
    perception::{ocr::ScreenReader, tree::UiTree},
};
use anyhow::Result;
use std::time::Instant;

const IMAGE_WIDTH: u32 = 1280;

/// Combines everything the agent can see: the picture, the front window's elements and OCR text.
#[derive(Default)]
pub struct Observer {
    reader: ScreenReader,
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

        Ok((full_size.shrink(IMAGE_WIDTH), ui))
    }
}

/// Shows what the agent sees, without contacting the AI or touching anything.
pub fn print_view() -> Result<()> {
    let started = Instant::now();
    let (_, ui) = Observer::default().look()?;
    let took = started.elapsed();

    let from_ocr = ui.elements.iter().filter(|element| element.is_screen_text()).count();

    println!("Front app: {}\n{}", ui.app, ui.to_prompt());
    println!(
        "\n{} elements: {} from Accessibility, {from_ocr} from OCR, in {} ms",
        ui.elements.len(),
        ui.elements.len() - from_ocr,
        took.as_millis()
    );

    Ok(())
}
