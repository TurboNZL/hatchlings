use eframe::egui::{Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Icon {
    Play,
    Pause,
    Next,
    Previous,
}

pub fn draw(p: &Painter, icon: Icon, c: Pos2, size: f32, colour: Color32) {
    let h = size / 2.0;
    let tri = |x0: f32, x1: f32| {
        Shape::convex_polygon(
            vec![pos2(c.x + x0, c.y - h), pos2(c.x + x1, c.y), pos2(c.x + x0, c.y + h)],
            colour,
            Stroke::NONE,
        )
    };
    let bar = |x: f32, w: f32| {
        let r = Rect::from_center_size(pos2(c.x + x, c.y), vec2(w, size));
        p.rect_filled(r, CornerRadius::same((w / 3.0) as u8), colour);
    };
    match icon {
        Icon::Play => {
            p.add(tri(-h * 0.6, h * 0.9));
        }
        Icon::Pause => {
            bar(-h * 0.45, size * 0.28);
            bar(h * 0.45, size * 0.28);
        }
        Icon::Next => {
            p.add(tri(-h * 0.8, h * 0.4));
            bar(h * 0.65, size * 0.18);
        }
        Icon::Previous => {
            p.add(tri(h * 0.8, -h * 0.4));
            bar(-h * 0.65, size * 0.18);
        }
    }
}
