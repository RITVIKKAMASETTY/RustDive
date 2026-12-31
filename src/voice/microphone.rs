use super::{
    listener::{Listener, State},
    permission::ensure_microphone,
    recording::{Recording, mix_to_mono},
};
use anyhow::{Context, Result, bail};
use cpal::{
    Device, ErrorKind, SampleFormat, Stream, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use std::{
    sync::mpsc::{self, Receiver, Sender},
    time::Duration,
};

const NO_SOUND_TIMEOUT: Duration = Duration::from_secs(5);

/// The default microphone, turned on. It turns off when this goes away.
pub struct Microphone {
    pub rate: u32,
    channels: usize,
    pieces: Receiver<Vec<f32>>,
    _stream: Stream,
}

impl Microphone {
    pub fn open() -> Result<Self> {
        ensure_microphone()?;

        let device = cpal::default_host()
            .default_input_device()
            .context("No microphone found")?;
        let supported = device.default_input_config()?;
        let format = supported.sample_format();
        let config: StreamConfig = supported.into();
        let (rate, channels) = (config.sample_rate, usize::from(config.channels));

        // The microphone runs on its own thread and sends us each piece of sound.
        let (sender, pieces) = mpsc::channel();
        let stream = open_stream(&device, config, format, sender)?;
        stream.play()?;

        Ok(Self { rate, channels, pieces, _stream: stream })
    }

    /// Waits for the next piece of sound.
    pub fn next(&self) -> Result<Vec<f32>> {
        let piece = self
            .pieces
            .recv_timeout(NO_SOUND_TIMEOUT)
            .context("The microphone stopped sending sound")?;

        Ok(mix_to_mono(&piece, self.channels))
    }
}

/// Records from the default microphone until the speaker goes quiet.
pub fn record_speech() -> Result<Recording> {
    let microphone = Microphone::open()?;
    let mut listener = Listener::new(microphone.rate);
    let mut recording = Recording { samples: Vec::new(), rate: microphone.rate };

    loop {
        let mono = microphone.next()?;
        let state = listener.hear(&mono);
        recording.samples.extend(mono);

        match state {
            State::WaitingForSpeech | State::Speaking => {}
            State::Finished => return Ok(recording),
            State::HeardNothing if recording.is_dead_silent() => bail!(
                "The microphone sends no sound at all. Check the input volume in System Settings > Sound"
            ),
            State::HeardNothing => bail!("I didn't hear anything"),
        }
    }
}

fn open_stream(
    device: &Device,
    config: StreamConfig,
    format: SampleFormat,
    sender: Sender<Vec<f32>>,
) -> Result<Stream> {
    let on_error = |error: cpal::Error| {
        // A busy Mac sometimes loses a tiny bit of sound. It carries on by itself.
        if error.kind() != ErrorKind::Xrun {
            eprintln!("Microphone problem: {error}");
        }
    };

    // Sending only fails once we've stopped listening, so that's safe to ignore.
    let stream = match format {
        SampleFormat::F32 => device.build_input_stream(
            config,
            move |sound: &[f32], _: &_| {
                sender.send(sound.to_vec()).ok();
            },
            on_error,
            None,
        )?,
        SampleFormat::I16 => device.build_input_stream(
            config,
            move |sound: &[i16], _: &_| {
                let sound = sound.iter().map(|sample| f32::from(*sample) / 32768.0);
                sender.send(sound.collect()).ok();
            },
            on_error,
            None,
        )?,
        other => bail!("This microphone's sound format ({other}) isn't supported"),
    };

    Ok(stream)
}
