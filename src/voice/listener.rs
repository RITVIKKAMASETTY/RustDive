/// Louder than this counts as speech. Quiet rooms are usually well below it.
const SPEECH_LEVEL: f32 = 0.01;

const QUIET_BEFORE_STOPPING: f64 = 1.5;
const MAX_WAIT_FOR_SPEECH: f64 = 8.0;
const MAX_LENGTH: f64 = 30.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum State {
    WaitingForSpeech,
    Speaking,
    Finished,
    HeardNothing,
}

/// Works out when someone has started and finished talking.
pub struct Listener {
    rate: f64,
    seconds: f64,
    quiet_seconds: f64,
    heard_speech: bool,
}

impl Listener {
    pub fn new(rate: u32) -> Self {
        Self {
            rate: f64::from(rate),
            seconds: 0.0,
            quiet_seconds: 0.0,
            heard_speech: false,
        }
    }

    /// Takes the next piece of sound and says what to do.
    pub fn hear(&mut self, samples: &[f32]) -> State {
        let length = samples.len() as f64 / self.rate;
        self.seconds += length;

        if loudness(samples) >= SPEECH_LEVEL {
            self.heard_speech = true;
            self.quiet_seconds = 0.0;
        } else {
            self.quiet_seconds += length;
        }

        match self.heard_speech {
            true if self.quiet_seconds >= QUIET_BEFORE_STOPPING => State::Finished,
            true if self.seconds >= MAX_LENGTH => State::Finished,
            true => State::Speaking,
            false if self.seconds >= MAX_WAIT_FOR_SPEECH => State::HeardNothing,
            false => State::WaitingForSpeech,
        }
    }
}

/// The average strength of the sound (root mean square).
fn loudness(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }

    let total: f32 = samples.iter().map(|sample| sample * sample).sum();
    (total / samples.len() as f32).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    const HALF_SECOND_OF_SPEECH: [f32; 50] = [0.2; 50];
    const HALF_SECOND_OF_QUIET: [f32; 50] = [0.001; 50];

    #[test]
    fn stops_after_the_speaker_goes_quiet() {
        let mut listener = Listener::new(100);

        assert_eq!(listener.hear(&HALF_SECOND_OF_QUIET), State::WaitingForSpeech);
        assert_eq!(listener.hear(&HALF_SECOND_OF_SPEECH), State::Speaking);
        assert_eq!(listener.hear(&HALF_SECOND_OF_QUIET), State::Speaking);
        assert_eq!(listener.hear(&HALF_SECOND_OF_QUIET), State::Speaking);
        assert_eq!(listener.hear(&HALF_SECOND_OF_QUIET), State::Finished);
    }

    #[test]
    fn short_pauses_do_not_end_the_recording() {
        let mut listener = Listener::new(100);

        for _ in 0..5 {
            assert_eq!(listener.hear(&HALF_SECOND_OF_SPEECH), State::Speaking);
            assert_eq!(listener.hear(&HALF_SECOND_OF_QUIET), State::Speaking);
        }
    }

    #[test]
    fn gives_up_when_nobody_speaks_or_never_stops() {
        let mut silent = Listener::new(100);
        let last = (0..16).map(|_| silent.hear(&HALF_SECOND_OF_QUIET)).last();
        assert_eq!(last, Some(State::HeardNothing));

        let mut endless = Listener::new(100);
        let last = (0..60).map(|_| endless.hear(&HALF_SECOND_OF_SPEECH)).last();
        assert_eq!(last, Some(State::Finished));
    }
}
