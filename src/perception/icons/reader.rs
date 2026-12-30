use super::{
    boxes::IconBox, cache::CaptionCache, captioner::Captioner, detector::Detector,
    files::models_folder,
};
use crate::{
    capture::{diff::{Change, compare}, screenshot::Screenshot},
    perception::element::{Frame, UiElement},
};
use anyhow::Result;
use image::{DynamicImage, RgbImage, RgbaImage, imageops};
use std::time::{Duration, Instant};

/// Describing is slow, so stop after this long. The rest get their turn on the next look.
const TIME_FOR_CAPTIONS: Duration = Duration::from_secs(3);
/// In mouse coordinates. Anything outside this is a speck, a panel or a whole window.
const ICON_SIZES: std::ops::RangeInclusive<f64> = 8.0..=120.0;

/// Finds icons and says what they are, using models that run on this Mac.
pub struct IconReader {
    detector: Detector,
    captioner: Captioner,
    cache: CaptionCache,
    last: LastSearch,
}

/// Where icons were found last time, because searching again is slow and an unchanged screen has
/// its icons in the same places.
#[derive(Default)]
struct LastSearch(Option<(RgbaImage, Vec<IconBox>)>);

impl LastSearch {
    /// Runs `search` only if the screen has changed.
    fn find(
        &mut self,
        screen: &RgbaImage,
        search: impl FnOnce() -> Result<Vec<IconBox>>,
    ) -> Result<Vec<IconBox>> {
        if let Some((before, found)) = &self.0
            && compare(before, screen) == Change::None
        {
            return Ok(found.clone());
        }

        let found = search()?;
        self.0 = Some((screen.clone(), found.clone()));

        Ok(found)
    }
}

impl IconReader {
    /// Returns `None` if the models haven't been downloaded, because they're optional.
    pub fn load() -> Result<Option<Self>> {
        let folder = models_folder();
        if !folder.join("models/detector").exists() {
            return Ok(None);
        }

        Ok(Some(Self {
            detector: Detector::load(&folder)?,
            captioner: Captioner::load(&folder)?,
            cache: CaptionCache::default(),
            last: LastSearch::default(),
        }))
    }

    /// Describes the icons that aren't already explained by a `known` element.
    pub fn read(&mut self, shot: &Screenshot, known: &[&UiElement]) -> Result<Vec<UiElement>> {
        let picture = DynamicImage::ImageRgba8(shot.image.clone()).to_rgb8();
        let found = self.last.find(&shot.image, || self.detector.find(&picture))?;

        let started = Instant::now();
        let mut elements = Vec::new();

        for icon in found {
            let frame = to_frame(&icon, shot.scale);
            if !is_icon_sized(&frame) || known.iter().any(|element| explains(&element.frame, &frame)) {
                continue;
            }

            let image = cut_out(&picture, &icon);
            let caption = match self.cache.get(&image) {
                Some(caption) => caption.to_string(),
                None if started.elapsed() > TIME_FOR_CAPTIONS => continue,
                None => {
                    let caption = self.captioner.describe(&image)?;
                    self.cache.add(&image, caption.clone());
                    caption
                }
            };

            elements.push(UiElement {
                role: "Icon".to_string(),
                label: caption,
                value: String::new(),
                frame,
            });
        }

        Ok(elements)
    }
}

fn to_frame(icon: &IconBox, scale: f64) -> Frame {
    let to_points = |pixels: f32| f64::from(pixels) / scale;

    Frame {
        x: to_points(icon.left),
        y: to_points(icon.top),
        width: to_points(icon.right - icon.left),
        height: to_points(icon.bottom - icon.top),
    }
}

fn cut_out(picture: &RgbImage, icon: &IconBox) -> RgbImage {
    let (left, top) = (icon.left as u32, icon.top as u32);
    let width = (icon.right.ceil() as u32).saturating_sub(left).max(1);
    let height = (icon.bottom.ceil() as u32).saturating_sub(top).max(1);

    imageops::crop_imm(picture, left, top, width, height).to_image()
}

fn is_icon_sized(frame: &Frame) -> bool {
    ICON_SIZES.contains(&frame.width) && ICON_SIZES.contains(&frame.height)
}

/// True if we already know about the thing in the icon's place.
fn explains(known: &Frame, icon: &Frame) -> bool {
    let area = |frame: &Frame| frame.width * frame.height;

    // The icon is on a button or inside a small element that has a name...
    let on_a_small_element = known.contains(icon.centre()) && area(known) <= area(icon) * 6.0;
    // ...or the "icon" is really a button with text on it.
    let has_text_inside = icon.contains(known.centre());

    on_a_small_element || has_text_inside
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(x: f64, y: f64, width: f64, height: f64) -> Frame {
        Frame { x, y, width, height }
    }

    #[test]
    fn only_searches_again_when_the_screen_changes() {
        let screen = |brightness| RgbaImage::from_pixel(64, 64, image::Rgba([brightness; 4]));
        let icon = IconBox { left: 1.0, top: 1.0, right: 9.0, bottom: 9.0, confidence: 0.9 };
        let mut last = LastSearch::default();

        assert_eq!(last.find(&screen(10), || Ok(vec![icon])).unwrap(), [icon]);
        assert_eq!(last.find(&screen(10), || panic!("searched again")).unwrap(), [icon]);
        assert!(last.find(&screen(200), || Ok(vec![])).unwrap().is_empty());
        assert!(last.find(&screen(200), || panic!("searched again")).unwrap().is_empty());
    }

    #[test]
    fn pixels_become_mouse_coordinates() {
        let icon = IconBox { left: 100.0, top: 40.0, right: 140.0, bottom: 80.0, confidence: 0.9 };

        assert_eq!(to_frame(&icon, 2.0), frame(50.0, 20.0, 20.0, 20.0));
    }

    #[test]
    fn skips_icons_on_things_we_know() {
        let icon = frame(105.0, 105.0, 20.0, 20.0);

        assert!(explains(&frame(100.0, 100.0, 30.0, 30.0), &icon), "a named button");
        assert!(explains(&frame(110.0, 110.0, 10.0, 8.0), &icon), "text on a button");
        assert!(!explains(&frame(0.0, 0.0, 800.0, 600.0), &icon), "a large text area");
        assert!(!explains(&frame(300.0, 100.0, 30.0, 30.0), &icon), "something elsewhere");
    }

    #[test]
    fn ignores_specks_and_windows() {
        assert!(is_icon_sized(&frame(0.0, 0.0, 24.0, 24.0)));
        assert!(!is_icon_sized(&frame(0.0, 0.0, 3.0, 24.0)));
        assert!(!is_icon_sized(&frame(0.0, 0.0, 700.0, 100.0)));
    }

    /// Needs the downloaded models: cargo test -- --ignored --nocapture reuses_the_last_search
    #[test]
    #[ignore]
    fn reuses_the_last_search() {
        let picture = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/icons.png");
        let shot = Screenshot { image: image::open(picture).unwrap().to_rgba8(), scale: 2.0 };
        let mut reader = IconReader::load().unwrap().expect("the models are missing");

        let mut look = || {
            let started = Instant::now();
            let icons = reader.read(&shot, &[]).unwrap();
            println!("{} icons in {:?}", icons.len(), started.elapsed());
            icons
        };

        let first = look();
        assert!(!first.is_empty());
        assert_eq!(look(), first);
    }
}
