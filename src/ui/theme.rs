//! The look shared with Fast Apps (`crates/common/src/theme.rs` there): the same colours, flat rounded boxes
//! without borders, Segoe UI with semibold titles, and a title bar in the colour of the window.

use std::sync::Arc;

use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, RichText, Stroke, TextStyle};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub dark: bool,
    /// Behind everything.
    pub background: Color32,
    /// Cards and the main panel.
    pub surface: Color32,
    /// Buttons, what the mouse is over, what is chosen.
    pub raised: Color32,
    pub line: Color32,
    pub text: Color32,
    pub dim: Color32,
    pub accent: Color32,
    /// Text and symbols on the accent colour.
    pub on_accent: Color32,
    pub good: Color32,
    pub warn: Color32,
    pub bad: Color32,
    pub heart: Color32,
}

const fn rgb(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

pub const DARK: Theme = Theme {
    dark: true,
    background: rgb(0x0a0c11),
    surface: rgb(0x13161d),
    raised: rgb(0x262b36),
    line: rgb(0x1f242e),
    text: rgb(0xf2f4f8),
    dim: rgb(0x959cab),
    accent: rgb(0x2d6fe8),
    on_accent: Color32::WHITE,
    good: rgb(0x3ecf8e),
    warn: rgb(0xf4b740),
    bad: rgb(0xff6b6b),
    heart: rgb(0xff5c7a),
};

pub const LIGHT: Theme = Theme {
    dark: false,
    background: rgb(0xf3f5f9),
    surface: Color32::WHITE,
    raised: rgb(0xe2e7f0),
    line: rgb(0xdce1ea),
    text: rgb(0x14171f),
    dim: rgb(0x586072),
    accent: rgb(0x2563d9),
    on_accent: Color32::WHITE,
    good: rgb(0x0f7f50),
    warn: rgb(0x8f5a00),
    bad: rgb(0xc42b2b),
    heart: rgb(0xe0345a),
};

impl Theme {
    pub fn of(dark: bool) -> Theme {
        if dark {
            DARK
        } else {
            LIGHT
        }
    }

    /// The fill of a chosen row.
    pub fn chosen(&self) -> Color32 {
        mix(self.surface, self.accent, if self.dark { 0.30 } else { 0.16 })
    }

    /// Ink for a choice that isn't chosen: quieter on a tool bar than on a raised box.
    pub fn dim_or_text(&self, behind: Color32) -> Color32 {
        if behind == self.raised {
            self.text
        } else {
            self.dim
        }
    }

    /// The fill of what the mouse is over, on `on`.
    pub fn hover(&self, on: Color32) -> Color32 {
        mix(on, self.raised, 0.6)
    }
}

pub fn mix(a: Color32, b: Color32, part: f32) -> Color32 {
    let c = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * part).round() as u8;
    Color32::from_rgb(c(a.r(), b.r()), c(a.g(), b.g()), c(a.b(), b.b()))
}

/// The theme in use.
pub fn theme(ui: &egui::Ui) -> Theme {
    Theme::of(ui.visuals().dark_mode)
}

pub fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

pub fn title(ui: &egui::Ui, text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).font(semibold(size)).color(theme(ui).text)
}

pub fn dim(ui: &egui::Ui, text: impl Into<String>) -> RichText {
    RichText::new(text).size(13.0).color(theme(ui).dim)
}

pub fn apply(ctx: &egui::Context, dark: bool) {
    // Without this, egui follows Windows by itself: a dark SeePass on a light Windows got egui's own light
    // look instead of this one.
    ctx.set_theme(if dark { egui::Theme::Dark } else { egui::Theme::Light });
    let t = Theme::of(dark);
    let mut v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = t.background;
    v.window_fill = t.surface;
    v.extreme_bg_color = t.background;
    v.faint_bg_color = t.surface;
    v.code_bg_color = t.raised;
    v.window_stroke = Stroke::NONE;
    for (w, fill, line, ink) in [
        (&mut v.widgets.noninteractive, t.surface, t.line, t.text),
        (&mut v.widgets.inactive, t.raised, t.line, t.text),
        (&mut v.widgets.hovered, t.raised, t.dim, t.text),
        (&mut v.widgets.active, t.raised, t.accent, t.text),
        (&mut v.widgets.open, t.raised, t.line, t.text),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = Stroke::new(1.0_f32, line);
        w.fg_stroke = Stroke::new(1.0_f32, ink);
        w.corner_radius = CornerRadius::same(9);
        w.expansion = 0.0;
    }
    v.selection.bg_fill = mix(t.surface, t.accent, 0.45);
    v.selection.stroke = Stroke::new(1.0_f32, t.accent);
    v.hyperlink_color = t.accent;
    v.text_cursor.stroke = Stroke::new(1.5_f32, t.text);
    v.window_shadow = egui::Shadow {
        offset: [0, 10],
        blur: 36,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 140 } else { 50 }),
    };
    v.window_corner_radius = CornerRadius::same(14);
    v.menu_corner_radius = CornerRadius::same(9);
    v.slider_trailing_fill = true;
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        // Text is something to press or to read; what can be selected says so itself.
        s.interaction.selectable_labels = false;
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.interact_size.y = 34.0;
        s.spacing.scroll = egui::style::ScrollStyle::floating();
        s.text_styles.insert(TextStyle::Body, regular(14.0));
        s.text_styles.insert(TextStyle::Button, regular(14.0));
        s.text_styles.insert(TextStyle::Heading, regular(20.0));
        s.text_styles.insert(TextStyle::Monospace, FontId::monospace(14.0));
        s.text_styles.insert(TextStyle::Small, regular(12.5));
    });
}

/// Segoe UI (and Cascadia Mono or Consolas for passwords) from the Windows fonts folder, before egui's own fonts.
/// Other systems keep egui's fonts. Nothing is downloaded.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let windir = std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into());
    let read = |file: &str| -> Option<Vec<u8>> {
        cfg!(windows).then(|| std::fs::read(std::path::Path::new(&windir).join("Fonts").join(file)).ok()).flatten()
    };
    let bold = FontFamily::Name("semibold".into());
    // The family must exist on every system.
    let fallback = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    fonts.families.insert(bold.clone(), fallback);
    for (family, name, files) in [
        (FontFamily::Proportional, "segoe-ui", &["segoeui.ttf"][..]),
        (bold, "segoe-ui-semibold", &["seguisb.ttf", "segoeuib.ttf"][..]),
        (FontFamily::Monospace, "mono", &["CascadiaMono.ttf", "consola.ttf"][..]),
    ] {
        if let Some(bytes) = files.iter().find_map(|f| read(f)) {
            fonts.font_data.insert(name.into(), Arc::new(egui::FontData::from_owned(bytes)));
            fonts.families.entry(family).or_default().insert(0, name.into());
        }
    }
    ctx.set_fonts(fonts);
}

/// The window's handle on Windows, to colour its title bar.
pub fn window_of(cc: &eframe::CreationContext<'_>) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match cc.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
        _ => None,
    }
}

/// Windows 11: the system's title bar in the colour of the window. Older versions ignore it.
#[cfg(windows)]
pub fn colour_title_bar(window: isize, dark: bool) {
    const USE_IMMERSIVE_DARK_MODE: u32 = 20;
    const CAPTION_COLOR: u32 = 35;
    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(hwnd: isize, attribute: u32, value: *const u32, size: u32) -> i32;
    }
    let b = Theme::of(dark).background;
    let caption = (b.b() as u32) << 16 | (b.g() as u32) << 8 | b.r() as u32;
    // SAFETY: both attributes take four bytes, which outlive the calls; a bad handle only gives an error.
    unsafe {
        DwmSetWindowAttribute(window, USE_IMMERSIVE_DARK_MODE, &u32::from(dark), 4);
        DwmSetWindowAttribute(window, CAPTION_COLOR, &caption, 4);
    }
}

#[cfg(not(windows))]
pub fn colour_title_bar(_window: isize, _dark: bool) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(a: Color32, b: Color32) -> f32 {
        let light = |c: Color32| {
            let [r, g, b, _] = egui::Rgba::from(c).to_array();
            0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
        };
        light(a).max(light(b)) / light(a).min(light(b))
    }

    /// The contrast WCAG asks for in normal text.
    #[test]
    fn readable() {
        for t in [DARK, LIGHT] {
            for behind in [t.background, t.surface, t.raised, t.chosen()] {
                assert!(contrast(t.text, behind) >= 7.0, "{t:?}");
                assert!(contrast(t.dim, behind) >= 4.4, "dim on {behind:?}: {}", contrast(t.dim, behind));
            }
            assert!(contrast(t.on_accent, t.accent) >= 4.5);
            for ink in [t.good, t.warn, t.bad] {
                assert!(contrast(ink, t.surface) >= 4.5, "{ink:?}");
                assert!(contrast(ink, t.background) >= 4.5, "{ink:?}");
            }
        }
    }
}
