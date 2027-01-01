use eframe::egui::{Pos2, Sense, Shape, Stroke, Ui, pos2, vec2};

use super::spring::{DEFAULT_SPATIAL, Spring};
use super::theme;

#[derive(Default)]
pub struct WavyProgress {
    amplitude: Spring,
    phase: f32,
}

impl WavyProgress {
    /// `fraction` is 0..=1. Returns the fraction the user seeked to on release.
    pub fn show(&mut self, ui: &mut Ui, fraction: f32, playing: bool) -> Option<f32> {
        let dt = ui.input(|i| i.stable_dt).min(0.1);
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click_and_drag());
        let at = |x: f32| fraction_at(x, rect.left(), rect.width());
        let pointer = response.interact_pointer_pos().map(|p| at(p.x));
        let shown = pointer.unwrap_or(fraction.clamp(0.0, 1.0));

        let target = if playing && pointer.is_none() { 3.0 } else { 0.0 };
        let amp = self.amplitude.step(target, DEFAULT_SPATIAL, dt);
        if playing {
            self.phase = (self.phase + dt * 6.0) % std::f32::consts::TAU;
        }

        let y = rect.center().y;
        let split = rect.left() + rect.width() * shown;
        let wave = wave_points(rect.left(), split, y, amp, self.phase);
        let p = ui.painter();
        if wave.len() > 1 {
            p.add(Shape::line(wave, Stroke::new(4.0, theme::PRIMARY)));
        }
        if split + 10.0 < rect.right() {
            p.line_segment(
                [pos2(split + 10.0, y), pos2(rect.right(), y)],
                Stroke::new(4.0, theme::SECONDARY_CONTAINER),
            );
        }
        // Handle, and the stop indicator at the far end.
        p.line_segment([pos2(split, y - 10.0), pos2(split, y + 10.0)], Stroke::new(4.0, theme::PRIMARY));
        p.circle_filled(pos2(rect.right() - 2.0, y), 2.0, theme::PRIMARY);

        if playing || !self.amplitude.settled(target) {
            ui.ctx().request_repaint();
        }
        (response.clicked() || response.drag_stopped()).then_some(pointer).flatten()
    }
}

fn fraction_at(x: f32, left: f32, width: f32) -> f32 {
    ((x - left) / width.max(1.0)).clamp(0.0, 1.0)
}

fn wave_points(left: f32, split: f32, y: f32, amplitude: f32, phase: f32) -> Vec<Pos2> {
    let mut points = Vec::new();
    let mut x = left;
    while x < split {
        points.push(pos2(x, y + amplitude * ((x - left) * 0.16 - phase).sin()));
        x += 2.0;
    }
    points
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pointer_maps_to_a_fraction() {
        assert_eq!(fraction_at(60.0, 10.0, 100.0), 0.5);
        assert_eq!(fraction_at(-5.0, 10.0, 100.0), 0.0);
        assert_eq!(fraction_at(500.0, 10.0, 100.0), 1.0);
    }

    #[test]
    fn wave_stops_at_the_handle_and_can_lie_flat() {
        let points = wave_points(10.0, 50.0, 12.0, 0.0, 1.0);
        assert!(points.iter().all(|p| p.y == 12.0 && p.x < 50.0));
        assert!(wave_points(10.0, 10.0, 12.0, 3.0, 0.0).is_empty());
    }
}
