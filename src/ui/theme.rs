//! Dark theme, fonts and small custom widgets.

use crate::engine::StatusKind;
use eframe::egui::{
    self, pos2, vec2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame,
    Margin, Response, RichText, Sense, Stroke, StrokeKind, TextStyle, Ui, Visuals, WidgetInfo,
    WidgetType,
};
use std::sync::Arc;

// Palette in the style of the DL launcher (graphite, warm salmon accent) with
// a "glass" look: surfaces are translucent white over a soft, coloured
// backdrop (`paint_backdrop`), with light hairline borders.

/// Premultiplied white with alpha `a` (a translucent glass layer).
const fn glass(a: u8) -> Color32 {
    Color32::from_rgba_premultiplied(a, a, a, a)
}

pub const BG: Color32 = Color32::from_rgb(12, 15, 18);
pub const CARD: Color32 = glass(13);
pub const CARD_HI: Color32 = glass(24);
pub const BORDER: Color32 = glass(30);
/// Brighter hairline for the top edge of glass surfaces.
pub const SHEEN: Color32 = glass(48);
pub const TEXT: Color32 = Color32::from_rgb(242, 243, 245);
pub const WEAK: Color32 = Color32::from_rgb(173, 177, 182);
pub const ACCENT: Color32 = Color32::from_rgb(229, 162, 143);
pub const ACCENT_FILL: Color32 = Color32::from_rgb(224, 144, 122);
pub const ACCENT_DIM: Color32 = Color32::from_rgb(98, 58, 49);
/// Dark text on accent fills.
pub const ON_ACCENT: Color32 = Color32::from_rgb(15, 18, 23);
pub const ERROR: Color32 = Color32::from_rgb(255, 165, 154);
pub const WARNING: Color32 = Color32::from_rgb(233, 200, 141);
pub const OK: Color32 = Color32::from_rgb(134, 214, 160);
const HOVER: Color32 = glass(36);
const PRESSED: Color32 = glass(48);
/// Bars at the top and bottom: dark, slightly see-through glass.
pub const BAR: Color32 = Color32::from_rgba_premultiplied(9, 11, 13, 150);

pub const BOLD: &str = "bold";

pub fn status_color(kind: StatusKind) -> Color32 {
    let [r, g, b] = crate::icon::status_rgb(kind);
    Color32::from_rgb(r, g, b)
}

/// Regular and semibold interface font of the system.
#[cfg(windows)]
fn system_fonts() -> (Option<Vec<u8>>, Option<Vec<u8>>) {
    let dir = std::env::var_os("WINDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "C:\\Windows".into())
        .join("Fonts");
    let read = |name| std::fs::read(dir.join(name)).ok();
    (read("segoeui.ttf"), read("seguisb.ttf"))
}

/// Regular and semibold interface font of the system.
#[cfg(not(windows))]
fn system_fonts() -> (Option<Vec<u8>>, Option<Vec<u8>>) {
    // Usual places on Debian/Ubuntu, Fedora and Arch, best match first.
    const FONTS: [(&str, &str); 8] = [
        ("opentype/inter/Inter-Regular.otf", "opentype/inter/Inter-SemiBold.otf"),
        ("truetype/noto/NotoSans-Regular.ttf", "truetype/noto/NotoSans-Bold.ttf"),
        ("noto/NotoSans-Regular.ttf", "noto/NotoSans-Bold.ttf"),
        ("google-noto/NotoSans-Regular.ttf", "google-noto/NotoSans-Bold.ttf"),
        ("truetype/ubuntu/Ubuntu-R.ttf", "truetype/ubuntu/Ubuntu-B.ttf"),
        ("truetype/dejavu/DejaVuSans.ttf", "truetype/dejavu/DejaVuSans-Bold.ttf"),
        ("dejavu-sans-fonts/DejaVuSans.ttf", "dejavu-sans-fonts/DejaVuSans-Bold.ttf"),
        ("TTF/DejaVuSans.ttf", "TTF/DejaVuSans-Bold.ttf"),
    ];
    let read = |name| std::fs::read(std::path::Path::new("/usr/share/fonts").join(name)).ok();
    FONTS
        .into_iter()
        .find_map(|(regular, bold)| Some((Some(read(regular)?), read(bold))))
        .unwrap_or_default()
}

/// Segoe UI from the Windows font folder, or a common Linux interface font,
/// with egui's fonts as fallback.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let (regular, semibold) = system_fonts();
    if let Some(bytes) = regular {
        fonts
            .font_data
            .insert("system".into(), Arc::new(FontData::from_owned(bytes)));
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            if let Some(list) = fonts.families.get_mut(&family) {
                let pos = if family == FontFamily::Proportional {
                    0
                } else {
                    list.len()
                };
                list.insert(pos, "system".into());
            }
        }
    }
    let mut bold = Vec::new();
    if let Some(bytes) = semibold {
        fonts.font_data.insert(
            "system-semibold".into(),
            Arc::new(FontData::from_owned(bytes)),
        );
        bold.push("system-semibold".to_string());
    }
    bold.extend(
        fonts
            .families
            .get(&FontFamily::Proportional)
            .cloned()
            .unwrap_or_default(),
    );
    fonts.families.insert(FontFamily::Name(BOLD.into()), bold);
    ctx.set_fonts(fonts);
}

pub fn apply(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.style_mut_of(egui::Theme::Dark, |style| {
        let mut v = Visuals::dark();
        v.panel_fill = Color32::TRANSPARENT;
        // Popups and dialogs float over text, so they stay almost opaque.
        v.window_fill = Color32::from_rgba_unmultiplied(24, 27, 32, 246);
        v.window_shadow = egui::Shadow {
            offset: [0, 14],
            blur: 40,
            spread: 0,
            color: Color32::from_black_alpha(140),
        };
        v.popup_shadow = egui::Shadow {
            offset: [0, 8],
            blur: 24,
            spread: 0,
            color: Color32::from_black_alpha(120),
        };
        v.extreme_bg_color = Color32::from_black_alpha(70);
        v.code_bg_color = Color32::from_black_alpha(60);
        v.faint_bg_color = CARD;
        v.override_text_color = Some(TEXT);
        v.hyperlink_color = ACCENT;
        v.selection.bg_fill = ACCENT_DIM;
        v.selection.stroke = Stroke::new(1.0_f32, ACCENT);
        v.window_stroke = Stroke::new(1.0_f32, SHEEN);
        v.window_corner_radius = CornerRadius::same(20);
        v.menu_corner_radius = CornerRadius::same(14);
        // Rounded like iOS controls; much larger values make checkboxes look round.
        let r = CornerRadius::same(9);
        v.widgets.noninteractive.bg_fill = CARD;
        v.widgets.noninteractive.weak_bg_fill = CARD;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT);
        v.widgets.noninteractive.corner_radius = r;
        v.widgets.inactive.bg_fill = CARD_HI;
        v.widgets.inactive.weak_bg_fill = CARD_HI;
        v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
        v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
        v.widgets.inactive.corner_radius = r;
        v.widgets.hovered.bg_fill = HOVER;
        v.widgets.hovered.weak_bg_fill = HOVER;
        v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, glass(70));
        v.widgets.hovered.fg_stroke = Stroke::new(1.5_f32, Color32::WHITE);
        v.widgets.hovered.corner_radius = r;
        v.widgets.active.bg_fill = PRESSED;
        v.widgets.active.weak_bg_fill = PRESSED;
        v.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
        v.widgets.active.fg_stroke = Stroke::new(1.5_f32, Color32::WHITE);
        v.widgets.active.corner_radius = r;
        v.widgets.open = v.widgets.active;
        // Fill the slider rail up to the handle so the value is visible.
        v.slider_trailing_fill = true;
        style.visuals = v;
        style.spacing.item_spacing = vec2(8.0, 6.0);
        style.spacing.button_padding = vec2(10.0, 4.0);
        style.spacing.interact_size.y = 26.0;
        style.spacing.combo_height = 320.0;
        style.spacing.window_margin = Margin::same(14);
        style
            .text_styles
            .insert(TextStyle::Body, FontId::proportional(14.0));
        style
            .text_styles
            .insert(TextStyle::Button, FontId::proportional(14.0));
        style
            .text_styles
            .insert(TextStyle::Small, FontId::proportional(12.0));
        style
            .text_styles
            .insert(TextStyle::Monospace, FontId::monospace(13.0));
        style.text_styles.insert(
            TextStyle::Heading,
            FontId::new(19.0, FontFamily::Name(BOLD.into())),
        );
    });
}

pub fn bold(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text)
        .family(FontFamily::Name(BOLD.into()))
        .size(size)
}

pub fn weak(text: impl Into<String>) -> RichText {
    RichText::new(text).color(WEAK).size(12.5)
}

pub fn card() -> Frame {
    Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(18)
        .inner_margin(Margin::same(14))
        .shadow(egui::Shadow {
            offset: [0, 6],
            blur: 22,
            spread: 0,
            color: Color32::from_black_alpha(55),
        })
}

/// Soft coloured glows behind the whole window, which the translucent glass
/// surfaces let through (like the blurred wallpaper behind iOS panels).
pub fn paint_backdrop(ctx: &egui::Context) {
    let rect = ctx.screen_rect();
    let p = ctx.layer_painter(egui::LayerId::background());
    p.rect_filled(rect, 0.0, BG);
    let (w, h) = (rect.width(), rect.height());
    let glows = [
        // (centre as a fraction of the window, radius as a fraction of the width, colour)
        (
            0.85,
            0.05,
            0.55,
            Color32::from_rgba_unmultiplied(224, 144, 122, 95),
        ),
        (
            0.10,
            0.95,
            0.60,
            Color32::from_rgba_unmultiplied(86, 98, 114, 105),
        ),
        (
            0.45,
            0.55,
            0.45,
            Color32::from_rgba_unmultiplied(196, 86, 106, 50),
        ),
        (
            0.05,
            0.10,
            0.35,
            Color32::from_rgba_unmultiplied(120, 110, 150, 48),
        ),
    ];
    for (fx, fy, fr, color) in glows {
        let c = pos2(rect.left() + fx * w, rect.top() + fy * h);
        radial_glow(&p, c, fr * w.max(h), color);
    }
}

/// Radial gradient from `color` at the centre to transparent at `radius`.
fn radial_glow(p: &egui::Painter, centre: egui::Pos2, radius: f32, color: Color32) {
    const RINGS: usize = 12;
    const SEGS: usize = 64;
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(centre, color);
    for ring in 1..=RINGS {
        let t = ring as f32 / RINGS as f32;
        // Smooth falloff: strong in the middle, fading gently to the edge.
        let k = (1.0 - t * t).powi(2);
        let c = color.gamma_multiply(k);
        for s in 0..SEGS {
            let a = std::f32::consts::TAU * s as f32 / SEGS as f32;
            mesh.colored_vertex(centre + radius * t * vec2(a.cos(), a.sin()), c);
        }
    }
    let idx = |ring: usize, s: usize| (1 + (ring - 1) * SEGS + s % SEGS) as u32;
    for s in 0..SEGS {
        mesh.add_triangle(0, idx(1, s), idx(1, s + 1));
    }
    for ring in 1..RINGS {
        for s in 0..SEGS {
            let (a, b) = (idx(ring, s), idx(ring, s + 1));
            let (c, d) = (idx(ring + 1, s), idx(ring + 1, s + 1));
            mesh.add_triangle(a, c, d);
            mesh.add_triangle(a, d, b);
        }
    }
    p.add(mesh);
}

/// A card filling one column of `ui.columns`. Columns use a justified
/// layout, which would stretch wrapped text and buttons, so the content of
/// the card gets a plain top-down layout.
pub fn column_card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    card()
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), add)
                .inner
        })
        .inner
}

pub fn section(ui: &mut Ui, title: &str) {
    ui.add_space(4.0);
    ui.label(bold(title, 15.0).color(TEXT));
}

/// On/off switch.
pub fn switch(ui: &mut Ui, on: &mut bool) -> Response {
    let size = vec2(40.0, 22.0);
    let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, enabled, *on, "switch"));
    if ui.is_rect_visible(rect) {
        let t = ui.ctx().animate_bool(response.id, *on);
        let off_bg = Color32::from_rgb(70, 73, 78);
        let on_bg = ACCENT_FILL;
        let mut bg = lerp_color(off_bg, on_bg, t);
        if !enabled {
            bg = bg.gamma_multiply(0.45);
        }
        let radius = rect.height() / 2.0;
        let stroke = if response.hovered() && enabled {
            Stroke::new(1.0_f32, Color32::from_rgb(140, 130, 127))
        } else {
            Stroke::NONE
        };
        ui.painter()
            .rect(rect, radius, bg, stroke, StrokeKind::Inside);
        let x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), t);
        let knob = if enabled {
            // Light knob when off, dark knob on the accent when on (as in DL).
            lerp_color(
                Color32::from_rgb(254, 251, 250),
                Color32::from_rgb(29, 34, 40),
                t,
            )
        } else {
            Color32::from_gray(150)
        };
        ui.painter()
            .circle_filled(pos2(x, rect.center().y), radius - 3.5, knob);
    }
    response
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// Small rounded label ("chip").
pub fn chip(ui: &mut Ui, text: &str, fg: Color32, bg: Color32) -> Response {
    Frame::new()
        .fill(bg)
        .corner_radius(10)
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| ui.label(RichText::new(text).color(fg).size(12.5)))
        .response
}

/// Coloured status pill ("● Active").
pub fn status_pill(ui: &mut Ui, kind: StatusKind, text: &str) {
    let c = status_color(kind);
    Frame::new()
        .fill(c.gamma_multiply(0.22))
        .stroke(Stroke::new(1.0_f32, c))
        .corner_radius(14)
        .inner_margin(Margin::symmetric(12, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 5.0, c);
                ui.label(bold(text, 14.5).color(Color32::WHITE));
            });
        });
}

/// Primary (accent) button.
pub fn primary(text: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text.to_string()).color(ON_ACCENT)).fill(ACCENT_FILL)
}

/// Destructive button.
pub fn danger(text: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text.to_string()).color(Color32::WHITE))
        .fill(Color32::from_rgb(189, 52, 60))
}

/// Coloured message line (errors, warnings, info).
pub fn message(ui: &mut Ui, color: Color32, icon: &str, text: &str) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(icon).color(color).strong());
        ui.label(RichText::new(text).color(color));
    });
}

/// Callout box for warnings and tips.
pub fn callout(ui: &mut Ui, color: Color32, add: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(color.gamma_multiply(0.10))
        .stroke(Stroke::new(1.0_f32, color.gamma_multiply(0.6)))
        .corner_radius(12)
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        });
}

/// The app logo, rendered once into a texture.
pub fn logo(ui: &mut Ui, size: f32) {
    const PX: u32 = 128;
    let id = egui::Id::new("deepbind_logo_texture");
    let tex = ui.ctx().data_mut(|d| d.get_temp::<egui::TextureHandle>(id));
    let tex = tex.unwrap_or_else(|| {
        let img = egui::ColorImage::from_rgba_unmultiplied(
            [PX as usize, PX as usize],
            &crate::icon::draw_brand_icon(PX),
        );
        let t = ui
            .ctx()
            .load_texture("deepbind_logo", img, egui::TextureOptions::LINEAR);
        ui.ctx().data_mut(|d| d.insert_temp(id, t.clone()));
        t
    });
    ui.add(egui::Image::new(&tex).fit_to_exact_size(vec2(size, size)));
}
