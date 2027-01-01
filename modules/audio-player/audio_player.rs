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

    /// Jumps to `to`, kept inside the track. Errors if the file cannot seek.
    pub fn seek_to(&mut self, to: Duration) -> Result<(), String> {
        let sink = self.sink.as_ref().ok_or("nothing is loaded")?;
        if sink.empty() {
            return Err("the track has ended; load it again".into());
        }
        sink.try_seek(clamp(to, self.duration)).map_err(|e| e.to_string())
    }

    /// Skips forwards, or backwards when `seconds` is negative.
    pub fn seek_by(&mut self, seconds: i64) -> Result<(), String> {
        let to = offset(self.position(), seconds);
        self.seek_to(to)
    }

    pub fn seek_fraction(&mut self, f: f32) {
        if let (Some(s), Some(d)) = (&self.sink, self.duration) {
            // Some files cannot seek; carrying on is the right response.
            let _ = s.try_seek(d.mul_f32(f.clamp(0.0, 0.99)));
        }
    }
}

fn offset(from: Duration, seconds: i64) -> Duration {
    let by = Duration::from_secs(seconds.unsigned_abs());
    if seconds < 0 { from.saturating_sub(by) } else { from.saturating_add(by) }
}

/// Stops just short of the end, so a long skip does not fail.
fn clamp(to: Duration, length: Option<Duration>) -> Duration {
    match length {
        Some(d) => to.min(d.saturating_sub(Duration::from_millis(200))),
        None => to,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: fn(u64) -> Duration = Duration::from_secs;

    #[test]
    fn skipping_back_stops_at_the_start() {
        assert_eq!(offset(S(10), -30), S(0));
        assert_eq!(offset(S(40), -30), S(10));
        assert_eq!(offset(S(40), 30), S(70));
    }

    #[test]
    fn skipping_past_the_end_stays_inside() {
        assert_eq!(clamp(S(90), Some(S(60))), Duration::from_millis(59_800));
        assert_eq!(clamp(S(90), None), S(90));
    }
}
