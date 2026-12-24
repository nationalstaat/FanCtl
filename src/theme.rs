//! Palette, polices natives Windows et style global.
//! Direction : logiciel sombre moderne, surfaces en verre graphite, accent indigo discret.

use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle};
use std::sync::Arc;

pub const BG: Color32 = Color32::from_rgb(8, 10, 13);

// Surfaces translucides posees au-dessus du backdrop anime.
pub const GLASS_HEADER: Color32 = Color32::from_rgba_unmultiplied_const(10, 12, 16, 190);
pub const GLASS_SIDE: Color32 = Color32::from_rgba_unmultiplied_const(10, 12, 16, 196);
pub const GLASS_CARD: Color32 = Color32::from_rgba_unmultiplied_const(14, 17, 23, 198);
pub const GLASS_INSET: Color32 = Color32::from_rgba_unmultiplied_const(0, 0, 0, 70);
pub const SURFACE_1: Color32 = Color32::from_rgba_unmultiplied_const(255, 255, 255, 12);
pub const SURFACE_2: Color32 = Color32::from_rgba_unmultiplied_const(255, 255, 255, 24);
pub const BORDER: Color32 = Color32::from_rgba_unmultiplied_const(255, 255, 255, 20);
pub const BORDER_HI: Color32 = Color32::from_rgba_unmultiplied_const(255, 255, 255, 44);
pub const TRACK: Color32 = Color32::from_rgba_unmultiplied_const(255, 255, 255, 28);

pub const TEXT: Color32 = Color32::from_rgb(232, 236, 242);
pub const MUTED: Color32 = Color32::from_rgb(156, 165, 178);
pub const FAINT: Color32 = Color32::from_rgb(108, 117, 131);

// Accent unique, desature : indigo ardoise.
pub const ACCENT: Color32 = Color32::from_rgb(124, 143, 230);
// Couleurs semantiques douces.
pub const GREEN: Color32 = Color32::from_rgb(98, 190, 142);
pub const AMBER: Color32 = Color32::from_rgb(214, 162, 96);
pub const RED: Color32 = Color32::from_rgb(220, 114, 114);
pub const COLD: Color32 = Color32::from_rgb(112, 168, 192);
pub const INK: Color32 = Color32::from_rgb(10, 12, 16);

pub const DISPLAY: &str = "display";

pub fn display_family() -> FontFamily {
    FontFamily::Name(Arc::from(DISPLAY))
}

pub fn display(size: f32) -> FontId {
    FontId::new(size, display_family())
}

pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

pub fn text(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| -> u8 { (x as f32 + (y as f32 - x as f32) * t).round() as u8 };
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// Couleur d'une temperature : bleu froid -> vert -> ambre -> rouge.
pub fn temp_color(c: f32) -> Color32 {
    if c < 55.0 {
        lerp_color(COLD, GREEN, ((c - 25.0) / 30.0).clamp(0.0, 1.0))
    } else if c < 75.0 {
        lerp_color(GREEN, AMBER, (c - 55.0) / 20.0)
    } else {
        lerp_color(AMBER, RED, ((c - 75.0) / 15.0).clamp(0.0, 1.0))
    }
}

pub fn install(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let load = |fonts: &mut egui::FontDefinitions, name: &str, candidates: &[&str]| -> bool {
        for path in candidates {
            if let Ok(bytes) = std::fs::read(path) {
                fonts
                    .font_data
                    .insert(name.to_owned(), egui::FontData::from_owned(bytes).into());
                return true;
            }
        }
        false
    };

    // Polices natives : Segoe UI / Consolas sous Windows, DejaVu / Noto / Liberation sous Linux.
    #[cfg(target_os = "windows")]
    let (sans_c, semibold_c, mono_c): (&[&str], &[&str], &[&str]) = (
        &[r"C:\Windows\Fonts\segoeui.ttf"],
        &[r"C:\Windows\Fonts\seguisb.ttf"],
        &[r"C:\Windows\Fonts\consola.ttf"],
    );
    #[cfg(target_os = "linux")]
    let (sans_c, semibold_c, mono_c): (&[&str], &[&str], &[&str]) = (
        &[
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
            "/usr/share/fonts/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/liberation/LiberationSans-Regular.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
        ],
        &[
            "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/dejavu/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/noto/NotoSans-SemiBold.ttf",
            "/usr/share/fonts/noto/NotoSans-Bold.ttf",
            "/usr/share/fonts/liberation/LiberationSans-Bold.ttf",
        ],
        &[
            "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
            "/usr/share/fonts/dejavu/DejaVuSansMono.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
            "/usr/share/fonts/noto/NotoSansMono-Regular.ttf",
            "/usr/share/fonts/liberation/LiberationMono-Regular.ttf",
        ],
    );

    let sans = load(&mut fonts, "sans", sans_c);
    let semibold = load(&mut fonts, "semibold", semibold_c);
    let mono_loaded = load(&mut fonts, "mono", mono_c);

    if sans {
        let fam = fonts.families.entry(FontFamily::Proportional).or_default();
        let mut next = vec!["sans".to_owned()];
        next.extend(fam.drain(..));
        *fam = next;
    }
    if mono_loaded {
        let fam = fonts.families.entry(FontFamily::Monospace).or_default();
        let mut next = vec!["mono".to_owned()];
        next.extend(fam.drain(..));
        *fam = next;
    }
    let default_prop = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let mut disp = Vec::new();
    if semibold {
        disp.push("semibold".to_owned());
    }
    disp.extend(default_prop);
    fonts.families.insert(display_family(), disp);

    ctx.set_fonts(fonts);

    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    style.text_styles = [
        (TextStyle::Body, text(13.5)),
        (TextStyle::Button, text(13.0)),
        (TextStyle::Small, text(11.5)),
        (TextStyle::Heading, display(20.0)),
        (TextStyle::Monospace, mono(12.5)),
    ]
    .into();
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.window_margin = egui::Margin::same(16);
    style.spacing.menu_margin = egui::Margin::same(8);
    style.spacing.interact_size.y = 28.0;

    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = Color32::from_rgb(17, 20, 26);
    v.window_stroke = Stroke::new(1.0, BORDER_HI);
    v.window_corner_radius = CornerRadius::same(14);
    v.menu_corner_radius = CornerRadius::same(10);
    v.extreme_bg_color = Color32::from_rgb(12, 14, 19);
    v.faint_bg_color = SURFACE_1;
    v.override_text_color = Some(TEXT);
    v.hyperlink_color = ACCENT;
    v.selection.bg_fill = Color32::from_rgba_unmultiplied(124, 143, 230, 96);
    v.selection.stroke = Stroke::new(1.0, ACCENT);
    v.widgets.noninteractive.bg_fill = SURFACE_1;
    v.widgets.noninteractive.weak_bg_fill = SURFACE_1;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.noninteractive.corner_radius = CornerRadius::same(8);
    v.widgets.inactive.bg_fill = SURFACE_1;
    v.widgets.inactive.weak_bg_fill = SURFACE_1;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.inactive.corner_radius = CornerRadius::same(8);
    v.widgets.hovered.bg_fill = SURFACE_2;
    v.widgets.hovered.weak_bg_fill = SURFACE_2;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, BORDER_HI);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.hovered.corner_radius = CornerRadius::same(8);
    v.widgets.active.bg_fill = SURFACE_2;
    v.widgets.active.weak_bg_fill = SURFACE_2;
    v.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT.gamma_multiply(0.8));
    v.widgets.active.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.active.corner_radius = CornerRadius::same(8);
    v.widgets.open.bg_fill = SURFACE_2;
    v.widgets.open.weak_bg_fill = SURFACE_2;
    v.widgets.open.bg_stroke = Stroke::new(1.0, BORDER_HI);
    v.widgets.open.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.open.corner_radius = CornerRadius::same(8);
    v.window_shadow = egui::epaint::Shadow {
        offset: [0, 12],
        blur: 36,
        spread: 0,
        color: Color32::from_black_alpha(120),
    };
    v.popup_shadow = egui::epaint::Shadow {
        offset: [0, 6],
        blur: 20,
        spread: 0,
        color: Color32::from_black_alpha(100),
    };
    style.visuals = v;
    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.set_style_of(egui::Theme::Dark, style.clone());
    ctx.set_style_of(egui::Theme::Light, style);
}
