use std::path::{Path, PathBuf};

use eframe::egui::{Align2, Context, FontId, Mesh, Pos2, Sense, Shape, Stroke, Ui, vec2};

use super::spring::{DEFAULT_SPATIAL, Spring};
use super::theme;

/// File types the audio player can decode.
pub const AUDIO: &[&str] = &["mp3", "flac", "wav", "ogg", "m4a", "m4b"];

pub fn has_extension(path: &Path, extensions: &[&str]) -> bool {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    extensions.iter().any(|k| k.eq_ignore_ascii_case(ext))
}

pub fn is_audio(path: &Path) -> bool {
    has_extension(path, AUDIO)
}

/// Text split into words and numbers, so "Chapter 2" sorts before "Chapter 10".
fn natural(path: &Path) -> Vec<(String, u128)> {
    let text = path.to_string_lossy().to_lowercase();
    let mut out = Vec::new();
    let mut rest = text.as_str();
    while !rest.is_empty() {
        let digits = rest.find(|c: char| c.is_ascii_digit()).unwrap_or(rest.len());
        let (words, tail) = rest.split_at(digits);
        let end = tail.find(|c: char| !c.is_ascii_digit()).unwrap_or(tail.len());
        let (number, tail) = tail.split_at(end);
        out.push((words.to_string(), number.parse().unwrap_or(0)));
        rest = tail;
    }
    out
}

pub fn sort_natural(files: &mut [PathBuf]) {
    files.sort_by_cached_key(|p| natural(p));
}

/// Files of the given types dropped on the window this frame, in natural order.
pub fn dropped(ctx: &Context, extensions: &[&str]) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = ctx.input(|i| {
        i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| has_extension(p, extensions)).collect()
    });
    sort_natural(&mut files);
    files
}

/// Audio files dropped on the window this frame.
pub fn dropped_audio(ctx: &Context) -> Vec<PathBuf> {
    dropped(ctx, AUDIO)
}

/// The words in the empty state, so each app can say what it is for.
pub struct Prompt<'a> {
    pub title: &'a str,
    /// Shown while files are held over the window.
    pub release: &'a str,
    pub hint: &'a str,
}

impl Default for Prompt<'_> {
    fn default() -> Self {
        Prompt { title: "Drop files here", release: "Let go to add", hint: "MP3, M4A, M4B, FLAC, WAV or OGG" }
    }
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
    /// `show_with` with neutral wording.
    pub fn show(&mut self, ui: &mut Ui) {
        self.show_with(ui, &Prompt::default());
    }

    pub fn show_with(&mut self, ui: &mut Ui, prompt: &Prompt) {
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
        let label = if hovering { prompt.release } else { prompt.title };
        p.text(c + vec2(0.0, 122.0), Align2::CENTER_CENTER, label, FontId::proportional(22.0), theme::ON_SURFACE);
        p.text(c + vec2(0.0, 150.0), Align2::CENTER_CENTER, prompt.hint, FontId::proportional(13.0), theme::ON_SURFACE_VARIANT);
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
        assert!(is_audio(Path::new("/a/book.m4b")));
        assert!(has_extension(Path::new("/a/list.M3U"), &["m3u"]));
    }

    #[test]
    fn chapters_sort_by_number() {
        let mut files: Vec<PathBuf> = ["Chapter 10.mp3", "chapter 2.mp3", "Chapter 1.mp3"].map(PathBuf::from).into();
        sort_natural(&mut files);
        assert_eq!(files, ["Chapter 1.mp3", "chapter 2.mp3", "Chapter 10.mp3"].map(PathBuf::from));
    }
}
