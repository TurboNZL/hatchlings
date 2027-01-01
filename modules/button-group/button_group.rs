//! Transport controls. What the neighbours' corners do is a plug-in point
//! (`NeighbourCorners`), so a variant never needs to edit this file.
use eframe::egui::{Align2, CornerRadius, FontId, Rect, Sense, Ui, pos2, vec2};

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

pub enum Face<'a> {
    Icon(Icon),
    /// A short label such as "-30".
    Text(&'a str),
}

pub struct Button<'a> {
    pub face: Face<'a>,
    pub width: f32,
    /// Resting corner radius; `HEIGHT / 2` or more gives a pill.
    pub radius: f32,
    /// Filled with the primary colour.
    pub primary: bool,
}

/// A row of any number of buttons that squish and reshape each other.
#[derive(Default)]
pub struct ButtonGroup {
    press: Vec<Spring>,
}

/// Widths after pressing: the pressed button grows and its neighbours share the
/// cost, so the group's total width never changes.
fn widths(base: &[f32], press: &[f32]) -> Vec<f32> {
    let mut w = base.to_vec();
    for i in 0..base.len() {
        let neighbours: Vec<usize> =
            [i.checked_sub(1), (i + 1 < base.len()).then_some(i + 1)].into_iter().flatten().collect();
        if neighbours.is_empty() {
            continue;
        }
        let grow = base[i] * 0.18 * press[i];
        w[i] += grow;
        for &j in &neighbours {
            w[j] -= grow / neighbours.len() as f32;
        }
    }
    w
}

impl ButtonGroup {
    /// Returns the index of the button clicked this frame.
    pub fn show(&mut self, ui: &mut Ui, buttons: &[Button], neighbours: NeighbourCorners) -> Option<usize> {
        let dt = ui.input(|i| i.stable_dt);
        let n = buttons.len();
        self.press.resize(n, Spring::default());
        let base: Vec<f32> = buttons.iter().map(|b| b.width).collect();
        let total = base.iter().sum::<f32>() + GAP * n.saturating_sub(1) as f32;
        let (area, response) = ui.allocate_exact_size(vec2(total, HEIGHT), Sense::hover());

        let press: Vec<f32> = self.press.iter().map(|s| s.value).collect();
        let mut x = area.left();
        let rects: Vec<Rect> = widths(&base, &press)
            .into_iter()
            .map(|w| {
                let r = Rect::from_min_size(pos2(x, area.top()), vec2(w, HEIGHT));
                x += w + GAP;
                r
            })
            .collect();

        let mut clicked = None;
        let mut moving = false;
        let mut hovered = vec![false; n];
        for i in 0..n {
            let r = ui.interact(rects[i], response.id.with(i), Sense::click());
            hovered[i] = r.hovered();
            let target = if r.is_pointer_button_down_on() { 1.0 } else { 0.0 };
            self.press[i].step(target, FAST_SPATIAL, dt);
            moving |= !self.press[i].settled(target);
            if r.clicked() {
                clicked = Some(i);
            }
        }

        let full = HEIGHT / 2.0;
        let squeeze = |i: usize, t: f32| {
            let resting = buttons[i].radius.min(full);
            resting + (theme::SHAPE_SMALL - resting) * t
        };
        for i in 0..n {
            // [left, right] radii, then let a pressed neighbour reshape them.
            let mut side = [squeeze(i, self.press[i].value); 2];
            for (s, other) in [(0, i.checked_sub(1)), (1, (i + 1 < n).then_some(i + 1))] {
                if let Some(other) = other {
                    let t = self.press[other].value;
                    if t > 0.0 {
                        side[s] = neighbours(side[s], squeeze(other, t), t);
                    }
                }
            }
            let [l, r] = side.map(|v| v.clamp(0.0, full) as u8);
            let (mut fill, ink) = if buttons[i].primary {
                (theme::PRIMARY, theme::ON_PRIMARY)
            } else {
                (theme::SECONDARY_CONTAINER, theme::ON_SECONDARY_CONTAINER)
            };
            if hovered[i] {
                fill = fill.lerp_to_gamma(ink, 0.08);
            }
            ui.painter().rect_filled(rects[i], CornerRadius { nw: l, sw: l, ne: r, se: r }, fill);
            match buttons[i].face {
                Face::Icon(icon) => icons::draw(ui.painter(), icon, rects[i].center(), 24.0, ink),
                Face::Text(label) => {
                    ui.painter().text(rects[i].center(), Align2::CENTER_CENTER, label, FontId::proportional(18.0), ink);
                }
            }
        }
        if moving {
            ui.ctx().request_repaint();
        }
        clicked
    }
}

/// The ready-made previous / play-pause / next group.
#[derive(Default)]
pub struct Transport {
    group: ButtonGroup,
    morph: Spring,
}

impl Transport {
    pub fn show(&mut self, ui: &mut Ui, playing: bool, neighbours: NeighbourCorners) -> Option<Action> {
        // Play/pause morphs from a pill (paused) to a rounded square (playing).
        let target = playing as u8 as f32;
        let morph = self.morph.step(target, FAST_SPATIAL, ui.input(|i| i.stable_dt));
        if !self.morph.settled(target) {
            ui.ctx().request_repaint();
        }
        let full = HEIGHT / 2.0;
        let round = full + (theme::SHAPE_EXTRA_LARGE - 6.0 - full) * morph;
        let side = |icon| Button { face: Face::Icon(icon), width: 80.0, radius: theme::SHAPE_LARGE, primary: false };
        let middle = if playing { Icon::Pause } else { Icon::Play };
        let buttons = [
            side(Icon::Previous),
            Button { face: Face::Icon(middle), width: 128.0, radius: round, primary: true },
            side(Icon::Next),
        ];
        let clicked = self.group.show(ui, &buttons, neighbours)?;
        Some([Action::Previous, Action::PlayPause, Action::Next][clicked])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pressing_keeps_total_width_for_any_count() {
        for base in [vec![80.0, 128.0, 80.0], vec![64.0; 5], vec![100.0, 100.0]] {
            for i in 0..base.len() {
                let mut press = vec![0.0; base.len()];
                press[i] = 1.0;
                let w = widths(&base, &press);
                assert!((w.iter().sum::<f32>() - base.iter().sum::<f32>()).abs() < 0.01, "{w:?}");
                assert!(w[i] > base[i]);
            }
        }
        assert_eq!(widths(&[80.0], &[1.0]), [80.0]);
    }

    #[test]
    fn variants_differ() {
        assert_eq!(NEIGHBOUR_MATCH(16.0, 8.0, 1.0), 8.0);
        assert_eq!(NEIGHBOUR_FOLD(16.0, 8.0, 1.0), 4.0);
    }
}
