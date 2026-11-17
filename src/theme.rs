//! The look: the red of the Uji bridge (`SUITE.md` section 2.4) on the
//! theme of the suite, and the icon.

use eframe::egui::{self, Color32};

/// The color of Uji-Bridge.
pub const ACCENT: Color32 = Color32::from_rgb(226, 52, 58);
pub const LATE: Color32 = Color32::from_rgb(230, 70, 70);
pub const OK: Color32 = Color32::from_rgb(92, 190, 104);

/// The icon, built into the program.
const ICON_PNG: &[u8] = include_bytes!("../icon/Uji-Bridge.png");

fn icon_pixels(size: u32) -> Vec<u8> {
    let img = image::load_from_memory_with_format(ICON_PNG, image::ImageFormat::Png)
        .expect("the icon of the program is a PNG")
        .into_rgba8();
    image::imageops::resize(&img, size, size, image::imageops::FilterType::Lanczos3).into_raw()
}

pub fn window_icon() -> egui::IconData {
    let size = 64;
    egui::IconData {
        width: size,
        height: size,
        rgba: icon_pixels(size),
    }
}

/// The icon as a texture (made once).
pub fn logo(ctx: &egui::Context) -> egui::TextureHandle {
    let id = egui::Id::new("uji_logo");
    if let Some(t) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return t;
    }
    let size = 64;
    let img = egui::ColorImage::from_rgba_unmultiplied([size, size], &icon_pixels(size as u32));
    let t = ctx.load_texture("uji_logo", img, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    t
}

/// The theme, the accent color and the text size.
pub fn apply(ctx: &egui::Context, dark: bool, text_scale: f32) {
    let want = if dark {
        egui::ThemePreference::Dark
    } else {
        egui::ThemePreference::Light
    };
    if ctx.options(|o| o.theme_preference) != want {
        ctx.set_theme(want);
    }
    let id = egui::Id::new("uji_visuals");
    if ctx.data(|d| d.get_temp::<bool>(id)).is_none() {
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            let mut v = theme.default_visuals();
            let dark = theme == egui::Theme::Dark;
            v.selection.bg_fill = if dark {
                Color32::from_rgb(140, 34, 38)
            } else {
                Color32::from_rgb(250, 205, 206)
            };
            v.selection.stroke.color = if dark {
                Color32::from_rgb(255, 196, 198)
            } else {
                Color32::from_rgb(120, 16, 20)
            };
            v.hyperlink_color = if dark {
                Color32::from_rgb(255, 130, 134)
            } else {
                Color32::from_rgb(170, 30, 36)
            };
            ctx.set_visuals_of(theme, v);
        }
        ctx.data_mut(|d| d.insert_temp(id, true));
    }
    let scale = text_scale.clamp(0.75, 2.0);
    if (ctx.zoom_factor() - scale).abs() > 1e-4 {
        ctx.set_zoom_factor(scale);
    }
}

/// The color of a job status chip.
pub fn status_color(s: shop_job::JobStatus) -> Color32 {
    use shop_job::JobStatus::*;
    match s {
        Quote => Color32::from_rgb(140, 140, 150),
        Approved => Color32::from_rgb(82, 150, 242),
        InProduction => Color32::from_rgb(244, 112, 44),
        Ready => Color32::from_rgb(92, 190, 104),
        Completed => Color32::from_rgb(110, 110, 118),
        Cancelled => Color32::from_rgb(90, 90, 96),
    }
}

/// A small colored label with the status name.
pub fn status_chip(ui: &mut egui::Ui, s: shop_job::JobStatus) -> egui::Response {
    let color = status_color(s);
    egui::Frame::new()
        .fill(color.gamma_multiply(0.25))
        .stroke(egui::Stroke::new(1.0, color))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::symmetric(6, 1))
        .show(ui, |ui| {
            ui.label(
                egui::RichText::new(s.name())
                    .small()
                    .color(ui.visuals().strong_text_color()),
            )
        })
        .response
}
