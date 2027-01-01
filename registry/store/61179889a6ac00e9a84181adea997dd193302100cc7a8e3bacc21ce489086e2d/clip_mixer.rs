//! Many clips on one output device. Each id has at most one voice; different
//! ids sound together.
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
}

impl Mixer {
    /// Fails if the machine has no audio output.
    pub fn new() -> Result<Self, String> {
        let mut device = DeviceSinkBuilder::open_default_sink().map_err(|e| e.to_string())?;
        device.log_on_drop(false);
        Ok(Self { device, voices: HashMap::new() })
    }

    /// Plays `path` from the start, restarting it if `id` is already sounding.
    pub fn play(&mut self, id: u64, path: &Path) -> Result<(), String> {
        self.voices.retain(|&k, v| k != id && !v.sink.empty());
        let file = File::open(path).map_err(|e| e.to_string())?;
        let source = Decoder::try_from(file).map_err(|e| e.to_string())?;
        let duration = source.total_duration();
        let sink = rodio::Player::connect_new(self.device.mixer());
        sink.append(source);
        self.voices.insert(id, Voice { sink, duration });
        Ok(())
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
}
