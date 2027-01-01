//! winit has no file drag-and-drop on Wayland, so prefer X11 when it is there.
use eframe::NativeOptions;
use eframe::egui::ViewportBuilder;

pub fn options(app_id: &str, size: [f32; 2]) -> NativeOptions {
    #[allow(unused_mut)]
    let mut options = NativeOptions {
        viewport: ViewportBuilder::default()
            .with_app_id(app_id)
            .with_inner_size(size)
            .with_min_inner_size([360.0, 420.0]),
        ..Default::default()
    };
    #[cfg(target_os = "linux")]
    if std::env::var_os("DISPLAY").is_some() {
        options.event_loop_builder = Some(Box::new(|builder| {
            use winit::platform::x11::EventLoopBuilderExtX11;
            builder.with_x11();
        }));
    }
    options
}
