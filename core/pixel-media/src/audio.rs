//! Audio decoding (Symphonia), mixing, waveform peaks and WAV export.

use pixel_core::{Error, Result};
use std::path::Path;
use std::sync::Arc;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

/// Decoded samples are limited to one hour of 48 kHz stereo.
const MAX_SAMPLES: usize = 48_000 * 2 * 3600;

/// Interleaved stereo `f32` audio.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioBuffer {
    pub rate: u32,
    pub samples: Arc<Vec<f32>>,
}

impl AudioBuffer {
    pub const CHANNELS: usize = 2;

    pub fn new(rate: u32, samples: Vec<f32>) -> Self {
        Self {
            rate: rate.max(1),
            samples: Arc::new(samples),
        }
    }

    pub fn frames(&self) -> usize {
        self.samples.len() / Self::CHANNELS
    }

    pub fn duration(&self) -> f64 {
        self.frames() as f64 / self.rate as f64
    }

    /// Stereo sample at `seconds` with linear interpolation; silence outside the buffer.
    pub fn sample_at(&self, seconds: f64) -> (f32, f32) {
        if seconds < 0.0 {
            return (0.0, 0.0);
        }
        let pos = seconds * self.rate as f64;
        let i = pos as usize;
        if i >= self.frames() {
            return (0.0, 0.0);
        }
        let j = (i + 1).min(self.frames() - 1);
        let t = (pos - i as f64) as f32;
        let at = |k: usize| self.samples[k];
        (
            at(i * 2) * (1.0 - t) + at(j * 2) * t,
            at(i * 2 + 1) * (1.0 - t) + at(j * 2 + 1) * t,
        )
    }

    /// Absolute peak per bucket, for waveform drawing.
    pub fn peaks(&self, buckets: usize) -> Vec<f32> {
        let frames = self.frames();
        if frames == 0 || buckets == 0 {
            return Vec::new();
        }
        (0..buckets)
            .map(|b| {
                let start = b * frames / buckets;
                let end = ((b + 1) * frames / buckets).clamp(start + 1, frames);
                self.samples[start * 2..end * 2]
                    .iter()
                    .fold(0.0f32, |m, s| m.max(s.abs()))
            })
            .collect()
    }
}

pub fn decode(path: &Path) -> Result<AudioBuffer> {
    let fail = |e: SymError| Error::msg(format!("cannot decode audio: {e}"));
    let file = Box::new(std::fs::File::open(path)?);
    let stream = MediaSourceStream::new(file, Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let mut format = symphonia::default::get_probe()
        .probe(
            &hint,
            stream,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(fail)?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| Error::msg("no audio track"))?;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or_else(|| Error::msg("no audio codec parameters"))?;
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(params, &AudioDecoderOptions::default())
        .map_err(fail)?;
    let track_id = track.id;
    let mut rate = params.sample_rate.unwrap_or(0);
    let mut out = Vec::new();
    let mut scratch: Vec<f32> = Vec::new();
    loop {
        let packet = match format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(e) => return Err(fail(e)),
        };
        if packet.track_id != track_id {
            continue;
        }
        let audio = match decoder.decode(&packet) {
            Ok(a) => a,
            Err(SymError::DecodeError(_)) => continue,
            Err(e) => return Err(fail(e)),
        };
        rate = audio.spec().rate();
        let channels = audio.spec().channels().count().max(1);
        audio.copy_to_vec_interleaved(&mut scratch);
        for frame in scratch.chunks_exact(channels) {
            out.push(frame[0]);
            out.push(if channels > 1 { frame[1] } else { frame[0] });
        }
        if out.len() > MAX_SAMPLES {
            return Err(Error::msg("audio longer than the one hour limit"));
        }
    }
    if out.is_empty() || rate == 0 {
        return Err(Error::msg("the file has no audio samples"));
    }
    Ok(AudioBuffer::new(rate, out))
}

/// One region of a source buffer placed on the timeline.
#[derive(Debug, Clone, PartialEq)]
pub struct Voice {
    pub buffer: AudioBuffer,
    /// Timeline position in seconds.
    pub start: f64,
    /// Source in and out points in seconds.
    pub from: f64,
    pub to: f64,
    pub gain: f32,
    pub fade_in: f64,
    pub fade_out: f64,
    /// -1 is left only, 1 right only.
    pub pan: f32,
    /// Seconds of the buffer played per second.
    pub speed: f64,
}

impl Voice {
    /// Volume at `time`, including the fades.
    fn level(&self, time: f64) -> f32 {
        let mut level = 1.0_f64;
        if self.fade_in > 0.0 {
            level = level.min((time - self.start) / self.fade_in);
        }
        if self.fade_out > 0.0 {
            level = level.min((self.end() - time) / self.fade_out);
        }
        self.gain * level.clamp(0.0, 1.0) as f32
    }

    pub fn end(&self) -> f64 {
        self.start + (self.to - self.from).max(0.0) / self.speed
    }
}

/// Mixes the voices at `time`, clipped to the legal range.
pub fn mix_at(voices: &[Voice], time: f64) -> (f32, f32) {
    let (mut l, mut r) = (0.0, 0.0);
    for v in voices {
        if time >= v.start && time < v.end() {
            let (a, b) = v.buffer.sample_at(v.from + (time - v.start) * v.speed);
            let level = v.level(time);
            l += a * level * (1.0 - v.pan).min(1.0);
            r += b * level * (1.0 + v.pan).min(1.0);
        }
    }
    (l.clamp(-1.0, 1.0), r.clamp(-1.0, 1.0))
}

pub fn mixdown(voices: &[Voice], rate: u32) -> AudioBuffer {
    let end = voices.iter().map(Voice::end).fold(0.0, f64::max);
    let frames = (end * rate as f64).round() as usize;
    let mut out = Vec::with_capacity(frames * 2);
    for i in 0..frames {
        let (l, r) = mix_at(voices, i as f64 / rate as f64);
        out.push(l);
        out.push(r);
    }
    AudioBuffer::new(rate, out)
}

/// 16-bit PCM stereo WAV.
pub fn save_wav(buffer: &AudioBuffer, path: &Path) -> Result<()> {
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: buffer.rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let fail = |e: hound::Error| Error::msg(e.to_string());
    let mut bytes = std::io::Cursor::new(Vec::new());
    let mut writer = hound::WavWriter::new(&mut bytes, spec).map_err(fail)?;
    for s in buffer.samples.iter() {
        writer
            .write_sample((s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16)
            .map_err(fail)?;
    }
    writer.finalize().map_err(fail)?;
    pixel_core::write_atomic(path, bytes.get_ref())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone() -> AudioBuffer {
        let samples = (0..8000)
            .flat_map(|i| {
                let s = (i as f32 * 0.2).sin() * 0.5;
                [s, s]
            })
            .collect();
        AudioBuffer::new(8000, samples)
    }

    #[test]
    fn wav_round_trip_peaks_and_mix() {
        let path = std::env::temp_dir().join(format!("pixel-wav-{}.wav", std::process::id()));
        save_wav(&tone(), &path).unwrap();
        let back = decode(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!((back.rate, back.frames()), (8000, 8000));
        assert!(back.peaks(10).iter().all(|p| (p - 0.5).abs() < 0.02));

        let voice = Voice {
            buffer: back,
            start: 1.0,
            from: 0.25,
            to: 0.75,
            gain: 2.0,
            fade_in: 0.0,
            fade_out: 0.0,
            pan: 0.0,
            speed: 1.0,
        };
        let mixed = mixdown(&[voice], 8000);
        assert!((mixed.duration() - 1.5).abs() < 0.001);
        assert_eq!(mixed.sample_at(0.5), (0.0, 0.0));
        assert!(mixed.peaks(3)[2] > 0.9);
    }
}
