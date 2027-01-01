//! Transport controls. What the neighbours' corners do is a plug-in point
//! (`NeighbourCorners`), so a variant never needs to edit this file.
use eframe::egui::{CornerRadius, Rect, Sense, Ui, pos2, vec2};

use super::icons::{self, Icon};
use super::spring::{FAST_SPATIAL, Spring};
use super::theme;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Previous,
    PlayPause,
    Next,
}

/// Radius of a neighbour's facing corner, given its own resting radius, the
/// pressed button's radius and how far the press has progressed (0..1).
pub type NeighbourCorners = fn(own: f32, pressed: f32, progress: f32) -> f32;

/// Neighbouring corners round off to match the pressed button.
pub const NEIGHBOUR_MATCH: NeighbourCorners = |own, pressed, t| own + (pressed - own) * t;
/// Neighbouring corners fold in sharp instead.
pub const NEIGHBOUR_FOLD: NeighbourCorners = |own, _, t| own + (4.0 - own) * t;

const HEIGHT: f32 = 72.0;
const GAP: f32 = 4.0;

#[derive(Default)]
pub struct Transport {
    press: [Spring; 3],
    morph: Spring,
}

/// Widths after pressing: the pressed button grows, the others share the cost,
/// so the group's total width never changes.
fn widths(base: [f32; 3], press: [f32; 3]) -> [f32; 3] {
    let mut w = base;
    for i in 0..3 {
        let grow = base[i] * 0.18 * press[i];
        w[i] += grow;
        let others = if i == 1 { 2.0 } else { 1.0 };
        for (j, wj) in w.iter_mut().enumerate() {
            if j != i && (i as isize - j as isize).abs() == 1 {
                *wj -= grow / others;
            }
        }
    }
    w
}

impl Transport {
    pub fn show(&mut self, ui: &mut Ui, playing: bool, neighbours: NeighbourCorners) -> Option<Action> {
        let dt = ui.input(|i| i.stable_dt);
        let base = [80.0, 128.0, 80.0];
        let total: f32 = base.iter().sum::<f32>() + GAP * 2.0;
        let (area, _) = ui.allocate_exact_size(vec2(total, HEIGHT), Sense::hover());

        // Play/pause morphs from a pill (paused) to a rounded square (playing).
        let morph = self.morph.step(playing as u8 as f32, FAST_SPATIAL, dt);
        let w = widths(base, self.press.map(|s| s.value));

        let mut x = area.left();
        let mut rects = [Rect::NOTHING; 3];
        for i in 0..3 {
            rects[i] = Rect::from_min_size(pos2(x, area.top()), vec2(w[i], HEIGHT));
            x += w[i] + GAP;
        }

        let mut action = None;
        let mut moving = !self.morph.settled(playing as u8 as f32);
        let mut hovered = [false; 3];
        for i in 0..3 {
            let r = ui.interact(rects[i], ui.scope_id().with(("transport", i)), Sense::click());
            hovered[i] = r.hovered();
            let target = if r.is_pointer_button_down_on() { 1.0 } else { 0.0 };
            self.press[i].step(target, FAST_SPATIAL, dt);
            moving |= !self.press[i].settled(target);
            if r.clicked() {
                action = Some([Action::Previous, Action::PlayPause, Action::Next][i]);
            }
        }

        let full = HEIGHT / 2.0;
        let resting = [
            theme::SHAPE_LARGE,
            full + (theme::SHAPE_EXTRA_LARGE - 6.0 - full) * morph,
            theme::SHAPE_LARGE,
        ];
        for i in 0..3 {
            let t = self.press[i].value;
            let own = resting[i] + (theme::SHAPE_SMALL - resting[i]) * t;
            // [left, right] radii, then let a pressed neighbour reshape them.
            let mut side = [own, own];
            for (s, n) in [(0usize, i.checked_sub(1)), (1, (i < 2).then_some(i + 1))] {
                if let Some(n) = n {
                    let nt = self.press[n].value;
                    if nt > 0.0 {
                        let pressed = resting[n] + (theme::SHAPE_SMALL - resting[n]) * nt;
                        side[s] = neighbours(side[s], pressed, nt);
                    }
                }
            }
            let [l, r] = side.map(|v| v.clamp(0.0, full) as u8);
            let (mut fill, ink) = if i == 1 {
                (theme::PRIMARY, theme::ON_PRIMARY)
            } else {
                (theme::SECONDARY_CONTAINER, theme::ON_SECONDARY_CONTAINER)
            };
            if hovered[i] {
                fill = fill.lerp_to_gamma(ink, 0.08);
            }
            ui.painter().rect_filled(rects[i], CornerRadius { nw: l, sw: l, ne: r, se: r }, fill);
            let icon = match i {
                0 => Icon::Previous,
                1 if playing => Icon::Pause,
                1 => Icon::Play,
                _ => Icon::Next,
            };
            icons::draw(ui.painter(), icon, rects[i].center(), 24.0, ink);
        }
        if moving {
            ui.ctx().request_repaint();
        }
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pressing_keeps_total_width() {
        for i in 0..3 {
            let mut press = [0.0; 3];
            press[i] = 1.0;
            let w = widths([80.0, 128.0, 80.0], press);
            assert!((w.iter().sum::<f32>() - 288.0).abs() < 0.01, "{w:?}");
            assert!(w[i] > [80.0, 128.0, 80.0][i]);
        }
    }

    #[test]
    fn variants_differ() {
        assert_eq!(NEIGHBOUR_MATCH(16.0, 8.0, 1.0), 8.0);
        assert_eq!(NEIGHBOUR_FOLD(16.0, 8.0, 1.0), 4.0);
    }
}
