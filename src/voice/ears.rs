use super::{local::LocalReader, microphone::Microphone, recording::Recording, sentences::Sentences};
use anyhow::{Result, bail};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

/// Sound takes a moment to fade from the room after the speaker stops.
const ECHO: Duration = Duration::from_millis(400);
/// A working microphone always picks up a little noise, so this many seconds of nothing at all
/// means that something is wrong.
const MAX_DEAD_SILENCE: u32 = 5;

/// Listens all the time on its own thread, and turns each sentence into text on this Mac.
/// The microphone turns off when this goes away.
pub struct Ears {
    sentences: UnboundedReceiver<Result<String>>,
    covered: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Ears {
    pub fn open() -> Result<Self> {
        // Load first, so the microphone never turns on for nothing.
        let reader = LocalReader::load()?;

        // The microphone can't move between threads, so it's opened on the new one.
        Ok(Self::start(reader, || {
            let microphone = Microphone::open()?;
            Ok((microphone.rate, move || microphone.next()))
        }))
    }

    /// `open` returns the sound's rate and a way to get the next piece.
    fn start<N>(mut reader: LocalReader, open: impl FnOnce() -> Result<(u32, N)> + Send + 'static) -> Self
    where
        N: FnMut() -> Result<Vec<f32>>,
    {
        let (send, sentences) = unbounded_channel();
        let covered = Arc::new(AtomicBool::new(false));

        let is_covered = covered.clone();
        let thread = thread::spawn(move || {
            let result = open().and_then(|(rate, next_piece)| {
                let read = |sentence: &Recording| reader.read(sentence);
                listen(rate, next_piece, read, &is_covered, &send)
            });
            if let Err(error) = result {
                send.send(Err(error)).ok();
            }
        });

        Self { sentences, covered, thread: Some(thread) }
    }

    /// Waits for the next sentence. `None` means the microphone has stopped for good.
    pub async fn next(&mut self) -> Option<Result<String>> {
        self.sentences.recv().await
    }

    /// Does something noisy, such as speaking, without hearing it.
    pub fn while_covered<T>(&mut self, work: impl FnOnce() -> T) -> T {
        self.covered.store(true, Ordering::Relaxed);
        let result = work();
        thread::sleep(ECHO);
        self.covered.store(false, Ordering::Relaxed);

        result
    }
}

impl Drop for Ears {
    /// Waits for the thread to put the speech model away. Whisper crashes if the program ends first.
    fn drop(&mut self) {
        self.sentences.close();
        if let Some(thread) = self.thread.take() {
            thread.join().ok();
        }
    }
}

/// Goes on until nobody wants to know any more, or the sound stops.
fn listen(
    rate: u32,
    mut next_piece: impl FnMut() -> Result<Vec<f32>>,
    mut read: impl FnMut(&Recording) -> Result<String>,
    covered: &AtomicBool,
    send: &UnboundedSender<Result<String>>,
) -> Result<()> {
    let mut sentences = Sentences::new(rate);
    let mut heard_anything = false;
    let mut silent_samples = 0;

    while !send.is_closed() {
        let piece = next_piece()?;

        heard_anything = heard_anything || piece.iter().any(|sample| *sample != 0.0);
        if !heard_anything {
            silent_samples += piece.len();
            if silent_samples > (rate * MAX_DEAD_SILENCE) as usize {
                bail!(
                    "The microphone sends no sound at all. Check the input in System Settings > Sound, \
                     and that this app may use the microphone in Privacy & Security"
                );
            }
        }

        if covered.load(Ordering::Relaxed) {
            sentences.forget();
        } else if let Some(sentence) = sentences.hear(&piece) {
            send.send(read(&sentence)).ok();
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voice::{
        local::tests::spoken,
        wake_word::{Heard, understand},
    };
    use anyhow::bail;

    /// Plays some sound through `listen` and returns what was heard.
    fn play(
        sound: &Recording,
        covered: bool,
        read: impl FnMut(&Recording) -> Result<String>,
    ) -> Vec<String> {
        let (send, mut heard) = unbounded_channel();
        let mut pieces = sound.samples.chunks(200);
        let next = || match pieces.next() {
            Some(piece) => Ok(piece.to_vec()),
            None => bail!("no more sound"),
        };

        assert!(listen(sound.rate, next, read, &AtomicBool::new(covered), &send).is_err());

        std::iter::from_fn(|| heard.try_recv().ok()).map(Result::unwrap).collect()
    }

    fn with_quiet_after(mut sound: Recording, seconds: u32) -> Recording {
        sound.samples.extend(vec![0.0; (sound.rate * seconds) as usize]);
        sound
    }

    #[test]
    fn hears_nothing_while_covered() {
        let sound = with_quiet_after(Recording { samples: vec![0.5; 2000], rate: 1000 }, 3);

        assert_eq!(play(&sound, false, |_| Ok("hello".to_string())), ["hello"]);
        assert!(play(&sound, true, |_| Ok("hello".to_string())).is_empty());
    }

    #[test]
    fn notices_a_microphone_that_sends_nothing() {
        let (send, _heard) = unbounded_channel();
        let nothing = || Ok(vec![0.0; 500]);
        let read = |_: &Recording| Ok(String::new());

        let error = listen(1000, nothing, read, &AtomicBool::new(false), &send).unwrap_err();
        assert!(error.to_string().contains("no sound at all"));
    }

    /// If the model is still loaded when the tests end, Whisper crashes the program.
    /// Needs the speech model: cargo test -- --ignored puts_the_model_away
    #[test]
    #[ignore]
    fn puts_the_model_away() {
        let quiet_room = || {
            thread::sleep(Duration::from_millis(10));
            Ok(vec![0.001; 160])
        };
        let ears = Ears::start(LocalReader::load().unwrap(), move || Ok((16_000, quiet_room)));
        thread::sleep(Duration::from_millis(200));

        drop(ears);
    }

    /// Needs the speech model: cargo test -- --ignored --nocapture hears_only_what
    #[test]
    #[ignore]
    fn hears_only_what_is_meant_for_it() {
        let mut reader = LocalReader::load().unwrap();
        let mut sound = with_quiet_after(spoken("Shall we get some lunch later?"), 2);
        for text in ["Computer, open Calculator.", "I bought a new computer yesterday.", "Computer, stop."] {
            sound.samples.extend(with_quiet_after(spoken(text), 2).samples);
        }

        let heard = play(&sound, false, |sentence| reader.read(sentence));
        println!("{heard:?}");

        let meant: Vec<_> = heard.iter().map(|text| understand(text)).collect();
        assert_eq!(meant.len(), 4);
        assert!(matches!(&meant[1], Heard::Task(task) if task.to_lowercase() == "open calculator"));
        assert_eq!(meant[3], Heard::Stop);
        assert!(meant[0] == Heard::NotForUs && meant[2] == Heard::NotForUs);
    }
}
