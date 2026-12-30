//! Reads text from an image with Apple Vision, entirely on this Mac.

use super::element::{Frame, UiElement};
use crate::capture::{
    diff::{Change, compare},
    screenshot::Screenshot,
};
use anyhow::{Result, anyhow};
use image::{DynamicImage, ImageFormat, RgbaImage};
use objc2::{AnyThread, rc::autoreleasepool};
use objc2_foundation::{NSArray, NSData, NSDictionary};
use objc2_vision::{
    VNImageRequestHandler, VNRecognizeTextRequest, VNRequest, VNRequestTextRecognitionLevel,
};
use std::io::Cursor;

/// Vision is this unsure about most things that aren't really text.
const MIN_CONFIDENCE: f32 = 0.4;

/// A line of text and where it is, as fractions of the image: 0.0 is the left or top, 1.0 the
/// right or bottom.
#[derive(Debug, Clone, PartialEq)]
pub struct TextLine {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl TextLine {
    /// Turns the line into an element. `screen` is the screen's size in mouse coordinates.
    pub fn to_element(&self, screen: (f64, f64)) -> UiElement {
        UiElement {
            role: "ScreenText".to_string(),
            label: self.text.clone(),
            value: String::new(),
            frame: Frame {
                x: self.x * screen.0,
                y: self.y * screen.1,
                width: self.width * screen.0,
                height: self.height * screen.1,
            },
        }
    }
}

/// Reads the screen's text, but reuses the last result while the screen stays the same.
#[derive(Default)]
pub struct ScreenReader {
    last: Option<(RgbaImage, Vec<TextLine>)>,
}

impl ScreenReader {
    pub fn read(&mut self, shot: &Screenshot) -> Result<Vec<UiElement>> {
        let lines = match self.last.take() {
            Some((image, lines)) if compare(&image, &shot.image) == Change::None => lines,
            _ => read_text(&shot.image)?,
        };

        let screen = shot.mouse_size();
        let elements = lines.iter().map(|line| line.to_element(screen)).collect();
        self.last = Some((shot.image.clone(), lines));

        Ok(elements)
    }
}

pub fn read_text(image: &RgbaImage) -> Result<Vec<TextLine>> {
    // BMP is uncompressed, so it's quick to write and loses no detail.
    let mut file = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(image.clone())
        .to_rgb8()
        .write_to(&mut file, ImageFormat::Bmp)?;

    // Frees Apple's temporary objects each time, instead of letting them pile up.
    autoreleasepool(|_| recognize(file.get_ref()))
}

fn recognize(file: &[u8]) -> Result<Vec<TextLine>> {
    let request = VNRecognizeTextRequest::new();
    request.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
    // Language correction "fixes" file names, code and buttons into the wrong words.
    request.setUsesLanguageCorrection(false);

    let handler = VNImageRequestHandler::initWithData_options(
        VNImageRequestHandler::alloc(),
        &NSData::with_bytes(file),
        &NSDictionary::new(),
    );

    let requests: &VNRequest = &request;
    handler
        .performRequests_error(&NSArray::from_slice(&[requests]))
        .map_err(|error| anyhow!("Could not read text: {}", error.localizedDescription()))?;

    let mut lines = Vec::new();
    for found in request.results().iter().flatten() {
        let Some(best) = found.topCandidates(1).firstObject() else {
            continue;
        };
        if best.confidence() < MIN_CONFIDENCE {
            continue;
        }

        // SAFETY: only reads a value from an object we own.
        let area = unsafe { found.boundingBox() };

        lines.push(TextLine {
            text: best.string().to_string(),
            x: area.origin.x,
            // Vision measures from the bottom of the image, but screens measure from the top.
            y: 1.0 - area.origin.y - area.size.height,
            width: area.size.width,
            height: area.size.height,
        });
    }

    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> RgbaImage {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/text.png");
        image::open(path).unwrap().to_rgba8()
    }

    #[test]
    fn reads_words_and_their_positions() {
        let lines = read_text(&fixture()).unwrap();

        let hello = lines.iter().find(|line| line.text == "Hello RustDive").unwrap();
        let settings = lines.iter().find(|line| line.text == "Settings").unwrap();

        // "Hello RustDive" is near the top left, "Settings" near the bottom right.
        assert!(hello.x < 0.2 && hello.y < 0.3, "{hello:?}");
        assert!(settings.x > 0.6 && settings.y > 0.7, "{settings:?}");
    }

    #[test]
    fn positions_become_mouse_coordinates() {
        let line = TextLine {
            text: "Settings".to_string(),
            x: 0.5,
            y: 0.25,
            width: 0.1,
            height: 0.02,
        };
        let element = line.to_element((1440.0, 900.0));

        assert_eq!(element.label, "Settings");
        assert_eq!(element.frame.centre(), (792, 234));
    }

    #[test]
    fn the_reader_notices_a_new_screen() {
        let mut reader = ScreenReader::default();
        let text = Screenshot { image: fixture(), scale: 1.0 };
        let blank = Screenshot { image: RgbaImage::new(600, 300), scale: 1.0 };

        let first = reader.read(&text).unwrap();
        assert_eq!(first.len(), 2);
        assert_eq!(reader.read(&text).unwrap(), first);
        assert!(reader.read(&blank).unwrap().is_empty());
    }

    #[test]
    fn a_blank_image_has_no_text() {
        assert!(read_text(&RgbaImage::new(200, 200)).unwrap().is_empty());
    }
}
