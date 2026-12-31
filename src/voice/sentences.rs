use super::{
    listener::{Listener, State},
    recording::Recording,
};
use std::collections::VecDeque;

/// Kept from before the speech was noticed, because words start softly.
const LEAD_IN: f64 = 0.5;
/// A cough or a door is shorter than this.
const MIN_SPEECH: f64 = 0.25;

/// Cuts a never-ending stream of sound into separate sentences.
pub struct Sentences {
    rate: u32,
    listener: Listener,
    sound: VecDeque<f32>,
}

impl Sentences {
    pub fn new(rate: u32) -> Self {
        Self { rate, listener: Listener::new(rate), sound: VecDeque::new() }
    }

    /// Takes the next piece of sound. Returns a sentence when someone has just finished one.
    pub fn hear(&mut self, samples: &[f32]) -> Option<Recording> {
        self.sound.extend(samples);

        match self.listener.hear(samples) {
            State::Speaking => None,
            State::WaitingForSpeech | State::HeardNothing => {
                // Nobody is talking, so forget all but the last moment.
                let keep = (LEAD_IN * f64::from(self.rate)) as usize;
                self.sound.drain(..self.sound.len().saturating_sub(keep));
                None
            }
            State::Finished => {
                let is_speech = self.listener.speech_seconds() >= MIN_SPEECH;
                self.listener.start_again();
                let samples = std::mem::take(&mut self.sound).into();

                is_speech.then_some(Recording { samples, rate: self.rate })
            }
        }
    }

    /// Throws away an unfinished sentence.
    pub fn forget(&mut self) {
        self.listener.start_again();
        self.sound.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 1000;

    fn sound(loudness: f32, seconds: f64) -> Vec<f32> {
        // Going up and down like real sound.
        (0..(seconds * f64::from(RATE)) as usize)
            .map(|index| if index % 2 == 0 { loudness } else { -loudness })
            .collect()
    }

    fn cut(parts: &[(f32, f64)]) -> Vec<f64> {
        let mut sentences = Sentences::new(RATE);
        parts
            .iter()
            .flat_map(|(loudness, seconds)| sound(*loudness, *seconds))
            .collect::<Vec<_>>()
            .chunks(10)
            .filter_map(|piece| sentences.hear(piece))
            .map(|recording| recording.length().as_secs_f64())
            .collect()
    }

    #[test]
    fn finds_each_sentence_however_long_the_silence() {
        let lengths = cut(&[(0.001, 60.0), (0.2, 2.0), (0.001, 30.0), (0.2, 1.0), (0.001, 5.0)]);

        assert_eq!(lengths.len(), 2);
        // The lead-in, the speech and the quiet that ended it, not the long silence.
        assert!((3.0..4.5).contains(&lengths[0]), "{lengths:?}");
    }

    #[test]
    fn ignores_short_knocks() {
        assert!(cut(&[(0.001, 1.0), (0.5, 0.05), (0.001, 5.0)]).is_empty());
    }

    #[test]
    fn works_next_to_a_loud_fan() {
        // The fan alone is louder than speech needs to be in a quiet room.
        let fan = 0.03;
        let lengths = cut(&[(fan, 40.0), (0.3, 2.0), (fan, 5.0)]);

        assert_eq!(lengths.last().map(|length| *length < 5.0), Some(true), "{lengths:?}");
        assert!(lengths.len() <= 2, "{lengths:?}");
    }
}
