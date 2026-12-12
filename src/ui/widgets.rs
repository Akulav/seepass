use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, CornerRadius, FontId, RichText, Stroke, TextStyle};
use seepass::strength;

use super::Shared;

/// The accent shared by Akulav's apps (`--accent #2d6fe8`): the main button's fill (white text) in both themes.
pub const ACCENT: Color32 = Color32::from_rgb(0x2d, 0x6f, 0xe8);
const ACCENT_HOVER: Color32 = Color32::from_rgb(0x3f, 0x7d, 0xf0);
/// Status colours (between the light and dark tokens, so they read on both themes).
pub const DANGER: Color32 = Color32::from_rgb(0xe5, 0x48, 0x4d);
pub const WARNING: Color32 = Color32::from_rgb(0xe0, 0x8a, 0x00);
pub const SUCCESS: Color32 = Color32::from_rgb(0x2f, 0xb0, 0x5a);

/// Control radius and card radius (AutoNode tokens).
pub const R_CONTROL: u8 = 10;
pub const R_CARD: u8 = 16;
/// Height of every button and field, so rows line up.
pub const CONTROL_H: f32 = 34.0;

/// Avatar colours, picked by hashing the entry title (muted, so they sit quietly on both themes).
const AVATAR_COLORS: [Color32; 8] = [
    Color32::from_rgb(0x7c, 0x6c, 0xf0),
    Color32::from_rgb(0xd9, 0x6a, 0xa0),
    Color32::from_rgb(0xe0, 0x7a, 0x5f),
    Color32::from_rgb(0x2d, 0x6f, 0xe8),
    Color32::from_rgb(0x1f, 0x9e, 0xd8),
    Color32::from_rgb(0x2a, 0xa1, 0x8f),
    Color32::from_rgb(0x4f, 0xa8, 0x5c),
    Color32::from_rgb(0xd8, 0x92, 0x2a),
];

/// The colour tokens of one theme.
#[derive(Clone, Copy)]
pub struct Palette {
    /// Window background.
    pub base: Color32,
    /// Cards, side bar, top bar.
    pub surface: Color32,
    /// Buttons and inputs at rest.
    pub control: Color32,
    pub hover: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    /// The accent as text / outline on this theme.
    pub accent: Color32,
    /// Selected row fill.
    pub selected: Color32,
}

pub fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            base: Color32::from_rgb(0x0a, 0x0c, 0x11),
            surface: Color32::from_rgb(0x11, 0x14, 0x1b),
            control: Color32::from_rgb(0x19, 0x1d, 0x26),
            hover: Color32::from_rgb(0x22, 0x27, 0x32),
            border: Color32::from_rgb(0x22, 0x27, 0x31),
            text: Color32::from_rgb(0xe6, 0xe9, 0xef),
            muted: Color32::from_rgb(0x8b, 0x93, 0xa5),
            accent: Color32::from_rgb(0x5b, 0x9d, 0xff),
            selected: Color32::from_rgb(0x17, 0x2a, 0x4d),
        }
    } else {
        Palette {
            base: Color32::from_rgb(0xf4, 0xf6, 0xfa),
            surface: Color32::WHITE,
            control: Color32::from_rgb(0xf1, 0xf3, 0xf8),
            hover: Color32::from_rgb(0xe6, 0xe9, 0xf0),
            border: Color32::from_rgb(0xe0, 0xe4, 0xec),
            text: Color32::from_rgb(0x12, 0x16, 0x20),
            muted: Color32::from_rgb(0x6a, 0x73, 0x86),
            accent: ACCENT,
            selected: Color32::from_rgb(0xe3, 0xed, 0xfd),
        }
    }
}

/// The palette of the theme currently in use.
pub fn pal(ui: &egui::Ui) -> Palette {
    palette(ui.visuals().dark_mode)
}

/// The look shared by Akulav's apps (tokens from `auto-node/public/app.css`), dark or light: blue-black or
/// blue-grey layers with hairline borders, 10 px controls, 16 px cards and dialogs, Segoe UI.
pub fn apply_style(ctx: &egui::Context, dark: bool) {
    let p = palette(dark);
    let mut v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = p.base;
    v.window_fill = p.surface;
    v.extreme_bg_color = p.base;
    v.faint_bg_color = p.surface;
    v.code_bg_color = p.control;
    v.window_stroke = Stroke::new(1.0_f32, p.border);
    v.override_text_color = None;
    for (w, fill, stroke, fg) in [
        (&mut v.widgets.noninteractive, p.surface, p.border, p.text),
        (&mut v.widgets.inactive, p.control, p.border, p.text),
        (&mut v.widgets.hovered, p.hover, p.border, p.text),
        (&mut v.widgets.active, p.hover, p.accent, p.text),
        (&mut v.widgets.open, p.hover, p.border, p.text),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = Stroke::new(1.0_f32, stroke);
        w.fg_stroke = Stroke::new(1.5_f32, fg);
        w.corner_radius = CornerRadius::same(R_CONTROL);
        w.expansion = 0.0;
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    v.selection.bg_fill = if dark { Color32::from_rgb(0x1f, 0x3f, 0x7a) } else { Color32::from_rgb(0xc9, 0xdb, 0xfa) };
    v.selection.stroke = Stroke::new(1.0_f32, p.accent);
    v.hyperlink_color = p.accent;
    v.text_cursor.stroke = Stroke::new(2.0_f32, p.accent);
    v.window_shadow = egui::Shadow {
        offset: [0, 12],
        blur: 32,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 120 } else { 40 }),
    };
    v.popup_shadow = egui::Shadow {
        offset: [0, 6],
        blur: 16,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 90 } else { 30 }),
    };
    v.window_corner_radius = CornerRadius::same(R_CARD);
    v.menu_corner_radius = CornerRadius::same(R_CONTROL);
    v.slider_trailing_fill = true;
    v.striped = false;
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.button_padding = egui::vec2(14.0, 7.0);
        s.spacing.interact_size.y = CONTROL_H;
        s.spacing.window_margin = egui::Margin::same(24);
        s.spacing.menu_margin = egui::Margin::same(6);
        s.spacing.icon_width = 18.0;
        s.spacing.icon_width_inner = 10.0;
        s.spacing.scroll = egui::style::ScrollStyle::floating();
        s.text_styles.insert(TextStyle::Body, FontId::proportional(14.5));
        s.text_styles.insert(TextStyle::Button, FontId::proportional(14.5));
        s.text_styles.insert(TextStyle::Heading, FontId::proportional(22.0));
        s.text_styles.insert(TextStyle::Monospace, FontId::monospace(14.5));
        s.text_styles.insert(TextStyle::Small, FontId::proportional(12.5));
    });
}

/// Windows 11's UI font: Segoe UI (and Cascadia Mono / Consolas for passwords) read from the Windows fonts folder,
/// before egui's own fonts. Other systems keep egui's fonts. Nothing is downloaded.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let windir = std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into());
    let read = |file: &str| -> Option<Vec<u8>> {
        if !cfg!(windows) {
            return None;
        }
        std::fs::read(std::path::Path::new(&windir).join("Fonts").join(file)).ok()
    };
    for (family, name, files) in [
        (egui::FontFamily::Proportional, "segoe-ui", &["segoeui.ttf"][..]),
        (egui::FontFamily::Monospace, "mono", &["CascadiaMono.ttf", "consola.ttf"][..]),
    ] {
        if let Some(bytes) = files.iter().find_map(|f| read(f)) {
            fonts.font_data.insert(name.into(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
            fonts.families.entry(family).or_default().insert(0, name.into());
        }
    }
    ctx.set_fonts(fonts);
}

/// Upload the app icon once so screens can draw it.
pub fn load_logo(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../../assets/seepass-256.png")).ok()?;
    let image = egui::ColorImage::from_rgba_unmultiplied([icon.width as usize, icon.height as usize], &icon.rgba);
    let options =
        egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR };
    Some(ctx.load_texture("seepass-logo", image, options))
}

/// The app icon at `size` points, or nothing if it failed to load.
pub fn logo(ui: &mut egui::Ui, logo: &Option<egui::TextureHandle>, size: f32) {
    if let Some(tex) = logo {
        ui.add(egui::Image::new((tex.id(), egui::vec2(size, size))));
    }
}

/// Filled accent button for the main action on a screen.
pub fn primary_button(text: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text).strong().color(Color32::WHITE))
        .fill(ACCENT)
        .stroke(Stroke::NONE)
        .min_size(egui::vec2(0.0, CONTROL_H))
}

/// Accent button that also brightens on hover (egui's own hover only changes the frame of default buttons).
pub fn primary(ui: &mut egui::Ui, text: &str, width: f32) -> egui::Response {
    let id = ui.next_auto_id();
    let hovered = ui.ctx().read_response(id).is_some_and(|r| r.hovered() && r.enabled());
    let fill = if hovered { ACCENT_HOVER } else { ACCENT };
    sized(
        ui,
        width,
        egui::Button::new(RichText::new(text).strong().color(Color32::WHITE)).fill(fill).stroke(Stroke::NONE),
    )
}

/// Add a button `width` wide (0 = fit the text) with its text centred.
fn sized(ui: &mut egui::Ui, width: f32, b: egui::Button<'_>) -> egui::Response {
    if width > 0.0 {
        ui.add_sized([width, CONTROL_H], b)
    } else {
        ui.add(b.min_size(egui::vec2(0.0, CONTROL_H)))
    }
}

/// Plain framed button of a fixed width (0 = fit the text).
pub fn button(ui: &mut egui::Ui, text: impl Into<egui::WidgetText>, width: f32) -> egui::Response {
    sized(ui, width, egui::Button::new(text))
}

/// Framed button with red text, for destructive actions.
pub fn danger_button(ui: &mut egui::Ui, text: &str, width: f32) -> egui::Response {
    sized(
        ui,
        width,
        egui::Button::new(RichText::new(text).color(DANGER)).stroke(Stroke::new(1.0_f32, DANGER.gamma_multiply(0.5))),
    )
}

/// A card: surface fill, hairline border, 16 px corners.
pub fn card(ui: &egui::Ui) -> egui::Frame {
    let p = pal(ui);
    egui::Frame::new()
        .fill(p.surface)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(CornerRadius::same(R_CARD))
        .inner_margin(egui::Margin::symmetric(20, 16))
}

/// Small upper-case section caption above a card.
pub fn caption(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(11.5).strong().color(pal(ui).muted));
}

/// Muted text.
pub fn muted(ui: &egui::Ui, text: impl Into<String>) -> RichText {
    RichText::new(text).color(pal(ui).muted)
}

/// A full-width hairline.
pub fn divider(ui: &mut egui::Ui) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().rect_filled(r, CornerRadius::ZERO, pal(ui).border);
}

/// Run `add` in a column at most `max_w` wide, centred in the space that is left: pages grow with the window up to
/// that width and stay centred beyond it.
pub fn centered(ui: &mut egui::Ui, max_w: f32, add: impl FnOnce(&mut egui::Ui)) {
    let avail = ui.available_rect_before_wrap();
    let w = avail.width().min(max_w);
    let rect =
        egui::Rect::from_min_size(egui::pos2(avail.center().x - w / 2.0, avail.top()), egui::vec2(w, avail.height()));
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), add);
    ui.allocate_rect(avail, egui::Sense::hover());
}

/// Lay out `n` equal-width items centred in the row; `add(ui, i, width)` draws item `i`.
pub fn centered_row(ui: &mut egui::Ui, n: usize, item_w: f32, add: impl FnMut(&mut egui::Ui, usize, f32)) {
    let gap = ui.spacing().item_spacing.x;
    let total = n as f32 * item_w + (n.saturating_sub(1)) as f32 * gap;
    right_row(ui, item_w, n, ((ui.available_width() - total) / 2.0).max(0.0), add);
}

/// Lay out `n` equal-width items against the right edge (dialog buttons).
pub fn end_row(ui: &mut egui::Ui, n: usize, item_w: f32, add: impl FnMut(&mut egui::Ui, usize, f32)) {
    let gap = ui.spacing().item_spacing.x;
    let total = n as f32 * item_w + (n.saturating_sub(1)) as f32 * gap;
    right_row(ui, item_w, n, (ui.available_width() - total).max(0.0), add);
}

fn right_row(ui: &mut egui::Ui, item_w: f32, n: usize, lead: f32, mut add: impl FnMut(&mut egui::Ui, usize, f32)) {
    ui.horizontal(|ui| {
        ui.add_space(lead);
        for i in 0..n {
            add(ui, i, item_w);
        }
    });
}

/// Segmented control: equal segments in a rounded track, the current one lifted.
/// Returns true when the selection changed.
pub fn tab_strip(ui: &mut egui::Ui, tabs: &[&str], current: &mut usize) -> bool {
    let h = 32.0;
    let (bar, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), h + 8.0), egui::Sense::hover());
    let p = pal(ui);
    ui.painter().rect(
        bar,
        CornerRadius::same(R_CONTROL),
        p.control,
        Stroke::new(1.0_f32, p.border),
        egui::StrokeKind::Inside,
    );
    let inner = bar.shrink(4.0);
    let n = tabs.len().max(1) as f32;
    let w = (inner.width() - 4.0 * (n - 1.0)) / n;
    let mut changed = false;
    for (i, label) in tabs.iter().enumerate() {
        let r =
            egui::Rect::from_min_size(egui::pos2(inner.left() + i as f32 * (w + 4.0), inner.top()), egui::vec2(w, h));
        let resp = ui.interact(r, ui.id().with(("tab", i)), egui::Sense::click());
        let on = *current == i;
        if on {
            ui.painter().rect(
                r,
                CornerRadius::same(7),
                p.surface,
                Stroke::new(1.0_f32, p.border),
                egui::StrokeKind::Inside,
            );
        } else if resp.hovered() {
            ui.painter().rect_filled(r, CornerRadius::same(7), p.hover);
        }
        let color = if on { p.text } else { p.muted };
        let font = FontId::proportional(14.0);
        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, *label, font, color);
        resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, *label));
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !on {
            *current = i;
            changed = true;
        }
    }
    changed
}

/// Width of the square icon buttons (show/hide, generate), so rows next to them line up.
pub const ICON_BTN: f32 = CONTROL_H;

/// A framed button that stays highlighted while `on` (toolbar toggles, theme choice).
pub fn toggle_button(ui: &mut egui::Ui, on: bool, text: &str) -> egui::Response {
    let p = pal(ui);
    let mut b = egui::Button::new(if on { RichText::new(text).color(p.accent) } else { RichText::new(text) })
        .min_size(egui::vec2(0.0, CONTROL_H));
    if on {
        b = b.fill(p.selected).stroke(Stroke::new(1.0_f32, p.accent.gamma_multiply(0.6)));
    }
    ui.add(b)
}

/// A square framed icon button.
pub fn icon_button(ui: &mut egui::Ui, icon: &str) -> egui::Response {
    icon_sized(ui, egui::Button::new(icon))
}

/// Square icon button: small padding so it stays exactly `ICON_BTN` wide.
fn icon_sized(ui: &mut egui::Ui, b: egui::Button<'_>) -> egui::Response {
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = egui::vec2(4.0, 4.0);
        ui.add_sized([ICON_BTN, CONTROL_H], b)
    })
    .inner
}

/// A square framed icon button that stays highlighted while `on` (show / hide).
pub fn icon_toggle(ui: &mut egui::Ui, on: bool, icon: &str) -> egui::Response {
    let p = pal(ui);
    let mut b = egui::Button::new(icon);
    if on {
        b = b.fill(p.selected).stroke(Stroke::new(1.0_f32, p.accent.gamma_multiply(0.6)));
    }
    icon_sized(ui, b)
}

/// On/off switch. Returns a response that is `changed()` when flipped.
pub fn switch(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let size = egui::vec2(40.0, 22.0);
    let (rect, mut resp) = ui.allocate_exact_size(size, egui::Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, *on, ""));
    let t = ui.ctx().animate_bool_responsive(resp.id, *on);
    let p = pal(ui);
    let track = if *on { ACCENT } else { p.hover };
    ui.painter().rect(rect, CornerRadius::same(11), track, Stroke::new(1.0_f32, p.border), egui::StrokeKind::Inside);
    let x = egui::lerp(rect.left() + 11.0..=rect.right() - 11.0, t);
    ui.painter().circle_filled(egui::pos2(x, rect.center().y), 8.0, Color32::WHITE);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn banner(color: Color32) -> egui::Frame {
    egui::Frame::new()
        .fill(color.gamma_multiply(0.12))
        .stroke(Stroke::new(1.0_f32, color.gamma_multiply(0.45)))
        .corner_radius(CornerRadius::same(R_CONTROL))
        .inner_margin(egui::Margin::symmetric(14, 10))
}

pub fn avatar_color(title: &str) -> Color32 {
    let h = title.to_lowercase().bytes().fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
    AVATAR_COLORS[h as usize % AVATAR_COLORS.len()]
}

/// Paint a rounded-square avatar with the title's first letter, centred on `center`.
pub fn paint_avatar(painter: &egui::Painter, center: egui::Pos2, radius: f32, title: &str) {
    let rect = egui::Rect::from_center_size(center, egui::vec2(radius * 2.0, radius * 2.0));
    let r = (radius * 0.55).round().clamp(4.0, 255.0) as u8;
    painter.rect_filled(rect, CornerRadius::same(r), avatar_color(title));
    let letter: String = title.trim().chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_else(|| "?".into());
    painter.text(center, egui::Align2::CENTER_CENTER, letter, FontId::proportional(radius), Color32::WHITE);
}

pub fn avatar(ui: &mut egui::Ui, title: &str, size: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    paint_avatar(ui.painter(), rect.center(), size / 2.0, title);
}

/// One row of the entry list: avatar, title, username, optional star.
pub fn entry_row(ui: &mut egui::Ui, selected: bool, title: &str, user: &str, favorite: bool) -> egui::Response {
    let height = 52.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), height), egui::Sense::click());
    // Give screen readers (and the UI tests) something to read.
    let label = if title.is_empty() { "(untitled)" } else { title };
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, label));
    if ui.is_rect_visible(rect) {
        let p = pal(ui);
        let painter = ui.painter_at(rect);
        if selected {
            painter.rect_filled(rect, CornerRadius::same(R_CONTROL), p.selected);
            let bar = egui::Rect::from_min_size(egui::pos2(rect.left(), rect.center().y - 10.0), egui::vec2(3.0, 20.0));
            painter.rect_filled(bar, CornerRadius::same(2), p.accent);
        } else if resp.hovered() {
            painter.rect_filled(rect, CornerRadius::same(R_CONTROL), p.hover);
        }
        paint_avatar(&painter, egui::pos2(rect.left() + 28.0, rect.center().y), 16.0, label);

        let text_left = rect.left() + 56.0;
        let right_pad = if favorite { 30.0 } else { 10.0 };
        let max_w = (rect.right() - right_pad - text_left).max(10.0);
        let title_galley = painter.layout(label.to_string(), FontId::proportional(14.5), p.text, f32::INFINITY);
        let clip =
            egui::Rect::from_min_max(egui::pos2(text_left, rect.top()), egui::pos2(text_left + max_w, rect.bottom()));
        let painter = painter.with_clip_rect(clip);
        if user.is_empty() {
            painter.galley(egui::pos2(text_left, rect.center().y - title_galley.size().y / 2.0), title_galley, p.text);
        } else {
            painter.galley(egui::pos2(text_left, rect.center().y - title_galley.size().y + 1.0), title_galley, p.text);
            painter.text(
                egui::pos2(text_left, rect.center().y + 2.0),
                egui::Align2::LEFT_TOP,
                user,
                FontId::proportional(12.5),
                p.muted,
            );
        }
        if favorite {
            ui.painter().text(
                egui::pos2(rect.right() - 16.0, rect.center().y),
                egui::Align2::CENTER_CENTER,
                "★",
                FontId::proportional(13.0),
                WARNING,
            );
        }
    }
    resp
}

/// Single-line password field with a show/hide toggle.
pub fn secret_field(ui: &mut egui::Ui, value: &mut String, shown: &mut bool, hint: &str) -> egui::Response {
    // Measure before entering the row so stacked fields line up exactly.
    let width = ui.available_width() - ICON_BTN - ui.spacing().item_spacing.x;
    ui.horizontal(|ui| {
        let resp = ui.add(text_input(egui::TextEdit::singleline(value).password(!*shown).hint_text(hint), width));
        if icon_toggle(ui, *shown, "👁").on_hover_text(if *shown { "Hide" } else { "Show" }).clicked() {
            *shown = !*shown;
        }
        resp
    })
    .inner
}

/// Text input styled to the control height.
pub fn text_input(edit: egui::TextEdit<'_>, width: f32) -> egui::TextEdit<'_> {
    // egui adds the margin on top of the desired width.
    edit.desired_width(width - 20.0).margin(egui::vec2(10.0, 8.0)).min_size(egui::vec2(0.0, CONTROL_H))
}

pub fn score_color(score: u8) -> Color32 {
    match score {
        0 | 1 => DANGER,
        2 => WARNING,
        3 => Color32::from_rgb(110, 185, 90),
        _ => SUCCESS,
    }
}

/// Five-segment strength bar with the verdict below.
pub fn strength_meter(ui: &mut egui::Ui, password: &str) {
    if password.is_empty() {
        return;
    }
    let s = strength::assess(password, &[]);
    let color = score_color(s.score);
    let p = pal(ui);
    let (bar, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 4.0), egui::Sense::hover());
    let gap = 4.0;
    let w = (bar.width() - 4.0 * gap) / 5.0;
    for i in 0..5 {
        let r = egui::Rect::from_min_size(egui::pos2(bar.left() + i as f32 * (w + gap), bar.top()), egui::vec2(w, 4.0));
        let fill = if i <= s.score as usize { color } else { p.hover };
        ui.painter().rect_filled(r, CornerRadius::same(2), fill);
    }
    ui.label(
        RichText::new(format!("{} · offline crack time ≈ {}", strength::label(s.score), s.crack_time))
            .small()
            .color(p.muted),
    );
    if let Some(w) = s.warning {
        ui.label(RichText::new(w).small().color(color));
    }
}

/// Small coloured pill, e.g. "strong" next to a password.
pub fn pill(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::new()
        .fill(color.gamma_multiply(0.15))
        .corner_radius(CornerRadius::same(R_CONTROL))
        .inner_margin(egui::Margin::symmetric(8, 1))
        .show(ui, |ui| ui.label(RichText::new(text).size(11.5).color(color)));
}

pub fn error_label(ui: &mut egui::Ui, error: &Option<String>) {
    if let Some(e) = error {
        ui.label(RichText::new(e).color(DANGER));
    }
}

/// Thin footer: lock state and timers on the left, toast in the middle, version on the right.
pub fn status_bar(ctx: &egui::Context, shared: &mut Shared, unlocked: bool) {
    if shared.toast.as_ref().is_some_and(|t| Instant::now() >= t.until) {
        shared.toast = None;
    }
    let p = palette(ctx.style().visuals.dark_mode);
    let frame = egui::Frame::new()
        .fill(p.surface)
        .stroke(Stroke::new(1.0_f32, p.border))
        .inner_margin(egui::Margin::symmetric(16, 6));
    egui::TopBottomPanel::bottom("status").frame(frame).show_separator_line(false).show(ctx, |ui| {
        ui.horizontal(|ui| {
            let dot = |ui: &mut egui::Ui, c: Color32| {
                let (r, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                ui.painter().circle_filled(r.center(), 3.5, c);
            };
            if unlocked {
                dot(ui, SUCCESS);
                ui.label(RichText::new("Unlocked").small().color(p.text));
                if let Some(left) = shared.auto_lock_remaining() {
                    let text = RichText::new(format!("· locks in {}", mmss(left))).small();
                    ui.label(if left < Duration::from_secs(60) { text.color(WARNING) } else { text.color(p.muted) })
                        .on_hover_text("Auto-lock after inactivity (Settings)");
                }
            } else {
                dot(ui, p.muted);
                ui.label(RichText::new("Locked").small().color(p.muted));
            }
            if let Some(left) = shared.clipboard.remaining() {
                ui.label(
                    RichText::new(format!("· clipboard clears in {} s", left.as_secs() + 1)).small().color(WARNING),
                );
            }
            // Right side first, so the (possibly long) path gets whatever is left.
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(format!("v{}", seepass::VERSION)).small().color(p.muted));
                if let Some(t) = &shared.toast {
                    let text = RichText::new(&t.text).small();
                    ui.label(if t.error { text.color(DANGER) } else { text.color(p.text).strong() });
                    if let Some(rem) = t.until.checked_duration_since(Instant::now()) {
                        ctx.request_repaint_after(rem);
                    }
                } else {
                    let path = shared.vault_path.display().to_string();
                    ui.add(egui::Label::new(RichText::new(&path).small().color(p.muted)).truncate())
                        .on_hover_text(path);
                }
            });
        });
    });
}

fn mmss(d: Duration) -> String {
    let s = d.as_secs();
    format!("{}:{:02}", s / 60, s % 60)
}

/// "3 days ago" style formatting for unix timestamps.
pub fn ago(unix: u64) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    human_age(now.saturating_sub(unix))
}

pub fn human_age(secs: u64) -> String {
    match secs {
        0..=59 => "just now".into(),
        60..=3599 => format!("{} min ago", secs / 60),
        3600..=86_399 => format!("{} h ago", secs / 3600),
        86_400..=172_799 => "yesterday".into(),
        172_800..=5_183_999 => format!("{} days ago", secs / 86_400),
        5_184_000..=63_071_999 => format!("{} months ago", secs / 2_592_000),
        _ => format!("{} years ago", secs / 31_536_000),
    }
}

/// A dialog's button row: buttons against the right edge, the first one added rightmost.
pub fn actions(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), CONTROL_H),
        egui::Layout::right_to_left(egui::Align::Center),
        add,
    );
}
