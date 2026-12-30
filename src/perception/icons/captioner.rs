use super::{
    core_ml::{Chip, Model, Tensor},
    detector::to_planes,
    words::{EMBEDDING, Embeddings, MAX_TOKENS, PADDING, Vocabulary, Writer},
};
use anyhow::Result;
use image::{RgbImage, imageops, imageops::FilterType};
use std::path::Path;

/// The question "what is this?", as tokens.
const PROMPT: [usize; 8] = [0, 2264, 473, 5, 2274, 6190, 116, 2];
/// The model was trained on icons shrunk to this size, then enlarged again.
const ICON_SIZE: u32 = 64;
const INPUT_SIZE: u32 = 768;
const AVERAGE: [f32; 3] = [0.485, 0.456, 0.406];
const SPREAD: [f32; 3] = [0.229, 0.224, 0.225];

/// Describes an icon in a few words, such as "Close" or "Search".
pub struct Captioner {
    /// Looks at the picture.
    encoder: Model,
    /// Writes the words.
    decoder: Model,
    embeddings: Embeddings,
    vocabulary: Vocabulary,
    prompt: Tensor,
}

impl Captioner {
    pub fn load(folder: &Path) -> Result<Self> {
        let folder = folder.join("models/caption");
        // The Neural Engine took over nine minutes to prepare the encoder, so use the GPU.
        let load = |name| Model::load(&folder.join(name), None, Chip::Graphics);
        let embeddings = Embeddings::load(&folder.join("shared_embedding_fp16.npy"))?;

        Ok(Self {
            encoder: load("FlorenceEncoderContextEmbeds.mlpackage")?,
            decoder: load("FlorenceDecoderPrefixEmbeds.mlpackage")?,
            vocabulary: Vocabulary::load(&folder.join("tokenizer/vocab.json"))?,
            prompt: Tensor::new(&[1, PROMPT.len(), EMBEDDING], &embeddings.look_up(&PROMPT)?)?,
            embeddings,
        })
    }

    pub fn describe(&self, icon: &RgbImage) -> Result<String> {
        let small = imageops::resize(icon, ICON_SIZE, ICON_SIZE, FilterType::Triangle);
        let large = imageops::resize(&small, INPUT_SIZE, INPUT_SIZE, FilterType::CatmullRom);

        let size = INPUT_SIZE as usize;
        let pixels = to_planes(&large, |channel, value| (value - AVERAGE[channel]) / SPREAD[channel]);
        let pixels = Tensor::new(&[1, 3, size, size], &pixels)?;

        let seen = self
            .encoder
            .run(&[("pixel_values", &pixels), ("prompt_embeds", &self.prompt)])?;

        let mut writer = Writer::default();
        loop {
            // The model always wants the same length, so fill the rest with padding.
            let mut tokens = writer.tokens.clone();
            tokens.resize(MAX_TOKENS, PADDING);
            let so_far = Tensor::new(&[1, MAX_TOKENS, EMBEDDING], &self.embeddings.look_up(&tokens)?)?;

            let scores = self
                .decoder
                .run(&[("decoder_inputs_embeds", &so_far), ("encoder_hidden_states", &seen)])?;

            if !writer.write(&scores.row(writer.tokens.len() - 1)?) {
                break;
            }
        }

        Ok(self.vocabulary.to_text(&writer.tokens))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::perception::icons::files::models_folder;
    use std::time::Instant;

    /// Needs the downloaded models: cargo test -- --ignored --nocapture describes_icons
    #[test]
    #[ignore]
    fn describes_icons() {
        let picture = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/icons.png");
        let picture = image::open(picture).unwrap().to_rgb8();

        let started = Instant::now();
        let captioner = Captioner::load(&models_folder()).unwrap();
        println!("loaded in {:?}", started.elapsed());

        let started = Instant::now();
        let captions = [78, 278, 478, 678].map(|x| {
            let icon = imageops::crop_imm(&picture, x, 26, 44, 44).to_image();
            captioner.describe(&icon).unwrap().to_lowercase()
        });
        println!("{captions:?} in {:?}", started.elapsed());

        assert!(captions[0].contains("search") || captions[0].contains("magnif"));
        assert!(captions[1].contains("close") || captions[1].contains("cancel"));
    }
}
