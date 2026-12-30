use super::{
    boxes::IconBox,
    cache::CaptionCache,
    files::models_folder,
    worker::{Found, Job, RealModels, work},
};
use crate::{
    capture::screenshot::Screenshot,
    perception::element::{Frame, UiElement},
};
use anyhow::Result;
use image::{DynamicImage, RgbImage, RgbaImage, imageops};
use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::{Duration, Instant},
};

/// How long a look may wait for the icons. Only loading the models takes longer than this.
const MAX_WAIT: Duration = Duration::from_millis(1500);
/// The start of the label of an icon that is still waiting for its description.
pub const NOT_DESCRIBED: &str = "not described yet";
/// In mouse coordinates. Anything outside this is a speck, a panel or a whole window.
const ICON_SIZES: std::ops::RangeInclusive<f64> = 8.0..=120.0;

/// Finds icons and says what they are, using models that run on this Mac.
/// The models run on their own thread and can describe icons while the AI is thinking.
pub struct IconFinder {
    jobs: Sender<Job>,
    found: Receiver<Found>,
    captions: Arc<Mutex<CaptionCache>>,
    /// The number of the last search.
    searches: u64,
}

impl IconFinder {
    pub fn is_available() -> bool {
        models_folder().join("models/detector").exists()
    }

    /// Returns `None` if the models haven't been downloaded, because they're optional.
    pub fn start() -> Option<Self> {
        if !Self::is_available() {
            return None;
        }

        let (send_job, jobs) = mpsc::channel();
        let (send_found, found) = mpsc::channel();
        let captions = Arc::new(Mutex::new(CaptionCache::default()));

        let shared = captions.clone();
        // The models are loaded on the new thread too, so starting is instant.
        thread::spawn(move || work(RealModels::load, &jobs, &send_found, &shared));

        Some(Self { jobs: send_job, found, captions, searches: 0 })
    }

    /// Starts looking for icons without waiting for the answer.
    pub fn search(&mut self, shot: &Screenshot) {
        self.searches += 1;
        // This only fails if the models didn't load, which `collect` has already reported.
        self.jobs.send(Job::Search(self.searches, shot.image.clone())).ok();
    }

    /// Returns the icons found by the last search that no `known` element explains.
    pub fn collect(&mut self, shot: &Screenshot, known: &[&UiElement]) -> Result<Vec<UiElement>> {
        // Wait before taking the lock, because the worker needs it to save descriptions.
        let boxes = self.wait_for_boxes()?;
        let captions = self.captions.lock().unwrap();
        let mut elements = Vec::new();
        let mut to_describe = VecDeque::new();

        for icon in boxes {
            let frame = to_frame(&icon, shot.scale);
            if !is_icon_sized(&frame) || known.iter().any(|element| explains(&element.frame, &frame)) {
                continue;
            }

            let image = cut_out(&shot.image, &icon);
            let label = match captions.get(&image) {
                Some(caption) => caption.to_string(),
                None => {
                    // It should have a description by the next look. Until then, its position lets
                    // the AI find it in the screenshot.
                    to_describe.push_back(image);
                    let (x, y) = grid_centre(&icon, shot.image.dimensions());
                    format!("{NOT_DESCRIBED}, at x={x} y={y}")
                }
            };

            elements.push(UiElement {
                role: "Icon".to_string(),
                label,
                value: String::new(),
                frame,
            });
        }

        self.jobs.send(Job::Describe(to_describe)).ok();

        Ok(elements)
    }

    /// Icons are an extra, so if the answer is late the agent does without it.
    fn wait_for_boxes(&self) -> Result<Vec<IconBox>> {
        let deadline = Instant::now() + MAX_WAIT;

        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match self.found.recv_timeout(left) {
                Ok((number, boxes)) if number == self.searches => return boxes,
                // A late answer about an older screen.
                Ok((_, Ok(_))) => {}
                Ok((_, Err(error))) => return Err(error),
                Err(_) => return Ok(Vec::new()),
            }
        }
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

/// The icon's centre on the 0-1000 grid that the AI uses for positions.
fn grid_centre(icon: &IconBox, (width, height): (u32, u32)) -> (u32, u32) {
    let to_grid = |from: f32, to: f32, size: u32| ((from + to) / 2.0 / size as f32 * 1000.0) as u32;

    (to_grid(icon.left, icon.right, width), to_grid(icon.top, icon.bottom, height))
}

fn cut_out(picture: &RgbaImage, icon: &IconBox) -> RgbImage {
    let (left, top) = (icon.left as u32, icon.top as u32);
    let width = (icon.right.ceil() as u32).saturating_sub(left).max(1);
    let height = (icon.bottom.ceil() as u32).saturating_sub(top).max(1);

    let icon = imageops::crop_imm(picture, left, top, width, height).to_image();

    DynamicImage::ImageRgba8(icon).to_rgb8()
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
    fn pixels_become_mouse_coordinates() {
        let icon = IconBox { left: 100.0, top: 40.0, right: 140.0, bottom: 80.0, confidence: 0.9 };

        assert_eq!(to_frame(&icon, 2.0), frame(50.0, 20.0, 20.0, 20.0));
        assert_eq!(grid_centre(&icon, (240, 120)), (500, 500));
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

    /// Needs the downloaded models: cargo test -- --ignored --nocapture describes_between_looks
    #[test]
    #[ignore]
    fn describes_between_looks() {
        let picture = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/icons.png");
        let shot = Screenshot { image: image::open(picture).unwrap().to_rgba8(), scale: 2.0 };
        let mut finder = IconFinder::start().expect("the models are missing");

        let mut described = 0;
        let is_described = |icon: &&UiElement| !icon.label.starts_with(NOT_DESCRIBED);
        for _ in 0..6 {
            let started = Instant::now();
            finder.search(&shot);
            let icons = finder.collect(&shot, &[]).unwrap();
            described = icons.iter().filter(is_described).count();
            println!("{} icons, {described} described, in {:?}", icons.len(), started.elapsed());

            // The time the AI would spend thinking.
            thread::sleep(Duration::from_secs(1));
        }

        assert_eq!(described, 4);
    }
}
