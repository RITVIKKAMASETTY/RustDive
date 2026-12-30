use anyhow::Result;
use hound::{SampleFormat, WavSpec, WavWriter};
use std::{io::Cursor, time::Duration};

/// Sound with a single channel, where each sample is between -1.0 and 1.0.
#[derive(Debug, Clone, PartialEq)]
pub struct Recording {
    pub samples: Vec<f32>,
    /// Samples per second.
    pub rate: u32,
}

impl Recording {
    pub fn length(&self) -> Duration {
        Duration::from_secs_f64(self.samples.len() as f64 / f64::from(self.rate))
    }

    /// True if there isn't even background noise, which means the microphone is blocked or off.
    pub fn is_dead_silent(&self) -> bool {
        self.samples.iter().all(|sample| sample.abs() < 0.00001)
    }

    /// Makes a WAV file in memory. Nothing is written to disk.
    pub fn to_wav(&self) -> Result<Vec<u8>> {
        let spec = WavSpec {
            channels: 1,
            sample_rate: self.rate,
            bits_per_sample: 16,
            sample_format: SampleFormat::Int,
        };

        let mut file = Cursor::new(Vec::new());
        let mut writer = WavWriter::new(&mut file, spec)?;
        for sample in &self.samples {
            writer.write_sample((sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16)?;
        }
        writer.finalize()?;

        Ok(file.into_inner())
    }
}

/// Microphones may record several channels as left, right, left, right... This averages them.
pub fn mix_to_mono(samples: &[f32], channels: usize) -> Vec<f32> {
    samples
        .chunks_exact(channels.max(1))
        .map(|moment| moment.iter().sum::<f32>() / moment.len() as f32)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixes_channels_together() {
        assert_eq!(mix_to_mono(&[0.0, 1.0, 0.5, 0.5], 2), vec![0.5, 0.5]);
        assert_eq!(mix_to_mono(&[0.1, 0.2], 1), vec![0.1, 0.2]);
    }

    #[test]
    fn makes_a_readable_wav() {
        let recording = Recording { samples: vec![0.0, 1.0, -1.0, 5.0], rate: 16_000 };
        let wav = recording.to_wav().unwrap();

        let mut reader = hound::WavReader::new(Cursor::new(wav)).unwrap();
        assert_eq!(reader.spec().sample_rate, 16_000);

        let samples: Vec<i16> = reader.samples().map(Result::unwrap).collect();
        assert_eq!(samples, vec![0, 32767, -32767, 32767]);
    }

    #[test]
    fn knows_a_blocked_microphone_from_a_quiet_room() {
        assert!(Recording { samples: vec![0.0; 100], rate: 100 }.is_dead_silent());
        assert!(!Recording { samples: vec![0.001; 100], rate: 100 }.is_dead_silent());
    }
}
