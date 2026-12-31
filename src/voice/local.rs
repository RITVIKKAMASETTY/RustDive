//! Turns speech into text on this Mac with Whisper, so nothing that's said gets sent anywhere.

use super::recording::Recording;
use anyhow::{Context, Result, bail};
use std::{path::PathBuf, sync::Once};
use whisper_rs::{
    FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters, WhisperState,
    install_logging_hooks,
};

const MODEL: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/models/whisper/ggml-small.en-q5_1.bin");
/// The only rate Whisper understands.
const RATE: u32 = 16_000;
/// Whisper ignores anything shorter than a second, so short words get some quiet added.
const MIN_SAMPLES: usize = RATE as usize * 5 / 4;

pub struct LocalReader(WhisperState);

impl LocalReader {
    pub fn is_available() -> bool {
        PathBuf::from(MODEL).exists()
    }

    pub fn load() -> Result<Self> {
        if !Self::is_available() {
            bail!("Run scripts/download-speech-model.sh first (190 MB)");
        }

        // Without this, Whisper prints pages of details to the terminal.
        static QUIET: Once = Once::new();
        QUIET.call_once(install_logging_hooks);

        let state = WhisperContext::new_with_params(MODEL, WhisperContextParameters::default())
            .and_then(|context| context.create_state())
            .context("Could not load the speech model")?;

        Ok(Self(state))
    }

    /// Always returns something, because Whisper writes a word or two even for noise.
    pub fn read(&mut self, recording: &Recording) -> Result<String> {
        let mut samples = recording.at_rate(RATE).samples;
        if samples.len() < MIN_SAMPLES {
            samples.resize(MIN_SAMPLES, 0.0);
        }

        let mut settings = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        settings.set_language(Some("en"));
        // Don't give it a hint of what to expect: it then "hears" the hint in loud noise.
        settings.set_no_context(true);
        settings.set_no_timestamps(true);
        settings.set_suppress_nst(true);
        settings.set_print_progress(false);
        settings.set_print_realtime(false);
        settings.set_print_special(false);
        settings.set_print_timestamps(false);

        self.0.full(settings, &samples).context("Could not understand the recording")?;

        let mut text = String::new();
        for part in self.0.as_iter() {
            text += &part.to_str_lossy()?;
        }

        Ok(text.trim().to_string())
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::{env, fs, process, process::Command, time::Instant};

    /// Makes a recording of the Mac's own voice, so tests need no microphone.
    pub fn spoken(text: &str) -> Recording {
        let name = format!("rustdive-{}-{}.wav", process::id(), text.len());
        let file = env::temp_dir().join(name);
        let made = Command::new("say")
            .args(["--data-format=LEI16@22050", "-o"])
            .arg(&file)
            .args(["--", text])
            .status()
            .unwrap();
        assert!(made.success());

        let mut wav = hound::WavReader::open(&file).unwrap();
        let rate = wav.spec().sample_rate;
        let samples = wav.samples::<i16>().map(|sample| f32::from(sample.unwrap()) / 32768.0).collect();
        fs::remove_file(file).unwrap();

        Recording { samples, rate }
    }

    /// Needs the speech model: cargo test -- --ignored --nocapture understands_speech
    #[test]
    #[ignore]
    fn understands_speech() {
        let mut reader = LocalReader::load().unwrap();

        for (said, expected) in [
            ("Computer, open TextEdit.", "textedit"),
            ("Computer, open Calculator and work out 12 times 34.", "calculator"),
            ("Computer, stop.", "stop"),
            ("Shall we get some lunch later?", "lunch"),
            ("Computer, type hello world.", "hello"),
            ("Computer, press save.", "save"),
        ] {
            let recording = spoken(said);
            let started = Instant::now();
            let heard = reader.read(&recording).unwrap();
            println!("{:.1}s of speech read in {:?}: {heard:?}", recording.length().as_secs_f64(), started.elapsed());

            assert!(heard.to_lowercase().replace(' ', "").contains(expected), "{heard}");
            assert_eq!(heard.to_lowercase().contains("computer"), said.contains("Computer"));
        }

        // Noise must not turn into a command.
        for loudness in [0.0, 0.003, 0.05, 0.3] {
            let mut random = 1u32;
            let samples = (0..RATE * 2).map(|_| {
                random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (random as f32 / u32::MAX as f32 - 0.5) * loudness
            });
            let heard = reader.read(&Recording { samples: samples.collect(), rate: RATE }).unwrap();
            println!("noise at {loudness}: {heard:?}");
            assert!(!heard.to_lowercase().contains("computer"), "{heard}");
        }
    }
}
