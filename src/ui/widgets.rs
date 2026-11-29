use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, CornerRadius, FontId, RichText, Stroke, TextStyle};
use seepass::strength;

use super::Shared;

/// The accent shared by Akulav's apps (`--accent #2d6fe8`): the main button's fill (white text) in both themes.
pub const ACCENT: Color32 = Color32::from_rgb(0x2d, 0x6f, 0xe8);
/// Status colours (between the light and dark tokens, so they read on both themes).
pub const DANGER: Color32 = Color32::from_rgb(0xe5, 0x48, 0x4d);
pub const WARNING: Color32 = Color32::from_rgb(0xe0, 0x8a, 0x00);
pub const SUCCESS: Color32 = Color32::from_rgb(0x2f, 0xb0, 0x5a);

/// Avatar colours, picked by hashing the entry title.
const AVATAR_COLORS: [Color32; 8] = [
    Color32::from_rgb(172, 126, 241),
    Color32::from_rgb(249, 118, 176),
    Color32::from_rgb(253, 138, 114),
    Color32::from_rgb(95, 77, 221),
    Color32::from_rgb(24, 161, 251),
    Color32::from_rgb(38, 166, 154),
    Color32::from_rgb(102, 187, 106),
    Color32::from_rgb(255, 167, 38),
];

/// The look shared by Akulav's apps (tokens from `auto-node/public/app.css`), dark or light: blue-black or
/// blue-grey layers with hairline borders, 10 px controls, 16 px cards and dialogs, Segoe UI.
pub fn apply_style(ctx: &egui::Context, dark: bool) {
    let mut v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    let (base, card, control, hover, border, field) = if dark {
        (
            Color32::from_rgb(0x0a, 0x0c, 0x11),
            Color32::from_rgb(0x13, 0x16, 0x1d),
            Color32::from_rgb(0x1b, 0x1f, 0x28),
            Color32::from_rgb(0x26, 0x2b, 0x36),
            Color32::from_rgb(0x26, 0x2a, 0x33),
            Color32::from_rgb(0x0f, 0x12, 0x18),
        )
    } else {
        (
            Color32::from_rgb(0xf4, 0xf6, 0xfa),
            Color32::from_rgb(0xff, 0xff, 0xff),
            Color32::from_rgb(0xf0, 0xf2, 0xf7),
            Color32::from_rgb(0xe5, 0xe8, 0xef),
            Color32::from_rgb(0xdf, 0xe3, 0xeb),
            Color32::WHITE,
        )
    };
    v.panel_fill = base;
    v.window_fill = card;
    v.extreme_bg_color = field;
    v.faint_bg_color = card;
    v.window_stroke = Stroke::new(1.0_f32, border);
    for (w, fill) in [
        (&mut v.widgets.noninteractive, card),
        (&mut v.widgets.inactive, control),
        (&mut v.widgets.hovered, hover),
        (&mut v.widgets.active, control),
        (&mut v.widgets.open, hover),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = Stroke::new(1.0_f32, border);
        w.corner_radius = CornerRadius::same(10);
        w.expansion = 0.0;
    }
    let accent = if dark { Color32::from_rgb(0x5b, 0x9d, 0xff) } else { ACCENT };
    v.selection.bg_fill = if dark { Color32::from_rgb(0x1f, 0x3f, 0x7a) } else { Color32::from_rgb(0xc9, 0xdb, 0xfa) };
    v.selection.stroke = Stroke::new(1.0_f32, accent);
    v.hyperlink_color = accent;
    v.text_cursor.stroke = Stroke::new(2.0_f32, accent);
    v.window_shadow = egui::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(70) };
    v.popup_shadow = egui::Shadow { offset: [0, 4], blur: 12, spread: 0, color: Color32::from_black_alpha(50) };
    v.window_corner_radius = CornerRadius::same(16);
    v.menu_corner_radius = CornerRadius::same(10);
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.button_padding = egui::vec2(12.0, 6.0);
        s.spacing.interact_size.y = 30.0;
        s.spacing.window_margin = egui::Margin::same(16);
        s.text_styles.insert(TextStyle::Body, FontId::proportional(14.5));
        s.text_styles.insert(TextStyle::Button, FontId::proportional(14.5));
        s.text_styles.insert(TextStyle::Heading, FontId::proportional(24.0));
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
    egui::Button::new(RichText::new(text).strong().color(Color32::WHITE)).fill(ACCENT).stroke(Stroke::NONE)
}

/// A rounded panel used for the details "cards" and banners.
pub fn card(ui: &egui::Ui) -> egui::Frame {
    egui::Frame::new()
        .fill(ui.visuals().faint_bg_color)
        .corner_radius(CornerRadius::same(16))
        .inner_margin(egui::Margin::symmetric(14, 10))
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

/// Windows 11 style tab strip: equal tabs in a flat bar, the current one lifted and marked with the accent.
/// Returns true when the selection changed.
pub fn tab_strip(ui: &mut egui::Ui, tabs: &[&str], current: &mut usize) -> bool {
    let h = 34.0;
    let (bar, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), h + 8.0), egui::Sense::hover());
    let v = ui.visuals().clone();
    let accent = v.hyperlink_color;
    ui.painter().rect(bar, CornerRadius::same(8), v.extreme_bg_color, v.window_stroke, egui::StrokeKind::Inside);
    let inner = bar.shrink(4.0);
    let n = tabs.len().max(1) as f32;
    let w = (inner.width() - 4.0 * (n - 1.0)) / n;
    let mut changed = false;
    for (i, label) in tabs.iter().enumerate() {
        let r =
            egui::Rect::from_min_size(egui::pos2(inner.left() + i as f32 * (w + 4.0), inner.top()), egui::vec2(w, h));
        let resp = ui.interact(r, ui.id().with(("tab", i)), egui::Sense::click());
        let on = *current == i;
        let fill = if on {
            v.widgets.inactive.bg_fill
        } else if resp.hovered() {
            v.widgets.hovered.bg_fill
        } else {
            Color32::TRANSPARENT
        };
        ui.painter().rect_filled(r, CornerRadius::same(4), fill);
        if on {
            let line = egui::Rect::from_min_max(
                egui::pos2(r.center().x - 14.0, r.bottom() - 3.0),
                egui::pos2(r.center().x + 14.0, r.bottom()),
            );
            ui.painter().rect_filled(line, CornerRadius::same(2), accent);
        }
        let color = if on || resp.hovered() { v.strong_text_color() } else { v.text_color() };
        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, *label, FontId::proportional(14.5), color);
        resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, *label));
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !on {
            *current = i;
            changed = true;
        }
    }
    changed
}

/// Width of the square icon buttons (show/hide, generate), so rows next to them line up.
pub const ICON_BTN: f32 = 32.0;

/// A framed button that stays highlighted while `on` (toolbar toggles, theme choice).
pub fn toggle_button(ui: &mut egui::Ui, on: bool, text: &str) -> egui::Response {
    ui.add(egui::Button::new(text).selected(on).min_size(egui::vec2(0.0, 30.0)))
}

/// A square framed icon button.
pub fn icon_button(ui: &mut egui::Ui, icon: &str) -> egui::Response {
    ui.add(egui::Button::new(icon).min_size(egui::vec2(ICON_BTN, 30.0)))
}

/// A square framed icon button that stays highlighted while `on` (show / hide).
pub fn icon_toggle(ui: &mut egui::Ui, on: bool, icon: &str) -> egui::Response {
    ui.add(egui::Button::new(icon).selected(on).min_size(egui::vec2(ICON_BTN, 30.0)))
}

pub fn banner(color: Color32) -> egui::Frame {
    egui::Frame::new()
        .fill(color.gamma_multiply(0.18))
        .stroke(Stroke::new(1.0_f32, color.gamma_multiply(0.6)))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(12, 8))
}

pub fn avatar_color(title: &str) -> Color32 {
    let h = title.to_lowercase().bytes().fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
    AVATAR_COLORS[h as usize % AVATAR_COLORS.len()]
}

/// Paint a round avatar with the title's first letter, centred on `center`.
pub fn paint_avatar(painter: &egui::Painter, center: egui::Pos2, radius: f32, title: &str) {
    painter.circle_filled(center, radius, avatar_color(title));
    let letter: String = title.trim().chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_else(|| "?".into());
    painter.text(center, egui::Align2::CENTER_CENTER, letter, FontId::proportional(radius * 1.05), Color32::WHITE);
}

pub fn avatar(ui: &mut egui::Ui, title: &str, size: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    paint_avatar(ui.painter(), rect.center(), size / 2.0, title);
}

/// One row of the entry list: avatar, title, username, optional star.
pub fn entry_row(ui: &mut egui::Ui, selected: bool, title: &str, user: &str, favorite: bool) -> egui::Response {
    let height = 48.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), height), egui::Sense::click());
    // Give screen readers (and the UI tests) something to read.
    let label = if title.is_empty() { "(untitled)" } else { title };
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, label));
    if ui.is_rect_visible(rect) {
        let painter = ui.painter_at(rect);
        let v = ui.visuals();
        if selected {
            painter.rect_filled(rect, CornerRadius::same(8), ACCENT.gamma_multiply(0.35));
        } else if resp.hovered() {
            painter.rect_filled(rect, CornerRadius::same(8), v.widgets.hovered.weak_bg_fill);
        }
        let title = if title.is_empty() { "(untitled)" } else { title };
        paint_avatar(&painter, egui::pos2(rect.left() + 24.0, rect.center().y), 15.0, title);

        let text_left = rect.left() + 48.0;
        let right_pad = if favorite { 28.0 } else { 8.0 };
        let max_w = (rect.right() - right_pad - text_left).max(10.0);
        let strong = v.strong_text_color();
        // On the accent-tinted selected row the usual weak grey is too faint.
        let weak = if selected { strong.gamma_multiply(0.75) } else { v.weak_text_color() };
        let title_galley = painter.layout(title.to_string(), FontId::proportional(15.0), strong, f32::INFINITY);
        let clip =
            egui::Rect::from_min_max(egui::pos2(text_left, rect.top()), egui::pos2(text_left + max_w, rect.bottom()));
        let painter = painter.with_clip_rect(clip);
        if user.is_empty() {
            painter.galley(egui::pos2(text_left, rect.center().y - title_galley.size().y / 2.0), title_galley, strong);
        } else {
            painter.galley(egui::pos2(text_left, rect.top() + 6.0), title_galley, strong);
            painter.text(
                egui::pos2(text_left, rect.bottom() - 7.0),
                egui::Align2::LEFT_BOTTOM,
                user,
                FontId::proportional(12.5),
                weak,
            );
        }
        if favorite {
            ui.painter().text(
                egui::pos2(rect.right() - 14.0, rect.center().y),
                egui::Align2::CENTER_CENTER,
                "★",
                FontId::proportional(14.0),
                WARNING,
            );
        }
    }
    resp
}

/// Single-line password field with a show/hide toggle.
pub fn secret_field(ui: &mut egui::Ui, value: &mut String, shown: &mut bool, hint: &str) -> egui::Response {
    // Measure before entering the row so stacked fields line up exactly.
    let width = ui.available_width() - ICON_BTN - 8.0;
    ui.horizontal(|ui| {
        let resp = ui.add(egui::TextEdit::singleline(value).password(!*shown).hint_text(hint).desired_width(width));
        if icon_toggle(ui, *shown, "👁").on_hover_text(if *shown { "Hide" } else { "Show" }).clicked() {
            *shown = !*shown;
        }
        resp
    })
    .inner
}

pub fn score_color(score: u8) -> Color32 {
    match score {
        0 | 1 => DANGER,
        2 => WARNING,
        3 => Color32::from_rgb(110, 185, 90),
        _ => SUCCESS,
    }
}

pub fn strength_meter(ui: &mut egui::Ui, password: &str) {
    if password.is_empty() {
        return;
    }
    let s = strength::assess(password, &[]);
    let color = score_color(s.score);
    ui.add(
        egui::ProgressBar::new((s.score as f32 + 1.0) / 5.0)
            .fill(color)
            .desired_height(6.0)
            .desired_width(ui.available_width()),
    );
    ui.label(RichText::new(format!("{} · offline crack time ≈ {}", strength::label(s.score), s.crack_time)).small());
    if let Some(w) = s.warning {
        ui.label(RichText::new(w).small().color(color));
    }
}

/// Small coloured pill, e.g. "strong" next to a password.
pub fn pill(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::new()
        .fill(color.gamma_multiply(0.2))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(8, 2))
        .show(ui, |ui| ui.label(RichText::new(text).small().color(color)));
}

pub fn error_label(ui: &mut egui::Ui, error: &Option<String>) {
    if let Some(e) = error {
        ui.colored_label(DANGER, e);
    }
}

pub fn status_bar(ctx: &egui::Context, shared: &mut Shared, unlocked: bool) {
    if shared.toast.as_ref().is_some_and(|t| Instant::now() >= t.until) {
        shared.toast = None;
    }
    egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
        ui.horizontal(|ui| {
            if unlocked {
                ui.label(RichText::new("🔓 Unlocked").small().color(SUCCESS));
                if let Some(left) = shared.auto_lock_remaining() {
                    let text = RichText::new(format!("locks in {}", mmss(left))).small();
                    ui.label(if left < Duration::from_secs(60) { text.color(WARNING) } else { text.weak() })
                        .on_hover_text("Auto-lock after inactivity (Settings)");
                }
            } else {
                ui.label(RichText::new("🔒 Locked").small());
            }
            if let Some(left) = shared.clipboard.remaining() {
                ui.separator();
                ui.label(
                    RichText::new(format!("📋 clipboard clears in {} s", left.as_secs() + 1)).small().color(WARNING),
                );
            }
            ui.separator();
            // Right side first, so the (possibly long) path gets whatever is left.
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(format!("v{}", seepass::VERSION)).small().weak());
                if let Some(t) = &shared.toast {
                    let text = RichText::new(&t.text).small();
                    ui.label(if t.error { text.color(DANGER) } else { text.strong() });
                    if let Some(rem) = t.until.checked_duration_since(Instant::now()) {
                        ctx.request_repaint_after(rem);
                    }
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    let path = shared.vault_path.display().to_string();
                    ui.add(egui::Label::new(RichText::new(&path).small().weak()).truncate()).on_hover_text(path);
                });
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
