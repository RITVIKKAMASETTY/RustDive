use image::RgbaImage;

const TILE: u32 = 16;
/// Average colour difference (0-255) before a tile counts as changed.
const TILE_THRESHOLD: u32 = 8;
/// A blinking cursor or the clock only touches a few tiles.
const SMALL_CHANGE: usize = 8;

#[derive(Debug, PartialEq)]
pub enum Change {
    None,
    Small,
    Large,
}

/// Compares two screenshots tile by tile.
pub fn compare(before: &RgbaImage, after: &RgbaImage) -> Change {
    if before.dimensions() != after.dimensions() {
        return Change::Large;
    }

    match changed_tiles(before, after) {
        0 => Change::None,
        1..=SMALL_CHANGE => Change::Small,
        _ => Change::Large,
    }
}

fn changed_tiles(before: &RgbaImage, after: &RgbaImage) -> usize {
    let (width, height) = before.dimensions();
    let columns = width.div_ceil(TILE) as usize;
    let rows = height.div_ceil(TILE) as usize;

    // Total difference and number of colour values in each tile.
    let mut tiles = vec![(0u32, 0u32); columns * rows];

    for ((x, y, old), new) in before.enumerate_pixels().zip(after.pixels()) {
        let tile = &mut tiles[(y / TILE) as usize * columns + (x / TILE) as usize];

        for channel in 0..3 {
            tile.0 += u32::from(old[channel].abs_diff(new[channel]));
            tile.1 += 1;
        }
    }

    tiles
        .iter()
        .filter(|(difference, count)| difference / count >= TILE_THRESHOLD)
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn screen_with_box(size: u32) -> RgbaImage {
        RgbaImage::from_fn(320, 200, |x, y| {
            if x < size && y < size {
                Rgba([255, 255, 255, 255])
            } else {
                Rgba([0, 0, 0, 255])
            }
        })
    }

    #[test]
    fn identical_screens_have_no_change() {
        assert_eq!(compare(&screen_with_box(50), &screen_with_box(50)), Change::None);
    }

    #[test]
    fn a_cursor_sized_change_is_small() {
        assert_eq!(compare(&screen_with_box(0), &screen_with_box(16)), Change::Small);
    }

    #[test]
    fn a_new_window_is_large() {
        assert_eq!(compare(&screen_with_box(0), &screen_with_box(100)), Change::Large);
    }

    #[test]
    fn different_sizes_count_as_large() {
        assert_eq!(compare(&RgbaImage::new(10, 10), &RgbaImage::new(20, 10)), Change::Large);
    }
}
