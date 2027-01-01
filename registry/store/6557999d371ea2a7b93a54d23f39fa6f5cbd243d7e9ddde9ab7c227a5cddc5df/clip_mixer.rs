//! Many clips on one output device. Each id has at most one voice; different
//! ids sound together. One master volume covers all of them.
use std::collections::HashMap;
use std::fs::File;
use std::path::Path;
use std::time::Duration;

use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Source};

struct Voice {
    sink: rodio::Player,
    duration: Option<Duration>,
}

pub struct Mixer {
    device: MixerDeviceSink,
    voices: HashMap<u64, Voice>,
    volume: f32,
}

impl Mixer {
    /// Fails if the machine has no audio output.
    pub fn new() -> Result<Self, String> {
        let mut device = DeviceSinkBuilder::open_default_sink().map_err(|e| e.to_string())?;
        device.log_on_drop(false);
        Ok(Self { device, voices: HashMap::new(), volume: 1.0 })
    }

    /// Plays `path` from the start, restarting it if `id` is already sounding.
    pub fn play(&mut self, id: u64, path: &Path) -> Result<(), String> {
        self.voices.retain(|&k, v| k != id && !v.sink.empty());
        let file = File::open(path).map_err(|e| e.to_string())?;
        let source = Decoder::try_from(file).map_err(|e| e.to_string())?;
        let duration = source.total_duration();
        let sink = rodio::Player::connect_new(self.device.mixer());
        sink.set_volume(self.volume);
        sink.append(source);
        self.voices.insert(id, Voice { sink, duration });
        Ok(())
    }

    /// From 0 (silent) to 1 (as recorded), for sounding and future clips.
    pub fn set_volume(&mut self, volume: f32) {
        self.volume = clamp_volume(volume);
        for voice in self.voices.values() {
            voice.sink.set_volume(self.volume);
        }
    }

    pub fn stop(&mut self, id: u64) {
        // Dropping a player silences it.
        self.voices.remove(&id);
    }

    pub fn stop_all(&mut self) {
        self.voices.clear();
    }

    /// `None` when `id` is silent; 0 while sounding if the length is unknown.
    pub fn progress(&self, id: u64) -> Option<f32> {
        let voice = self.voices.get(&id).filter(|v| !v.sink.empty())?;
        Some(fraction(voice.sink.get_pos(), voice.duration))
    }

    pub fn any_playing(&self) -> bool {
        self.voices.values().any(|v| !v.sink.empty())
    }
}

fn clamp_volume(volume: f32) -> f32 {
    if volume.is_nan() { 0.0 } else { volume.clamp(0.0, 1.0) }
}

fn fraction(position: Duration, length: Option<Duration>) -> f32 {
    match length {
        Some(d) if !d.is_zero() => (position.as_secs_f32() / d.as_secs_f32()).min(1.0),
        _ => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_stays_in_range() {
        let s = Duration::from_secs;
        assert_eq!(fraction(s(1), Some(s(4))), 0.25);
        assert_eq!(fraction(s(9), Some(s(4))), 1.0);
        assert_eq!(fraction(s(9), Some(s(0))), 0.0);
        assert_eq!(fraction(s(9), None), 0.0);
    }

    #[test]
    fn volume_stays_in_range() {
        assert_eq!(clamp_volume(0.5), 0.5);
        assert_eq!(clamp_volume(-1.0), 0.0);
        assert_eq!(clamp_volume(3.0), 1.0);
        assert_eq!(clamp_volume(f32::NAN), 0.0);
    }
}
