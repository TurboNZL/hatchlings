use eframe::egui::{CornerRadius, Key, Rect, Response, Sense, Ui, pos2, vec2};

use super::spring::{DEFAULT_SPATIAL, Spring};
use super::theme;

const TRACK: f32 = 16.0;
const HANDLE: [f32; 2] = [4.0, 36.0];
const GAP: f32 = 6.0;
const STEP: f32 = 0.05;

#[derive(Default)]
pub struct Slider {
    press: Spring,
}

/// Where along the usable track `x` falls, from 0 to 1.
fn value_at(x: f32, left: f32, width: f32) -> f32 {
    ((x - left) / width.max(1.0)).clamp(0.0, 1.0)
}

impl Slider {
    /// Draws a slider `width` wide for a value from 0 to 1.
    pub fn show(&mut self, ui: &mut Ui, value: &mut f32, width: f32) -> Response {
        let (rect, mut response) = ui.allocate_exact_size(vec2(width, HANDLE[1] + 4.0), Sense::click_and_drag());
        let inset = HANDLE[0] / 2.0 + GAP;
        let (left, usable) = (rect.left() + inset, rect.width() - inset * 2.0);
        let before = *value;
        if response.clicked() || response.dragged() {
            response.request_focus();
            if let Some(at) = response.interact_pointer_pos() {
                *value = value_at(at.x, left, usable);
            }
        }
        if response.has_focus() {
            let steps = ui.input(|i| i.num_presses(Key::ArrowRight) as f32 - i.num_presses(Key::ArrowLeft) as f32);
            *value += steps * STEP;
        }
        *value = value.clamp(0.0, 1.0);
        if *value != before {
            response.mark_changed();
        }

        let dt = ui.input(|i| i.stable_dt).min(0.1);
        let held = if response.is_pointer_button_down_on() { 1.0 } else { 0.0 };
        let pressed = self.press.step(held, DEFAULT_SPATIAL, dt).clamp(0.0, 1.0);
        if (pressed - held).abs() > 0.001 {
            ui.ctx().request_repaint();
        }

        let x = left + usable * *value;
        let y = rect.center().y;
        let half = HANDLE[0] / 2.0 * (1.0 - pressed * 0.5);
        let p = ui.painter();
        let track = |from: f32, to: f32, outer_left: bool| {
            let (big, small) = ((TRACK / 2.0) as u8, 2);
            let (l, r) = if outer_left { (big, small) } else { (small, big) };
            (Rect::from_min_max(pos2(from, y - TRACK / 2.0), pos2(to, y + TRACK / 2.0)), CornerRadius { nw: l, sw: l, ne: r, se: r })
        };
        if x - half - GAP > rect.left() {
            let (bar, corners) = track(rect.left(), x - half - GAP, true);
            p.rect_filled(bar, corners, theme::PRIMARY);
        }
        if x + half + GAP < rect.right() {
            let (bar, corners) = track(x + half + GAP, rect.right(), false);
            p.rect_filled(bar, corners, theme::SECONDARY_CONTAINER);
        }
        p.rect_filled(Rect::from_center_size(pos2(x, y), vec2(half * 2.0, HANDLE[1])), half, theme::PRIMARY);
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pointer_maps_onto_the_track() {
        assert_eq!(value_at(10.0, 10.0, 100.0), 0.0);
        assert_eq!(value_at(60.0, 10.0, 100.0), 0.5);
        assert_eq!(value_at(500.0, 10.0, 100.0), 1.0);
        assert_eq!(value_at(-5.0, 10.0, 0.0), 0.0);
    }
}
