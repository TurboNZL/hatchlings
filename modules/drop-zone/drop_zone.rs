use std::path::{Path, PathBuf};

use eframe::egui::{Align2, Context, FontId, Mesh, Pos2, Sense, Shape, Stroke, Ui, vec2};

use super::spring::{DEFAULT_SPATIAL, Spring};
use super::theme;

pub fn is_audio(path: &Path) -> bool {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    ["mp3", "flac", "wav", "ogg"].iter().any(|k| k.eq_ignore_ascii_case(ext))
}

/// Audio files dropped on the window this frame, in name order.
pub fn dropped_audio(ctx: &Context) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = ctx.input(|i| {
        i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| is_audio(p)).collect()
    });
    files.sort();
    files
}

#[derive(Default)]
pub struct DropZone {
    swell: Spring,
    turn: f32,
}

/// A soft scalloped outline: circle with `lobes` bumps of relative depth `depth`.
fn blob(centre: Pos2, radius: f32, lobes: f32, depth: f32, turn: f32) -> Vec<Pos2> {
    (0..120)
        .map(|i| {
            let a = i as f32 / 120.0 * std::f32::consts::TAU;
            let r = radius * (1.0 + depth * (a * lobes).cos());
            centre + vec2((a + turn).cos(), (a + turn).sin()) * r
        })
        .collect()
}

impl DropZone {
    pub fn show(&mut self, ui: &mut Ui) {
        let dt = ui.input(|i| i.stable_dt).min(0.1);
        let hovering = ui.input(|i| !i.raw.hovered_files.is_empty());
        let (rect, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
        let target = if hovering { 1.0 } else { 0.0 };
        let s = self.swell.step(target, DEFAULT_SPATIAL, dt);
        self.turn = (self.turn + dt * (0.25 + s)) % std::f32::consts::TAU;

        let c = rect.center() - vec2(0.0, 30.0);
        let points = blob(c, 72.0 + 18.0 * s, 9.0, 0.08, self.turn);
        // The outline is not convex: fill it as one mesh around the centre (no
        // seams), then stroke the edge to anti-alias it.
        let p = ui.painter();
        let mut mesh = Mesh::default();
        mesh.colored_vertex(c, theme::SECONDARY_CONTAINER);
        for &point in &points {
            mesh.colored_vertex(point, theme::SECONDARY_CONTAINER);
        }
        let n = points.len() as u32;
        for i in 0..n {
            mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
        }
        p.add(Shape::mesh(mesh));
        p.add(Shape::closed_line(points, Stroke::new(1.0, theme::SECONDARY_CONTAINER)));
        p.text(c, Align2::CENTER_CENTER, "+", FontId::proportional(56.0), theme::ON_SECONDARY_CONTAINER);
        let label = if hovering { "Let go to play" } else { "Drop music here" };
        p.text(c + vec2(0.0, 122.0), Align2::CENTER_CENTER, label, FontId::proportional(22.0), theme::ON_SURFACE);
        p.text(c + vec2(0.0, 150.0), Align2::CENTER_CENTER, "MP3, FLAC, WAV or OGG", FontId::proportional(13.0), theme::ON_SURFACE_VARIANT);
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(16));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_by_extension() {
        assert!(is_audio(Path::new("/a/Song.MP3")));
        assert!(!is_audio(Path::new("/a/cover.jpg")));
        assert!(!is_audio(Path::new("/a/mp3")));
    }
}
