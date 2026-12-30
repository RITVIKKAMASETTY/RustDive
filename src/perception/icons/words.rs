//! The word side of the caption model: it reads and writes token numbers, not text.

use anyhow::{Context, Result, bail};
use half::f16;
use std::{collections::HashMap, fs, path::Path};

/// How many numbers describe each token.
pub const EMBEDDING: usize = 768;
/// The most tokens the model can write.
pub const MAX_TOKENS: usize = 20;

const BEGIN: usize = 0;
pub const PADDING: usize = 1;
const END: usize = 2;
const FIRST_SPECIAL: usize = 50264;

/// A table with the numbers that describe each token's meaning.
pub struct Embeddings(Vec<u8>);

impl Embeddings {
    /// Reads a NumPy file: 10 bytes, a text header of the length they give, then the table.
    pub fn load(file: &Path) -> Result<Self> {
        let mut bytes = fs::read(file).with_context(|| format!("Could not read {}", file.display()))?;

        if bytes.len() < 10 || !bytes.starts_with(b"\x93NUMPY\x01") {
            bail!("{} is not the expected kind of file", file.display());
        }
        let start = 10 + usize::from(u16::from_le_bytes([bytes[8], bytes[9]]));
        let header = bytes.get(10..start).unwrap_or_default();
        if !String::from_utf8_lossy(header).contains("'<f2'") {
            bail!("{} doesn't hold 16-bit numbers", file.display());
        }

        Ok(Self(bytes.split_off(start)))
    }

    pub fn look_up(&self, tokens: &[usize]) -> Result<Vec<f16>> {
        let mut values = Vec::with_capacity(tokens.len() * EMBEDDING);

        for token in tokens {
            let start = token * EMBEDDING * 2;
            let row = self
                .0
                .get(start..start + EMBEDDING * 2)
                .with_context(|| format!("There is no token {token}"))?;
            values.extend(row.chunks_exact(2).map(|pair| f16::from_le_bytes([pair[0], pair[1]])));
        }

        Ok(values)
    }
}

/// Chooses the tokens of a caption one at a time.
pub struct Writer {
    pub tokens: Vec<usize>,
}

impl Default for Writer {
    fn default() -> Self {
        // The model was trained to always start this way.
        Self { tokens: vec![END, BEGIN] }
    }
}

impl Writer {
    /// Adds the likeliest token. Returns false when the caption is finished.
    pub fn write(&mut self, scores: &[f32]) -> bool {
        if self.tokens.len() >= MAX_TOKENS {
            return false;
        }

        let next = scores
            .iter()
            .enumerate()
            .filter(|(token, _)| !self.would_repeat(*token))
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map_or(END, |(token, _)| token);

        if next == END {
            return false;
        }
        self.tokens.push(next);

        true
    }

    /// Small models can get stuck in a loop, so never write the same three tokens twice.
    fn would_repeat(&self, token: usize) -> bool {
        let [.., first, second] = self.tokens[..] else {
            return false;
        };

        self.tokens.windows(3).any(|three| three == [first, second, token])
    }
}

/// Turns tokens back into text.
pub struct Vocabulary(HashMap<usize, String>);

impl Vocabulary {
    pub fn load(file: &Path) -> Result<Self> {
        let text = fs::read_to_string(file)
            .with_context(|| format!("Could not read {}", file.display()))?;
        let numbers: HashMap<String, usize> = serde_json::from_str(&text)?;

        Ok(Self(numbers.into_iter().map(|(text, number)| (number, text)).collect()))
    }

    pub fn to_text(&self, tokens: &[usize]) -> String {
        let bytes: Vec<u8> = tokens
            .iter()
            .filter(|token| **token > 3 && **token < FIRST_SPECIAL)
            .filter_map(|token| self.0.get(token))
            .flat_map(|text| text.chars())
            .filter_map(to_byte)
            .collect();

        String::from_utf8_lossy(&bytes).trim().to_string()
    }
}

/// The vocabulary swaps bytes that can't be seen, such as spaces, for visible letters from 256 up.
fn to_byte(letter: char) -> Option<u8> {
    let is_visible = |byte: &u8| matches!(byte, 33..=126 | 161..=172 | 174..=255);
    let code = u32::from(letter);

    match u8::try_from(code) {
        Ok(byte) => Some(byte),
        Err(_) => (0..=255u8)
            .filter(|byte| !is_visible(byte))
            .nth(usize::try_from(code).ok()?.checked_sub(256)?),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restores_spaces_and_accents() {
        assert_eq!(to_byte('a'), Some(b'a'));
        assert_eq!(to_byte('Ġ'), Some(b' '));

        let words = [(10, "Close"), (11, "Ġcaf"), (12, "Ã©"), (0, "<s>")];
        let vocabulary = Vocabulary(words.map(|(id, text)| (id, text.to_string())).into());
        assert_eq!(vocabulary.to_text(&[2, 0, 10, 11, 12]), "Close café");
    }

    #[test]
    fn picks_the_likeliest_word_until_the_end() {
        let mut writer = Writer::default();

        assert!(writer.write(&[0.0, 0.0, 0.0, 0.0, 9.0]));
        assert_eq!(writer.tokens, vec![2, 0, 4]);
        assert!(!writer.write(&[0.0, 0.0, 9.0, 0.0, 0.0]));
    }

    #[test]
    fn never_gets_stuck_repeating() {
        let mut writer = Writer::default();
        let always_the_same = [0.0, 0.0, 0.0, 0.0, 9.0, 5.0];
        while writer.write(&always_the_same) {}

        assert!(writer.tokens.len() <= MAX_TOKENS);
        let threes: Vec<_> = writer.tokens.windows(3).collect();
        let unique: std::collections::HashSet<_> = threes.iter().collect();
        assert_eq!(threes.len(), unique.len());
    }
}
