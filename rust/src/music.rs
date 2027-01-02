//! Key colours that follow the sound of the computer.

use crate::Result;
use crate::keys::KEYS;
use crate::lang::tr;
use crate::store;
use crate::usb::{self, Colors};
use std::f32::consts::{PI, TAU};
use std::io::Read;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const RATE: usize = 48_000;
const WINDOW: usize = 2048;
const BANDS: usize = 16;
const ROWS: f32 = 6.0;

/// The last samples, with the time when they came.
struct Sound {
    samples: Vec<f32>,
    updated: Instant,
    ended: bool,
}

/// Stops the recording program when dropped.
struct Recorder(Child);

impl Drop for Recorder {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn listen(mut output: ChildStdout, sound: &Mutex<Sound>) {
    let mut bytes = [0; 1024];
    while output.read_exact(&mut bytes).is_ok() {
        let mut sound = sound.lock().unwrap();
        let samples = bytes.as_chunks::<4>().0;
        sound.samples.drain(..samples.len());
        sound
            .samples
            .extend(samples.iter().map(|&sample| f32::from_le_bytes(sample)));
        sound.updated = Instant::now();
    }
    sound.lock().unwrap().ended = true;
}

/// Records what the speakers play, not the microphone.
fn record() -> Result<(Recorder, Arc<Mutex<Sound>>)> {
    let missing = tr(
        "Could not record the sound. The program \"parec\" from the PulseAudio tools is needed.",
        "Не удалось получить звук. Нужна программа \"parec\" из утилит PulseAudio.",
    );
    let mut child = Command::new("parec")
        .args(["--device=@DEFAULT_MONITOR@", "--format=float32le"])
        .args(["--channels=1", "--latency-msec=20"])
        .arg(format!("--rate={RATE}"))
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| missing)?;
    let output = child.stdout.take().ok_or(missing)?;
    let recorder = Recorder(child);
    let sound = Arc::new(Mutex::new(Sound {
        samples: vec![0.0; WINDOW],
        updated: Instant::now(),
        ended: false,
    }));
    let shared = sound.clone();
    std::thread::spawn(move || listen(output, &shared));
    Ok((recorder, sound))
}

/// Magnitudes of the lower half of the spectrum.
fn spectrum(samples: &[f32]) -> Vec<f32> {
    let n = samples.len();
    let shift = usize::BITS - n.ilog2();
    let mut values = vec![(0.0, 0.0); n];
    for (index, sample) in samples.iter().enumerate() {
        // The window removes false frequencies that come from cutting the sound.
        let window = 0.5 - 0.5 * (TAU * index as f32 / n as f32).cos();
        values[index.reverse_bits() >> shift] = (sample * window, 0.0);
    }
    let mut half = 1;
    while half < n {
        for start in (0..n).step_by(half * 2) {
            for offset in 0..half {
                let (sin, cos) = (-PI * offset as f32 / half as f32).sin_cos();
                let (a, b) = (values[start + offset], values[start + offset + half]);
                let turned = (b.0 * cos - b.1 * sin, b.0 * sin + b.1 * cos);
                values[start + offset] = (a.0 + turned.0, a.1 + turned.1);
                values[start + offset + half] = (a.0 - turned.0, a.1 - turned.1);
            }
        }
        half *= 2;
    }
    values[..n / 2]
        .iter()
        .map(|(re, im)| re.hypot(*im) * 4.0 / n as f32)
        .collect()
}

/// The loudest frequency of each band. The bands widen towards high notes, as hearing does.
fn bands(samples: &[f32]) -> [f32; BANDS] {
    let spectrum = spectrum(samples);
    let bin = |band: usize| {
        let frequency = 50.0 * 240f32.powf(band as f32 / BANDS as f32);
        (frequency * samples.len() as f32 / RATE as f32).round() as usize
    };
    std::array::from_fn(|band| {
        let start = bin(band);
        let end = bin(band + 1).max(start + 1);
        spectrum[start..end].iter().copied().fold(0.0, f32::max)
    })
}

struct Meter {
    levels: [f32; BANDS],
    loudest: f32,
}

impl Meter {
    /// Levels from 0 to 1 that rise at once, fall smoothly and do not depend on the volume.
    fn update(&mut self, bands: [f32; BANDS]) {
        let peak = bands.iter().copied().fold(0.0, f32::max);
        // The lower limit keeps silence dark.
        self.loudest = peak.max(self.loudest * 0.995).max(0.003);
        for (level, band) in self.levels.iter_mut().zip(bands) {
            *level = (band / self.loudest).sqrt().max(*level - 0.08);
        }
    }

    fn colors(&self) -> Colors {
        KEYS.each_ref().map(|key| {
            let band = usize::from((key.column + key.width / 2) / 4).min(BANDS - 1);
            let height = ROWS - 1.0 - f32::from(key.row);
            let light = (self.levels[band] * ROWS - height).clamp(0.0, 1.0);
            let hue = band as f32 / BANDS as f32;
            [0.0, 1.0 / 3.0, 2.0 / 3.0].map(|shift| {
                let distance = (hue - shift + 0.5).rem_euclid(1.0) - 0.5;
                let channel = (2.0 - distance.abs() * 6.0).clamp(0.0, 1.0);
                (channel * light * 255.0) as u8
            })
        })
    }
}

/// Runs until `stop` is set, then returns the saved lighting.
pub fn play(stop: &AtomicBool) -> Result<()> {
    usb::require_cable()?;
    let (_recorder, sound) = record()?;
    let mut meter = Meter {
        levels: [0.0; BANDS],
        loudest: 0.0,
    };
    let streamed = usb::stream(|| {
        if stop.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let samples = {
            let sound = sound.lock().unwrap();
            if sound.ended {
                return Err(usb::failure(tr(
                    "The sound recording has stopped.",
                    "Запись звука прервалась.",
                )));
            }
            // Nothing comes while the speakers are idle.
            if sound.updated.elapsed() < Duration::from_millis(200) {
                sound.samples.clone()
            } else {
                vec![0.0; WINDOW]
            }
        };
        meter.update(bands(&samples));
        Ok(Some(meter.colors()))
    });
    let restored = store::restore_lighting();
    streamed?;
    restored
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(frequency: f32, volume: f32) -> Vec<f32> {
        (0..WINDOW)
            .map(|index| volume * (TAU * frequency * index as f32 / RATE as f32).sin())
            .collect()
    }

    #[test]
    fn a_tone_lights_its_own_columns() {
        for (frequency, expected) in [(50.0, 0), (1000.0, 8), (10_000.0, 15)] {
            let bands = bands(&tone(frequency, 0.5));
            let loudest = (0..BANDS).max_by(|&a, &b| bands[a].total_cmp(&bands[b]));
            assert_eq!(loudest, Some(expected), "{frequency} Hz");
            assert!((bands[expected] - 0.5).abs() < 0.1, "{}", bands[expected]);
        }
    }

    #[test]
    fn volume_does_not_matter_and_silence_is_dark() {
        let colors = |volume| {
            let mut meter = Meter {
                levels: [0.0; BANDS],
                loudest: 0.0,
            };
            meter.update(bands(&tone(1000.0, volume)));
            meter.colors()
        };
        let lit = |colors: Colors| colors.iter().filter(|&&color| color != [0; 3]).count();
        assert!(lit(colors(0.9)) >= 6);
        assert_eq!(lit(colors(0.9)), lit(colors(0.1)));
        assert_eq!(lit(colors(0.0)), 0);
    }
}
