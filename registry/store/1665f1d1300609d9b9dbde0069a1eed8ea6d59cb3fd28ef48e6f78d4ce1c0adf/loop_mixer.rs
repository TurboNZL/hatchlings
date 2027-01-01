//! Endlessly looping sounds on one output device. Each id has at most one
//! voice; different ids sound together. Files are decoded as they play.
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read, Seek};
use std::path::Path;

use rodio::decoder::LoopedDecoder;
use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink};

pub struct LoopMixer {
    device: MixerDeviceSink,
    voices: HashMap<u64, rodio::Player>,
}

impl LoopMixer {
    /// Fails if the machine has no audio output.
    pub fn new() -> Result<Self, String> {
        let mut device = DeviceSinkBuilder::open_default_sink().map_err(|e| e.to_string())?;
        device.log_on_drop(false);
        Ok(Self { device, voices: HashMap::new() })
    }

    /// Loops `path` from the start, replacing any voice `id` already has.
    pub fn play(&mut self, id: u64, path: &Path, volume: f32) -> Result<(), String> {
        self.voices.remove(&id);
        let file = File::open(path).map_err(|e| e.to_string())?;
        let length = file.metadata().map_err(|e| e.to_string())?.len();
        let source = looped(BufReader::new(file), length)?;
        let voice = rodio::Player::connect_new(self.device.mixer());
        voice.set_volume(gain(volume));
        voice.append(source);
        self.voices.insert(id, voice);
        Ok(())
    }

    /// `volume` is a slider position, 0..=1. Does nothing if `id` is silent.
    pub fn set_volume(&mut self, id: u64, volume: f32) {
        if let Some(voice) = self.voices.get(&id) {
            voice.set_volume(gain(volume));
        }
    }

    /// False once stopped, or if the file could not be rewound.
    pub fn playing(&self, id: u64) -> bool {
        self.voices.get(&id).is_some_and(|v| !v.empty())
    }

    pub fn stop(&mut self, id: u64) {
        // Dropping a player silences it.
        self.voices.remove(&id);
    }

    pub fn stop_all(&mut self) {
        self.voices.clear();
    }
}

fn looped<R>(data: R, length: u64) -> Result<LoopedDecoder<R>, String>
where
    R: Read + Seek + Send + Sync + 'static,
{
    Decoder::builder()
        .with_data(data)
        .with_byte_len(length)
        .with_seekable(true)
        .build_looped()
        .map_err(|e| e.to_string())
}

/// Squared, so the slider's travel sounds even to the ear.
fn gain(volume: f32) -> f32 {
    let v = volume.clamp(0.0, 1.0);
    v * v
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    /// A mono 16-bit WAV holding `samples`.
    fn wav(samples: &[i16]) -> Vec<u8> {
        let data = samples.len() as u32 * 2;
        let mut out = b"RIFF".to_vec();
        out.extend((36 + data).to_le_bytes());
        out.extend(b"WAVEfmt ");
        out.extend(16u32.to_le_bytes());
        out.extend(1u16.to_le_bytes());
        out.extend(1u16.to_le_bytes());
        out.extend(8000u32.to_le_bytes());
        out.extend(16000u32.to_le_bytes());
        out.extend(2u16.to_le_bytes());
        out.extend(16u16.to_le_bytes());
        out.extend(b"data");
        out.extend(data.to_le_bytes());
        samples.iter().for_each(|s| out.extend(s.to_le_bytes()));
        out
    }

    #[test]
    fn a_sound_starts_over_when_it_ends() {
        let bytes = wav(&[1000, 2000, 3000]);
        let length = bytes.len() as u64;
        let heard: Vec<_> = looped(Cursor::new(bytes), length).unwrap().take(10).collect();
        assert_eq!(heard.len(), 10);
        assert_eq!(heard[0..3], heard[3..6]);
        assert_eq!(heard[0..3], heard[6..9]);
        assert!(heard[0] < heard[1]);
    }

    #[test]
    fn junk_is_refused() {
        assert!(looped(Cursor::new(b"not audio".to_vec()), 9).is_err());
    }

    #[test]
    fn gain_is_clamped_and_curved() {
        assert_eq!(gain(-1.0), 0.0);
        assert_eq!(gain(0.5), 0.25);
        assert_eq!(gain(2.0), 1.0);
    }
}
