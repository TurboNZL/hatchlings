use std::path::{Path, PathBuf};

use eframe::egui::{Align2, CornerRadius, FontId, ScrollArea, Sense, Ui, vec2};

use super::theme;

pub fn title(path: &Path) -> String {
    path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Returns the row the user clicked.
pub fn show(ui: &mut Ui, tracks: &[PathBuf], current: Option<usize>) -> Option<usize> {
    let mut picked = None;
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        for (i, path) in tracks.iter().enumerate() {
            let (rect, response) =
                ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::click());
            let active = current == Some(i);
            let (fill, ink) = if active {
                (theme::SECONDARY_CONTAINER, theme::ON_SECONDARY_CONTAINER)
            } else if response.hovered() {
                (theme::SURFACE_HIGH, theme::ON_SURFACE)
            } else {
                (theme::SURFACE_CONTAINER, theme::ON_SURFACE)
            };
            // Segmented list: large corners at the ends, small between.
            let big = theme::SHAPE_LARGE as u8;
            let top = if active || i == 0 { big } else { 4 };
            let bottom = if active || i + 1 == tracks.len() { big } else { 4 };
            let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
            p.rect_filled(rect, CornerRadius { nw: top, ne: top, sw: bottom, se: bottom }, fill);
            p.text(rect.left_center() + vec2(16.0, 0.0), Align2::LEFT_CENTER, title(path), FontId::proportional(15.0), ink);
            if response.clicked() {
                picked = Some(i);
            }
        }
    });
    picked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_drops_folder_and_extension() {
        assert_eq!(title(Path::new("/m/01 - Intro.mp3")), "01 - Intro");
    }
}
