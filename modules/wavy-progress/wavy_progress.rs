use eframe::egui::{Sense, Shape, Stroke, Ui, pos2, vec2};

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
        let at = |x: f32| ((x - rect.left()) / rect.width()).clamp(0.0, 1.0);
        let pointer = response.interact_pointer_pos().map(|p| at(p.x));
        let shown = pointer.unwrap_or(fraction.clamp(0.0, 1.0));

        let target = if playing && pointer.is_none() { 3.0 } else { 0.0 };
        let amp = self.amplitude.step(target, DEFAULT_SPATIAL, dt);
        if playing {
            self.phase = (self.phase + dt * 6.0) % std::f32::consts::TAU;
        }

        let y = rect.center().y;
        let split = rect.left() + rect.width() * shown;
        let mut wave = Vec::new();
        let mut x = rect.left();
        while x < split {
            wave.push(pos2(x, y + amp * ((x - rect.left()) * 0.16 - self.phase).sin()));
            x += 2.0;
        }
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
