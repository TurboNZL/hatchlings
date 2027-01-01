use std::fs::File;
use std::path::Path;
use std::time::Duration;

use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Source};

pub struct Player {
    device: MixerDeviceSink,
    sink: Option<rodio::Player>,
    duration: Option<Duration>,
}

impl Player {
    /// Fails if the machine has no audio output.
    pub fn new() -> Result<Self, String> {
        let mut device = DeviceSinkBuilder::open_default_sink().map_err(|e| e.to_string())?;
        device.log_on_drop(false);
        Ok(Self { device, sink: None, duration: None })
    }

    /// Starts playing `path`, replacing whatever was playing.
    pub fn load(&mut self, path: &Path) -> Result<(), String> {
        self.sink = None;
        self.duration = None;
        let file = File::open(path).map_err(|e| e.to_string())?;
        let source = Decoder::try_from(file).map_err(|e| e.to_string())?;
        self.duration = source.total_duration();
        let sink = rodio::Player::connect_new(self.device.mixer());
        sink.append(source);
        self.sink = Some(sink);
        Ok(())
    }

    pub fn toggle(&mut self) {
        match &self.sink {
            Some(s) if s.is_paused() => s.play(),
            Some(s) => s.pause(),
            None => {}
        }
    }

    pub fn playing(&self) -> bool {
        self.sink.as_ref().is_some_and(|s| !s.is_paused() && !s.empty())
    }

    /// True once the loaded track has played to its end.
    pub fn finished(&self) -> bool {
        self.sink.as_ref().is_some_and(|s| s.empty())
    }

    pub fn position(&self) -> Duration {
        self.sink.as_ref().map(|s| s.get_pos()).unwrap_or_default()
    }

    pub fn duration(&self) -> Option<Duration> {
        self.duration
    }

    /// 0..=1 through the track, 0 if the length is unknown.
    pub fn fraction(&self) -> f32 {
        match self.duration {
            Some(d) if !d.is_zero() => (self.position().as_secs_f32() / d.as_secs_f32()).min(1.0),
            _ => 0.0,
        }
    }

    pub fn seek_fraction(&mut self, f: f32) {
        if let (Some(s), Some(d)) = (&self.sink, self.duration) {
            // Some files cannot seek; carrying on is the right response.
            let _ = s.try_seek(d.mul_f32(f.clamp(0.0, 0.99)));
        }
    }
}
