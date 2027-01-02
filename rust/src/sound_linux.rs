//! Records what the speakers play, not the microphone.

use crate::Result;
use crate::lang::tr;
use crate::music::Sound;
use std::io::Read;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex};

const RATE: u32 = 48_000;

/// Stops the recording program when dropped.
pub struct Recorder(Child);

impl Drop for Recorder {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn listen(mut output: ChildStdout, sound: &Mutex<Sound>) {
    let mut bytes = [0; 1024];
    while output.read_exact(&mut bytes).is_ok() {
        let samples = bytes.as_chunks::<4>().0.iter();
        let samples = samples.map(|&sample| f32::from_le_bytes(sample));
        sound.lock().unwrap().add(samples);
    }
    sound.lock().unwrap().end();
}

pub fn record() -> Result<(Recorder, Arc<Mutex<Sound>>)> {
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
    let sound = Arc::new(Mutex::new(Sound::new(RATE)));
    let shared = sound.clone();
    std::thread::spawn(move || listen(output, &shared));
    Ok((recorder, sound))
}
