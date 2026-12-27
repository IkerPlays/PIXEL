//! Real-time output of a list of voices through the default audio device.

use crate::audio::{mix_at, Voice};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SizedSample};
use pixel_core::{Error, Result};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

struct Shared {
    voices: Mutex<Vec<Voice>>,
    /// Current position in microseconds.
    position: AtomicU64,
}

pub struct Player {
    shared: Arc<Shared>,
    stream: cpal::Stream,
}

fn fail(e: impl std::fmt::Display) -> Error {
    Error::msg(format!("audio output: {e}"))
}

fn build<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    shared: Arc<Shared>,
) -> Result<cpal::Stream> {
    let channels = config.channels as usize;
    let step = 1.0 / config.sample_rate as f64;
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _| {
                let start = shared.position.load(Ordering::Relaxed) as f64 / 1e6;
                let mut time = start;
                // Never block the audio thread: output silence if the list is being edited.
                let voices = shared.voices.try_lock();
                for frame in data.chunks_mut(channels) {
                    let (l, r) = voices.as_ref().map_or((0.0, 0.0), |v| mix_at(v, time));
                    for (i, out) in frame.iter_mut().enumerate() {
                        let s = match i {
                            0 if channels == 1 => (l + r) * 0.5,
                            0 => l,
                            1 => r,
                            _ => 0.0,
                        };
                        *out = T::from_sample(s);
                    }
                    time += step;
                }
                shared
                    .position
                    .store((time * 1e6) as u64, Ordering::Relaxed);
            },
            |e| log::warn!("audio stream error: {e}"),
            None,
        )
        .map_err(fail)
}

impl Player {
    /// Fails when the machine has no usable output device.
    pub fn new(voices: Vec<Voice>, from_seconds: f64) -> Result<Self> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or_else(|| Error::msg("no audio output device"))?;
        let supported = device.default_output_config().map_err(fail)?;
        let format = supported.sample_format();
        let config: cpal::StreamConfig = supported.into();
        let shared = Arc::new(Shared {
            voices: Mutex::new(voices),
            position: AtomicU64::new((from_seconds.max(0.0) * 1e6) as u64),
        });
        let stream = match format {
            cpal::SampleFormat::F32 => build::<f32>(&device, config, shared.clone())?,
            cpal::SampleFormat::I16 => build::<i16>(&device, config, shared.clone())?,
            cpal::SampleFormat::I32 => build::<i32>(&device, config, shared.clone())?,
            cpal::SampleFormat::U16 => build::<u16>(&device, config, shared.clone())?,
            other => return Err(fail(format!("unsupported sample format {other}"))),
        };
        stream.play().map_err(fail)?;
        Ok(Self { shared, stream })
    }

    pub fn position(&self) -> f64 {
        self.shared.position.load(Ordering::Relaxed) as f64 / 1e6
    }

    pub fn set_voices(&self, voices: Vec<Voice>) {
        if let Ok(mut guard) = self.shared.voices.lock() {
            *guard = voices;
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.stream.pause();
    }
}

/// Playback clock that keeps running silently when there is no audio device.
pub enum Transport {
    Audio(Player),
    Silent {
        from: f64,
        since: std::time::Instant,
    },
}

impl Transport {
    /// Returns the transport and, if audio could not be opened, the reason.
    pub fn start(voices: Vec<Voice>, from: f64) -> (Self, Option<String>) {
        let silent = || Transport::Silent {
            from,
            since: std::time::Instant::now(),
        };
        if voices.is_empty() {
            return (silent(), None);
        }
        match Player::new(voices, from) {
            Ok(p) => (Transport::Audio(p), None),
            Err(e) => (silent(), Some(e.to_string())),
        }
    }

    pub fn position(&self) -> f64 {
        match self {
            Transport::Audio(p) => p.position(),
            Transport::Silent { from, since } => from + since.elapsed().as_secs_f64(),
        }
    }

    pub fn set_voices(&self, voices: Vec<Voice>) {
        if let Transport::Audio(p) = self {
            p.set_voices(voices);
        }
    }
}
