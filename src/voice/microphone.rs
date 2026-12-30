use super::{
    listener::{Listener, State},
    recording::{Recording, mix_to_mono},
};
use anyhow::{Context, Result, bail};
use cpal::{
    Device, SampleFormat, Stream, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use std::{
    sync::mpsc::{self, Sender},
    time::Duration,
};

const NO_SOUND_TIMEOUT: Duration = Duration::from_secs(5);

/// Records from the default microphone until the speaker goes quiet.
pub fn record_speech() -> Result<Recording> {
    let device = cpal::default_host()
        .default_input_device()
        .context("No microphone found")?;
    let supported = device.default_input_config()?;
    let format = supported.sample_format();
    let config: StreamConfig = supported.into();
    let (rate, channels) = (config.sample_rate, usize::from(config.channels));

    // The microphone runs on its own thread and sends us each piece of sound.
    let (sender, receiver) = mpsc::channel();
    let stream = open_stream(&device, config, format, sender)?;
    stream.play()?;

    let mut listener = Listener::new(rate);
    let mut recording = Recording { samples: Vec::new(), rate };

    loop {
        let piece = receiver
            .recv_timeout(NO_SOUND_TIMEOUT)
            .context("The microphone stopped sending sound")?;
        let mono = mix_to_mono(&piece, channels);

        let state = listener.hear(&mono);
        recording.samples.extend(mono);

        match state {
            State::WaitingForSpeech | State::Speaking => {}
            State::Finished => return Ok(recording),
            State::HeardNothing if recording.is_dead_silent() => bail!(
                "The microphone is blocked or muted. Enable it for the app you run this from in \
                 System Settings > Privacy & Security > Microphone, then quit and reopen that app."
            ),
            State::HeardNothing => bail!("I didn't hear anything"),
        }
    }
    // `stream` is dropped when this function ends, which turns the microphone off.
}

fn open_stream(
    device: &Device,
    config: StreamConfig,
    format: SampleFormat,
    sender: Sender<Vec<f32>>,
) -> Result<Stream> {
    let on_error = |error: cpal::Error| eprintln!("Microphone problem: {error}");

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
