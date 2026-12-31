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

    /// The same sound with a different number of samples per second. Each new sample is the average
    /// of the old ones it covers, or a copy when there are too few.
    pub fn at_rate(&self, rate: u32) -> Self {
        let step = f64::from(self.rate) / f64::from(rate);
        let count = (self.samples.len() as f64 / step) as usize;

        let samples = (0..count)
            .map(|index| {
                let start = (index as f64 * step) as usize;
                let end = (((index + 1) as f64 * step) as usize).clamp(start + 1, self.samples.len());
                let covered = &self.samples[start..end];

                covered.iter().sum::<f32>() / covered.len() as f32
            })
            .collect();

        Self { samples, rate }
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
    fn changes_the_rate_but_not_the_length() {
        let fast = Recording { samples: vec![0.0, 0.2, 0.4, 1.0, 1.0, 1.0], rate: 48_000 };
        let slow = fast.at_rate(16_000);

        assert_eq!(slow.rate, 16_000);
        assert_eq!(slow.samples.len(), 2);
        assert!((slow.samples[0] - 0.2).abs() < 0.001 && slow.samples[1] == 1.0);
        assert_eq!(slow.at_rate(32_000).samples.len(), 4);

        let other = Recording { samples: vec![0.5; 44_100], rate: 44_100 }.at_rate(16_000);
        assert_eq!(other.length(), Duration::from_secs(1));
    }

    #[test]
    fn knows_a_blocked_microphone_from_a_quiet_room() {
        assert!(Recording { samples: vec![0.0; 100], rate: 100 }.is_dead_silent());
        assert!(!Recording { samples: vec![0.001; 100], rate: 100 }.is_dead_silent());
    }
}
