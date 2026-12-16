//! Dark theme, fonts and small custom widgets.

use crate::engine::StatusKind;
use eframe::egui::{
    self, pos2, vec2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame,
    Margin, Response, RichText, Sense, Stroke, StrokeKind, TextStyle, Ui, Visuals, WidgetInfo,
    WidgetType,
};
use std::sync::Arc;

pub const BG: Color32 = Color32::from_rgb(14, 18, 24);
pub const PANEL: Color32 = Color32::from_rgb(19, 24, 31);
pub const CARD: Color32 = Color32::from_rgb(25, 31, 40);
pub const CARD_HI: Color32 = Color32::from_rgb(31, 39, 50);
pub const BORDER: Color32 = Color32::from_rgb(42, 51, 64);
pub const TEXT: Color32 = Color32::from_rgb(226, 232, 240);
pub const WEAK: Color32 = Color32::from_rgb(148, 158, 173);
pub const ACCENT: Color32 = Color32::from_rgb(45, 212, 191);
pub const ACCENT_DIM: Color32 = Color32::from_rgb(17, 94, 89);
pub const ERROR: Color32 = Color32::from_rgb(248, 113, 113);
pub const WARNING: Color32 = Color32::from_rgb(251, 191, 36);
pub const OK: Color32 = Color32::from_rgb(74, 222, 128);

pub const BOLD: &str = "bold";

pub fn status_color(kind: StatusKind) -> Color32 {
    let [r, g, b] = crate::icon::status_rgb(kind);
    Color32::from_rgb(r, g, b)
}

/// Segoe UI from the Windows font folder, with egui's fonts as fallback.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let dir = std::env::var_os("WINDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "C:\\Windows".into())
        .join("Fonts");
    if let Ok(bytes) = std::fs::read(dir.join("segoeui.ttf")) {
        fonts
            .font_data
            .insert("segoe".into(), Arc::new(FontData::from_owned(bytes)));
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            if let Some(list) = fonts.families.get_mut(&family) {
                let pos = if family == FontFamily::Proportional {
                    0
                } else {
                    list.len()
                };
                list.insert(pos, "segoe".into());
            }
        }
    }
    let mut bold = Vec::new();
    if let Ok(bytes) = std::fs::read(dir.join("seguisb.ttf")) {
        fonts.font_data.insert(
            "segoe-semibold".into(),
            Arc::new(FontData::from_owned(bytes)),
        );
        bold.push("segoe-semibold".to_string());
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
        v.panel_fill = PANEL;
        v.window_fill = PANEL;
        v.extreme_bg_color = BG;
        v.faint_bg_color = CARD;
        v.override_text_color = Some(TEXT);
        v.hyperlink_color = ACCENT;
        v.selection.bg_fill = ACCENT_DIM;
        v.selection.stroke = Stroke::new(1.0_f32, ACCENT);
        v.window_stroke = Stroke::new(1.0_f32, BORDER);
        v.window_corner_radius = CornerRadius::same(10);
        v.menu_corner_radius = CornerRadius::same(8);
        // Windows 11 control radius; larger values make checkboxes look round.
        let r = CornerRadius::same(4);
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
        v.widgets.hovered.bg_fill = Color32::from_rgb(40, 50, 64);
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(40, 50, 64);
        v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(70, 84, 104));
        v.widgets.hovered.fg_stroke = Stroke::new(1.5_f32, Color32::WHITE);
        v.widgets.hovered.corner_radius = r;
        v.widgets.active.bg_fill = Color32::from_rgb(48, 61, 80);
        v.widgets.active.weak_bg_fill = Color32::from_rgb(48, 61, 80);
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
        .corner_radius(8)
        .inner_margin(Margin::same(12))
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
        let off_bg = Color32::from_rgb(55, 65, 81);
        let on_bg = Color32::from_rgb(20, 160, 140);
        let mut bg = lerp_color(off_bg, on_bg, t);
        if !enabled {
            bg = bg.gamma_multiply(0.45);
        }
        let radius = rect.height() / 2.0;
        let stroke = if response.hovered() && enabled {
            Stroke::new(1.0_f32, Color32::from_rgb(120, 136, 160))
        } else {
            Stroke::NONE
        };
        ui.painter()
            .rect(rect, radius, bg, stroke, StrokeKind::Inside);
        let x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), t);
        let knob = if enabled {
            Color32::WHITE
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
    egui::Button::new(RichText::new(text.to_string()).color(Color32::WHITE))
        .fill(Color32::from_rgb(15, 118, 110))
}

/// Destructive button.
pub fn danger(text: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text.to_string()).color(Color32::WHITE))
        .fill(Color32::from_rgb(153, 27, 27))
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
        .corner_radius(8)
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        });
}

/// The app logo drawn with the same artwork as the icon.
pub fn logo(ui: &mut Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    let p = ui.painter();
    p.rect_filled(
        rect,
        CornerRadius::same((size * 0.22) as u8),
        Color32::from_rgb(15, 118, 110),
    );
    let w = Stroke::new(size * 0.13, Color32::WHITE);
    let x0 = rect.left() + size * 0.345;
    p.line_segment(
        [
            pos2(x0, rect.top() + size * 0.22),
            pos2(x0, rect.top() + size * 0.78),
        ],
        w,
    );
    let c = pos2(rect.left() + size * 0.41, rect.center().y);
    let r = size * 0.215;
    let pts: Vec<_> = (0..=24)
        .map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * i as f32 / 24.0;
            pos2(c.x + r * a.cos(), c.y + r * a.sin())
        })
        .collect();
    p.add(egui::Shape::line(pts, w));
}
