//! The maths around the icon detector: fitting a picture into its square input, and turning its
//! raw numbers back into boxes on the picture.

use image::{RgbImage, imageops, imageops::FilterType};

const GREY: u8 = 114;
/// The detector looks at the picture with three grids, whose cells are this many pixels wide.
const STRIDES: [usize; 3] = [8, 16, 32];
const MIN_CONFIDENCE: f32 = 0.05;
const SAME_ICON_OVERLAP: f32 = 0.1;
const MAX_ICONS: usize = 300;

/// A box in pixels of the original picture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IconBox {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub confidence: f32,
}

impl IconBox {
    fn area(&self) -> f32 {
        (self.right - self.left).max(0.0) * (self.bottom - self.top).max(0.0)
    }

    /// How much two boxes overlap: 0.0 is not at all, 1.0 is exactly the same.
    fn overlap(&self, other: &Self) -> f32 {
        let shared = Self {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
            confidence: 0.0,
        }
        .area();
        let total = self.area() + other.area() - shared;

        if total > 0.0 { shared / total } else { 0.0 }
    }
}

/// A picture shrunk to fit a square, with grey bars filling the rest.
pub struct Letterbox {
    pub square: RgbImage,
    scale: f32,
    offset: (f32, f32),
    original: (f32, f32),
}

impl Letterbox {
    pub fn new(picture: &RgbImage, size: u32) -> Self {
        let (width, height) = picture.dimensions();
        let scale = (size as f32 / width as f32).min(size as f32 / height as f32);
        let new_width = ((width as f32 * scale) as u32).clamp(1, size);
        let new_height = ((height as f32 * scale) as u32).clamp(1, size);
        let (left, top) = ((size - new_width) / 2, (size - new_height) / 2);

        let resized = imageops::resize(picture, new_width, new_height, FilterType::Lanczos3);
        let mut square = RgbImage::from_pixel(size, size, image::Rgb([GREY; 3]));
        imageops::replace(&mut square, &resized, i64::from(left), i64::from(top));

        Self {
            square,
            scale,
            offset: (left as f32, top as f32),
            original: (width as f32, height as f32),
        }
    }

    /// Turns the detector's numbers into boxes on the original picture, best first.
    ///
    /// The numbers come as five lists, one after another: how sure it is, then the distances from
    /// the cell's centre to the icon's left, top, right and bottom edges, measured in cells.
    pub fn read_boxes(&self, numbers: &[f32]) -> Vec<IconBox> {
        let cells = numbers.len() / 5;
        let list = |index: usize| &numbers[index * cells..(index + 1) * cells];
        let (scores, lefts, tops, rights, bottoms) = (list(0), list(1), list(2), list(3), list(4));

        let size = self.square.width() as usize;
        let mut boxes = Vec::new();
        let mut cell = 0;

        for stride in STRIDES {
            let per_row = size / stride;

            for row in 0..per_row {
                for column in 0..per_row {
                    // Asking for a missing cell would mean the model isn't the one we expect.
                    let Some(score) = scores.get(cell) else {
                        return remove_duplicates(boxes);
                    };
                    let confidence = 1.0 / (1.0 + (-score).exp());

                    if confidence >= MIN_CONFIDENCE {
                        let (x, y) = (column as f32 + 0.5, row as f32 + 0.5);
                        let stride = stride as f32;

                        boxes.push(IconBox {
                            left: self.to_original_x((x - lefts[cell]) * stride),
                            top: self.to_original_y((y - tops[cell]) * stride),
                            right: self.to_original_x((x + rights[cell]) * stride),
                            bottom: self.to_original_y((y + bottoms[cell]) * stride),
                            confidence,
                        });
                    }
                    cell += 1;
                }
            }
        }

        remove_duplicates(boxes)
    }

    fn to_original_x(&self, x: f32) -> f32 {
        ((x - self.offset.0) / self.scale).clamp(0.0, self.original.0)
    }

    fn to_original_y(&self, y: f32) -> f32 {
        ((y - self.offset.1) / self.scale).clamp(0.0, self.original.1)
    }
}

/// Several cells usually notice the same icon. Keeps only the surest box for each.
fn remove_duplicates(mut boxes: Vec<IconBox>) -> Vec<IconBox> {
    boxes.retain(|found| found.area() > 0.0);
    boxes.sort_by(|a, b| b.confidence.total_cmp(&a.confidence));

    let mut kept: Vec<IconBox> = Vec::new();
    for found in boxes {
        if kept.len() == MAX_ICONS {
            break;
        }
        if kept.iter().all(|other| found.overlap(other) <= SAME_ICON_OVERLAP) {
            kept.push(found);
        }
    }

    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    const CELLS: usize = 80 * 80 + 40 * 40 + 20 * 20;

    /// Detector output with nothing found, except for the given (cell, score, distances).
    fn output(found: &[(usize, f32, [f32; 4])]) -> Vec<f32> {
        let mut numbers = vec![0.0; CELLS * 5];
        numbers[..CELLS].fill(-20.0);

        for (cell, score, distances) in found {
            numbers[*cell] = *score;
            for (index, distance) in distances.iter().enumerate() {
                numbers[(index + 1) * CELLS + cell] = *distance;
            }
        }

        numbers
    }

    #[test]
    fn wide_pictures_get_bars_above_and_below() {
        let picture = RgbImage::from_pixel(1280, 640, image::Rgb([255; 3]));
        let square = Letterbox::new(&picture, 640).square;

        assert_eq!(square.get_pixel(320, 10).0, [GREY; 3]);
        assert_eq!(square.get_pixel(320, 320).0, [255; 3]);
    }

    #[test]
    fn boxes_land_on_the_original_picture() {
        let letterbox = Letterbox::new(&RgbImage::new(1280, 640), 640);

        // Row 40, column 40 of the first grid: its centre is (324, 324) in the square.
        let boxes = letterbox.read_boxes(&output(&[(40 * 80 + 40, 5.0, [1.0, 1.0, 1.0, 1.0])]));

        // The square is half the size, with a 160 pixel bar on top.
        assert_eq!(boxes.len(), 1);
        assert_eq!((boxes[0].left, boxes[0].right), (632.0, 664.0));
        assert_eq!((boxes[0].top, boxes[0].bottom), (312.0, 344.0));
    }

    #[test]
    fn keeps_the_surest_of_overlapping_boxes() {
        let letterbox = Letterbox::new(&RgbImage::new(640, 640), 640);
        let size = [3.0, 3.0, 3.0, 3.0];
        let boxes = letterbox.read_boxes(&output(&[(810, 1.0, size), (811, 4.0, size), (3000, 1.0, size)]));

        assert_eq!(boxes.len(), 2);
        assert!(boxes[0].confidence > 0.9);
    }

    #[test]
    fn unexpected_output_is_not_a_crash() {
        let letterbox = Letterbox::new(&RgbImage::new(640, 640), 640);

        assert!(letterbox.read_boxes(&[]).is_empty());
        assert!(letterbox.read_boxes(&[0.0; 50]).is_empty());
    }
}
