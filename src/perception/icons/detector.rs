use super::{
    boxes::{IconBox, Letterbox},
    core_ml::{Chip, Model, Tensor},
};
use anyhow::Result;
use half::f16;
use image::RgbImage;
use std::path::Path;

/// The larger of the model's two sizes, because icons are tiny on a Retina screenshot.
const SIZE: u32 = 1280;

/// Finds icons and buttons in a picture, but doesn't know what they mean.
pub struct Detector(Model);

impl Detector {
    pub fn load(folder: &Path) -> Result<Self> {
        let package = folder.join("models/detector/IconDetectV3.mlpackage");

        Model::load(&package, Some("detect_1280"), Chip::NeuralEngine).map(Self)
    }

    pub fn find(&self, picture: &RgbImage) -> Result<Vec<IconBox>> {
        let letterbox = Letterbox::new(picture, SIZE);
        let size = SIZE as usize;
        let input = Tensor::new(&[1, 3, size, size], &to_planes(&letterbox.square, |_, value| value))?;

        let output = self.0.run(&[("image", &input)])?;

        Ok(letterbox.read_boxes(&output.to_vec()?))
    }
}

/// Pictures are stored as RGB, RGB, RGB... but models want all the reds, then the greens, then the
/// blues, each from 0.0 to 1.0. `adjust` gets the channel number and value, for any extra scaling.
pub fn to_planes(picture: &RgbImage, adjust: impl Fn(usize, f32) -> f32) -> Vec<f16> {
    let mut planes = Vec::with_capacity(picture.as_raw().len());

    for channel in 0..3 {
        // Each value is one of 256, so work them all out once instead of for every pixel.
        let table: Vec<f16> = (0..=255u8)
            .map(|value| f16::from_f32(adjust(channel, f32::from(value) / 255.0)))
            .collect();

        planes.extend(picture.pixels().map(|pixel| table[usize::from(pixel[channel])]));
    }

    planes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::perception::icons::files::models_folder;
    use std::time::Instant;

    #[test]
    fn separates_the_colours() {
        let picture = RgbImage::from_raw(2, 1, vec![255, 0, 0, 0, 255, 0]).unwrap();
        let planes: Vec<f32> = to_planes(&picture, |_, value| value).iter().map(|v| v.to_f32()).collect();

        assert_eq!(planes, vec![1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    }

    /// Needs the downloaded models: cargo test -- --ignored --nocapture finds_icons
    #[test]
    #[ignore]
    fn finds_icons_in_a_picture() {
        let picture = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/icons.png");
        let picture = image::open(picture).unwrap().to_rgb8();

        let started = Instant::now();
        let detector = Detector::load(&models_folder()).unwrap();
        println!("loaded in {:?}", started.elapsed());

        let started = Instant::now();
        let icons = detector.find(&picture).unwrap();
        println!("found {} in {:?}: {icons:#?}", icons.len(), started.elapsed());

        // Where the four icons were drawn: search, close, menu and play.
        for (x, y) in [(100.0, 48.0), (300.0, 48.0), (500.0, 48.0), (700.0, 48.0)] {
            let found = icons
                .iter()
                .any(|icon| icon.left < x && x < icon.right && icon.top < y && y < icon.bottom);
            assert!(found, "nothing found at ({x}, {y})");
        }
    }
}
