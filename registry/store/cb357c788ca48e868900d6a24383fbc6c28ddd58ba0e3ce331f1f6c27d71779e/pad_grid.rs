//! A responsive grid of sound pads. It draws and reports clicks; it knows
//! nothing about audio.
use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{Align, CornerRadius, FontId, Rect, ScrollArea, Sense, Ui, pos2, vec2};

use super::spring::{FAST_SPATIAL, Spring};
use super::theme;

const MIN_PAD: f32 = 128.0;
const GAP: f32 = 8.0;

pub struct Pad<'a> {
    pub label: &'a str,
    /// `Some(0..=1)` while the pad's sound is playing.
    pub progress: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PadAction {
    Play(usize),
    Stop(usize),
    Remove(usize),
}

#[derive(Clone, Copy, Default)]
struct Motion {
    press: Spring,
    active: Spring,
}

#[derive(Default)]
pub struct PadGrid {
    motion: Vec<Motion>,
}

/// As many columns as fit, and the side length that fills the width exactly.
fn layout(width: f32) -> (usize, f32) {
    let columns = (((width + GAP) / (MIN_PAD + GAP)) as usize).max(1);
    let side = (width - GAP * (columns - 1) as f32) / columns as f32;
    (columns, side.max(1.0))
}

impl PadGrid {
    /// Keeps the other pads' animations in place when pad `i` goes away.
    pub fn remove(&mut self, i: usize) {
        if i < self.motion.len() {
            self.motion.remove(i);
        }
    }

    pub fn show(&mut self, ui: &mut Ui, pads: &[Pad]) -> Option<PadAction> {
        self.motion.resize(pads.len(), Motion::default());
        let mut action = None;
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let (columns, side) = layout(ui.available_width());
            let rows = pads.len().div_ceil(columns);
            let height = rows as f32 * (side + GAP) - GAP;
            let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), height.max(0.0)), Sense::hover());
            for (i, pad) in pads.iter().enumerate() {
                let corner = vec2((i % columns) as f32, (i / columns) as f32) * (side + GAP);
                let rect = Rect::from_min_size(area.min + corner, vec2(side, side));
                if let Some(a) = self.pad(ui, i, rect, pad) {
                    action = Some(a);
                }
            }
        });
        action
    }

    fn pad(&mut self, ui: &mut Ui, i: usize, rect: Rect, pad: &Pad) -> Option<PadAction> {
        let dt = ui.input(|input| input.stable_dt);
        let response = ui.interact(rect, ui.scope_id().with(("pad", i)), Sense::click());
        let playing = pad.progress.is_some();

        let motion = &mut self.motion[i];
        let press_to = if response.is_pointer_button_down_on() { 1.0 } else { 0.0 };
        let active_to = if playing { 1.0 } else { 0.0 };
        let press = motion.press.step(press_to, FAST_SPATIAL, dt);
        let active = motion.active.step(active_to, FAST_SPATIAL, dt);
        if !motion.press.settled(press_to) || !motion.active.settled(active_to) {
            ui.ctx().request_repaint();
        }

        // Rounded square at rest, round while playing, tighter while pressed.
        let resting = theme::SHAPE_EXTRA_LARGE;
        let round = resting + (rect.width() * 0.4 - resting) * active;
        let radius = (round + (theme::SHAPE_LARGE - round) * press).clamp(0.0, 127.0);
        let body = rect.shrink(4.0 * press.max(0.0));

        let (mut fill, ink) = if playing {
            (theme::PRIMARY, theme::ON_PRIMARY)
        } else {
            (theme::SECONDARY_CONTAINER, theme::ON_SECONDARY_CONTAINER)
        };
        if response.hovered() {
            fill = fill.lerp_to_gamma(ink, 0.08);
        }
        let painter = ui.painter();
        painter.rect_filled(body, CornerRadius::same(radius as u8), fill);

        let mut job = LayoutJob::simple(pad.label.to_owned(), FontId::proportional(16.0), ink, body.width() - 24.0);
        job.wrap = TextWrapping { max_width: body.width() - 24.0, max_rows: 3, break_anywhere: false, ..Default::default() };
        job.halign = Align::Center;
        let text = painter.layout_job(job);
        painter.galley(pos2(body.center().x, body.center().y - text.size().y / 2.0), text, ink);

        if let Some(progress) = pad.progress {
            let width = body.width() * 0.5;
            let track = Rect::from_min_size(pos2(body.center().x - width / 2.0, body.bottom() - 20.0), vec2(width, 4.0));
            painter.rect_filled(track, CornerRadius::same(2), ink.gamma_multiply(0.25));
            let done = Rect::from_min_size(track.min, vec2(width * progress.clamp(0.0, 1.0), 4.0));
            painter.rect_filled(done, CornerRadius::same(2), ink);
        }

        let mut action = response.clicked().then_some(PadAction::Play(i));
        response.context_menu(|ui| {
            if ui.button("Stop").clicked() {
                action = Some(PadAction::Stop(i));
                ui.close();
            }
            if ui.button("Remove").clicked() {
                action = Some(PadAction::Remove(i));
                ui.close();
            }
        });
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_fill_the_width() {
        for width in [100.0, 128.0, 400.0, 1234.0] {
            let (n, side) = layout(width);
            assert!(n >= 1);
            assert!((side * n as f32 + GAP * (n - 1) as f32 - width).abs() < 0.01);
        }
        assert_eq!(layout(400.0).0, 3);
    }
}
