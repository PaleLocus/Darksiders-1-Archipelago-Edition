use eframe::egui::{self, Color32, CornerRadius, FontId, Stroke, TextStyle};
use std::path::Path;

pub const OBSIDIAN: Color32 = Color32::from_rgb(13, 11, 12);
pub const CHARCOAL: Color32 = Color32::from_rgb(22, 18, 19);
pub const PANEL_DARK: Color32 = Color32::from_rgb(30, 23, 24);
pub const PANEL_RAISED: Color32 = Color32::from_rgb(40, 29, 30);
pub const CRIMSON: Color32 = Color32::from_rgb(178, 34, 31);
pub const CRIMSON_BRIGHT: Color32 = Color32::from_rgb(218, 58, 44);
pub const CRIMSON_DARK: Color32 = Color32::from_rgb(92, 18, 18);
pub const EMBER: Color32 = Color32::from_rgb(230, 159, 61);
pub const GOLD: Color32 = Color32::from_rgb(242, 196, 109);
pub const BONE: Color32 = Color32::from_rgb(232, 223, 209);
pub const ASH: Color32 = Color32::from_rgb(155, 143, 134);
pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(56, 44, 46);
pub const SURFACE_DEEP: Color32 = Color32::from_rgb(10, 9, 11);
pub const ICE_BLUE: Color32 = Color32::from_rgb(112, 198, 240);
pub const ICE_DARK: Color32 = Color32::from_rgb(20, 44, 62);
pub const OK_GREEN: Color32 = Color32::from_rgb(118, 196, 112);

pub fn apply_darksiders_theme(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();

    style.text_styles.insert(TextStyle::Heading, FontId::proportional(22.0));
    style.text_styles.insert(TextStyle::Body, FontId::proportional(14.0));
    style.text_styles.insert(TextStyle::Button, FontId::proportional(13.5));
    style.text_styles.insert(TextStyle::Monospace, FontId::monospace(12.0));
    style.spacing.item_spacing = egui::vec2(8.0, 7.0);
    style.spacing.button_padding = egui::vec2(14.0, 7.0);

    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = OBSIDIAN;
    visuals.panel_fill = OBSIDIAN;
    visuals.faint_bg_color = CHARCOAL;
    visuals.extreme_bg_color = SURFACE_DEEP;
    visuals.code_bg_color = SURFACE_DEEP;
    visuals.override_text_color = Some(BONE);
    visuals.hyperlink_color = ICE_BLUE;
    visuals.selection.bg_fill = ICE_DARK;
    visuals.selection.stroke = Stroke::new(1.0_f32, ICE_BLUE);
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.window_corner_radius = CornerRadius::same(6);
    visuals.menu_corner_radius = CornerRadius::same(6);

    visuals.widgets.noninteractive.bg_fill = CHARCOAL;
    visuals.widgets.noninteractive.weak_bg_fill = CHARCOAL;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, BONE);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(5);

    visuals.widgets.inactive.bg_fill = PANEL_DARK;
    visuals.widgets.inactive.weak_bg_fill = PANEL_DARK;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, BONE);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(5);

    visuals.widgets.hovered.bg_fill = PANEL_RAISED;
    visuals.widgets.hovered.weak_bg_fill = PANEL_RAISED;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ICE_BLUE);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(5);

    visuals.widgets.active.bg_fill = CRIMSON;
    visuals.widgets.active.weak_bg_fill = CRIMSON;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, GOLD);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.active.corner_radius = CornerRadius::same(5);

    visuals.widgets.open.bg_fill = PANEL_RAISED;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, EMBER);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, GOLD);

    style.visuals = visuals;
    ctx.set_style(style);
}

const BANNER_PNG: &[u8] = include_bytes!("../assets/ds1_ap_banner.png");

pub fn load_window_icon() -> Option<egui::IconData> {
    let decoded = image::load_from_memory(BANNER_PNG).ok()?;
    let cropped = decoded.crop_imm(70, 315, 220, 220);
    let icon = cropped.resize_exact(64, 64, image::imageops::FilterType::Lanczos3);
    let rgba = icon.to_rgba8();
    let (width, height) = rgba.dimensions();
    Some(egui::IconData {
        rgba: rgba.into_raw(),
        width,
        height,
    })
}

pub fn load_banner_image() -> Option<egui::ColorImage> {
    let decoded = image::load_from_memory(BANNER_PNG).ok()?;
    let resized = decoded.resize(960, 540, image::imageops::FilterType::Lanczos3);
    let rgba = resized.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
}

pub fn load_cover_image(game_dir: &Path) -> Option<egui::ColorImage> {
    let candidates = [
        game_dir.join("Soundtrack").join("darksiders_music_cover.jpg"),
        game_dir.join("darksiders_music_cover.jpg"),
    ];
    let path = candidates.into_iter().find(|p| p.is_file())?;
    let bytes = std::fs::read(path).ok()?;
    let decoded = image::load_from_memory(&bytes).ok()?;
    let resized = decoded.resize(320, 320, image::imageops::FilterType::Triangle);
    let rgba = resized.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
}
