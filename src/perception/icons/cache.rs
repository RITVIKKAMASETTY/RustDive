use image::{RgbImage, imageops, imageops::FilterType};

const SIZE: u32 = 16;
const MAX_ENTRIES: usize = 500;
/// The largest average difference (0-255) between two pictures of the same icon.
const SAME_ICON: u32 = 4;

/// Remembers captions, because describing an icon is slow and the same ones keep appearing.
#[derive(Default)]
pub struct CaptionCache {
    entries: Vec<(Vec<u8>, String)>,
}

impl CaptionCache {
    pub fn get(&self, icon: &RgbImage) -> Option<&str> {
        let icon = thumbnail(icon);

        self.entries
            .iter()
            .find(|(known, _)| looks_the_same(known, &icon))
            .map(|(_, caption)| caption.as_str())
    }

    pub fn add(&mut self, icon: &RgbImage, caption: String) {
        if self.entries.len() == MAX_ENTRIES {
            self.entries.remove(0);
        }
        self.entries.push((thumbnail(icon), caption));
    }
}

fn thumbnail(icon: &RgbImage) -> Vec<u8> {
    imageops::resize(icon, SIZE, SIZE, FilterType::Triangle).into_raw()
}

fn looks_the_same(a: &[u8], b: &[u8]) -> bool {
    let difference: u32 = a.iter().zip(b).map(|(a, b)| u32::from(a.abs_diff(*b))).sum();

    difference <= SAME_ICON * a.len() as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    fn icon(split: u32, brightness: u8) -> RgbImage {
        RgbImage::from_fn(32, 32, |x, _| Rgb([if x < split { brightness } else { 0 }; 3]))
    }

    #[test]
    fn remembers_an_icon_even_if_it_is_drawn_slightly_differently() {
        let mut cache = CaptionCache::default();
        cache.add(&icon(16, 255), "Half".to_string());

        assert_eq!(cache.get(&icon(16, 255)), Some("Half"));
        assert_eq!(cache.get(&icon(16, 252)), Some("Half"));
        assert_eq!(cache.get(&icon(24, 255)), None);
    }

    #[test]
    fn does_not_grow_forever() {
        let mut cache = CaptionCache::default();
        for _ in 0..MAX_ENTRIES + 10 {
            cache.add(&icon(1, 255), String::new());
        }

        assert_eq!(cache.entries.len(), MAX_ENTRIES);
    }
}
