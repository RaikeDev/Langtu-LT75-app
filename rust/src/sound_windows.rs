//! Records what the speakers play, not the microphone.

use crate::Result;
use crate::lang::{tr, trf};
use crate::music::Sound;
use cpal::ErrorKind;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::{Arc, Mutex};

pub fn record() -> Result<(cpal::Stream, Arc<Mutex<Sound>>)> {
    let device = cpal::default_host().default_output_device().ok_or(tr(
        "Could not record the sound: the computer has no sound output.",
        "Не удалось получить звук: в компьютере нет устройства для его вывода.",
    ))?;
    let failed = |error: cpal::Error| {
        trf!(
            "Could not record the sound: {error}",
            "Не удалось получить звук: {error}"
        )
    };
    let config = device.default_output_config().map_err(failed)?.config();
    let channels = usize::from(config.channels);
    let sound = Arc::new(Mutex::new(Sound::new(config.sample_rate)));
    let (input, state) = (sound.clone(), sound.clone());
    // Windows records an output device when it is opened as an input. It mixes sound in f32.
    let stream = device
        .build_input_stream(
            config,
            move |samples: &[f32], _| {
                let frames = samples.chunks_exact(channels);
                let mono = frames.map(|frame| frame.iter().sum::<f32>() / channels as f32);
                input.lock().unwrap().add(mono);
            },
            move |error| {
                if !matches!(
                    error.kind(),
                    ErrorKind::DeviceChanged | ErrorKind::RealtimeDenied
                ) {
                    state.lock().unwrap().end();
                }
            },
            None,
        )
        .map_err(failed)?;
    stream.play().map_err(failed)?;
    Ok((stream, sound))
}
