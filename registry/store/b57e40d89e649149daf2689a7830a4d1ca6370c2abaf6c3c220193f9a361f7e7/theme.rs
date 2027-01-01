//! M3 Expressive dark scheme. Every UI hatchling reads colours from here,
//! so swapping this one module recolours the whole set.
use eframe::egui::{Color32, Context, Visuals};

pub const SURFACE: Color32 = Color32::from_rgb(0x12, 0x13, 0x18);
pub const SURFACE_CONTAINER: Color32 = Color32::from_rgb(0x1E, 0x1F, 0x25);
pub const SURFACE_HIGH: Color32 = Color32::from_rgb(0x29, 0x2A, 0x2F);
pub const ON_SURFACE: Color32 = Color32::from_rgb(0xE3, 0xE2, 0xE9);
pub const ON_SURFACE_VARIANT: Color32 = Color32::from_rgb(0xC5, 0xC6, 0xD0);
pub const PRIMARY: Color32 = Color32::from_rgb(0xAF, 0xC6, 0xFF);
pub const ON_PRIMARY: Color32 = Color32::from_rgb(0x0F, 0x2F, 0x60);
pub const SECONDARY_CONTAINER: Color32 = Color32::from_rgb(0x3E, 0x47, 0x59);
pub const ON_SECONDARY_CONTAINER: Color32 = Color32::from_rgb(0xDA, 0xE2, 0xF9);

/// Corner radius scale, in points.
pub const SHAPE_SMALL: f32 = 8.0;
pub const SHAPE_LARGE: f32 = 16.0;
pub const SHAPE_EXTRA_LARGE: f32 = 28.0;

pub fn apply(ctx: &Context) {
    let mut v = Visuals::dark();
    v.panel_fill = SURFACE;
    v.window_fill = SURFACE;
    v.override_text_color = Some(ON_SURFACE);
    ctx.set_visuals(v);
}
