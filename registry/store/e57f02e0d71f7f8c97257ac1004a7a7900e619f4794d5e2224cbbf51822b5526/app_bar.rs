use eframe::egui::{Align, Layout, RichText, Ui};

use super::theme;

/// The height the header takes, with or without a status line.
pub const HEIGHT: f32 = 64.0;

/// `actions` are laid out from the right edge inwards.
pub fn show<R>(ui: &mut Ui, title: &str, status: &str, actions: impl FnOnce(&mut Ui) -> R) -> R {
    let width = ui.available_width();
    ui.allocate_ui_with_layout([width, HEIGHT].into(), Layout::right_to_left(Align::Center), |ui| {
        ui.set_min_size([width, HEIGHT].into());
        let result = actions(ui);
        // Whatever is left belongs to the text, so a long title cannot cover a button.
        ui.with_layout(Layout::top_down(Align::Min), |ui| {
            ui.add_space(if status.is_empty() { 18.0 } else { 8.0 });
            ui.add(eframe::egui::Label::new(RichText::new(title).size(24.0).color(theme::ON_SURFACE)).truncate());
            if !status.is_empty() {
                ui.add(eframe::egui::Label::new(RichText::new(status).size(13.0).color(theme::ON_SURFACE_VARIANT)).truncate());
            }
        });
        result
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{CentralPanel, Context, RawInput};

    #[test]
    fn takes_its_height_and_runs_the_actions() {
        let ctx = Context::default();
        let mut seen = (0.0, 0);
        let mut out = ctx.run_ui(RawInput::default(), |ui| {
            CentralPanel::default().show(ui, |ui| {
                let top = ui.cursor().top();
                let value = show(ui, "Title", "2 playing", |_| 7);
                seen = (ui.cursor().top() - top, value);
            });
        });
        out.textures_delta.clear();
        assert!(seen.0 >= HEIGHT);
        assert_eq!(seen.1, 7);
    }
}
