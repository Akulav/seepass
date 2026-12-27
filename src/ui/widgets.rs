//! The pieces every screen is made of, after `crates/common/src/page.rs` of Fast Apps: flat rounded boxes, cards
//! with a title, an explanation and a control, side bar rows and line symbols.

use eframe::egui::text::LayoutJob;
use eframe::egui::text_edit::TextEditState;
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CornerRadius, FontId, Galley, Id, Rect, Response, Sense, Stroke, StrokeKind,
    TextEdit, Ui, UiBuilder, WidgetInfo, WidgetType,
};
use std::sync::Arc;

use seepass::strength;

use super::icons::{self, Icon};
use super::theme::{dim, regular, semibold, theme, Theme};

/// Height of buttons and fields.
pub const CONTROL: f32 = 34.0;
/// Corners of buttons and fields, and of cards.
const R_CONTROL: u8 = 9;
pub const R_CARD: u8 = 12;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The one main action.
    Accent,
    Plain,
    Danger,
}

fn round_box(ui: &Ui, area: Rect, radius: u8, fill: Color32) {
    ui.painter().rect_filled(area, CornerRadius::same(radius), fill);
}

fn outline(ui: &Ui, area: Rect, radius: u8, line: Color32) {
    let stroke = Stroke::new(1.0_f32, line);
    ui.painter().rect_stroke(area, CornerRadius::same(radius), stroke, StrokeKind::Inside);
}

/// Shows where the keyboard is.
fn ring(ui: &Ui, r: &Response, radius: u8) {
    if r.has_focus() {
        outline(ui, r.rect.expand(2.0), radius + 2, theme(ui).dim);
    }
}

/// One line of text, cut with "…" where it doesn't fit.
fn one_line(ui: &Ui, text: &str, font: FontId, ink: Color32, width: f32) -> Arc<Galley> {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font, ink);
    job.wrap.max_width = width.max(0.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    ui.painter().layout_job(job)
}

/// A line of text inside `area`, in the middle of its height.
fn line_in(ui: &Ui, text: &str, font: FontId, ink: Color32, area: Rect, align: egui::Align) -> f32 {
    let g = one_line(ui, text, font, ink, area.width());
    let width = g.size().x;
    let x = match align {
        egui::Align::Min => area.left(),
        egui::Align::Center => area.center().x - width / 2.0,
        egui::Align::Max => area.right() - width,
    };
    ui.painter().galley(pos2(x, area.center().y - g.size().y / 2.0), g, ink);
    width
}

fn pressable(r: Response) -> Response {
    if r.enabled() {
        r.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        r
    }
}

/// A button; `width` 0 fits the text.
pub fn button(ui: &mut Ui, icon: Option<Icon>, text: &str, kind: Kind, width: f32) -> Response {
    let t = theme(ui);
    let ink = match kind {
        Kind::Accent => t.on_accent,
        Kind::Plain => t.text,
        Kind::Danger => t.bad,
    };
    let words = one_line(ui, text, semibold(13.0), ink, f32::INFINITY);
    let room = if icon.is_some() { 22.0 } else { 0.0 };
    let content = words.size().x + room;
    let width = if width > 0.0 { width } else { content + if icon.is_some() { 28.0 } else { 36.0 } };
    let (area, r) = ui.allocate_exact_size(vec2(width, CONTROL), Sense::click());
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), text));
    let fill = if kind == Kind::Accent { t.accent } else { t.raised };
    let hot = r.hovered() && ui.is_enabled();
    round_box(ui, area, R_CONTROL + 1, if hot { super::theme::mix(fill, t.text, 0.10) } else { fill });
    ring(ui, &r, R_CONTROL + 1);
    let left = area.center().x - content / 2.0;
    if let Some(icon) = icon {
        let at = Rect::from_center_size(pos2(left + 7.0, area.center().y), vec2(15.0, 15.0));
        icons::paint(ui.painter(), icon, at, 15.0, ink);
    }
    ui.painter().galley(pos2(left + room, area.center().y - words.size().y / 2.0), words, ink);
    pressable(r)
}

/// A symbol without a box until the mouse is over it. `name` is also its tooltip.
pub fn icon_button(ui: &mut Ui, icon: Icon, name: &str, ink: Color32) -> Response {
    let (area, r) = ui.allocate_exact_size(vec2(CONTROL, CONTROL), Sense::click());
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), name));
    let t = theme(ui);
    if r.hovered() {
        round_box(ui, area, R_CONTROL, t.raised);
    }
    ring(ui, &r, R_CONTROL);
    icons::paint(ui.painter(), icon, area, 17.0, ink);
    pressable(r).on_hover_text(name)
}

/// A few choices next to each other, the chosen one filled. True when it was changed.
pub fn choice(ui: &mut Ui, names: &[&str], chosen: &mut usize, each: f32) -> bool {
    let t = theme(ui);
    choice_in(ui, names, chosen, each, (t.raised, t.accent, t.on_accent))
}

/// The same without the accent colour, for a tool bar that has a main button.
pub fn quiet_choice(ui: &mut Ui, names: &[&str], chosen: &mut usize, each: f32) -> bool {
    let t = theme(ui);
    choice_in(ui, names, chosen, each, (t.surface, t.raised, t.text))
}

fn choice_in(
    ui: &mut Ui,
    names: &[&str],
    chosen: &mut usize,
    each: f32,
    (track, fill, on_fill): (Color32, Color32, Color32),
) -> bool {
    let t = theme(ui);
    let (whole, _) = ui.allocate_exact_size(vec2(each * names.len() as f32, CONTROL), Sense::hover());
    round_box(ui, whole, R_CONTROL + 1, track);
    let mut changed = false;
    for (i, name) in names.iter().enumerate() {
        let area = Rect::from_min_size(whole.min + vec2(each * i as f32, 0.0), vec2(each, CONTROL));
        let r = ui.interact(area, ui.id().with(("choice", names[0], i)), Sense::click());
        let on = *chosen == i;
        r.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, on, *name));
        if on {
            round_box(ui, area, R_CONTROL + 1, fill);
        }
        ring(ui, &r, R_CONTROL + 1);
        let ink = if on { on_fill } else { t.dim_or_text(track) };
        line_in(ui, name, semibold(13.0), ink, area, egui::Align::Center);
        if pressable(r).clicked() && !on {
            *chosen = i;
            changed = true;
        }
    }
    changed
}

fn card_box(ui: &mut Ui, title: &str, detail: &str, room: f32, sense: Sense) -> (Rect, Response) {
    let t = theme(ui);
    let width = ui.available_width();
    let inner = (width - 32.0 - room).max(80.0);
    let name = ui.painter().layout(title.to_owned(), semibold(14.0), t.text, inner);
    let what = ui.painter().layout(detail.to_owned(), regular(13.0), t.dim, inner);
    let text = name.size().y + if detail.is_empty() { 0.0 } else { 3.0 + what.size().y };
    let (area, r) = ui.allocate_exact_size(vec2(width, (text + 26.0).max(60.0)), sense);
    let hot = sense.senses_click() && r.hovered();
    round_box(ui, area, R_CARD, if hot { super::theme::mix(t.surface, t.raised, 0.35) } else { t.surface });
    let top = area.center().y - text / 2.0;
    let below = top + name.size().y + 3.0;
    ui.painter().galley(pos2(area.left() + 16.0, top), name, t.text);
    if !detail.is_empty() {
        ui.painter().galley(pos2(area.left() + 16.0, below), what, t.dim);
    }
    (area, r)
}

/// A card with a title and an explanation, and a control in the `room` on its right.
pub fn card(ui: &mut Ui, title: &str, detail: &str, room: f32, control: impl FnOnce(&mut Ui)) {
    let (area, r) = card_box(ui, title, detail, room, Sense::hover());
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, format!("{title}. {detail}")));
    let place = Rect::from_min_max(pos2(area.right() - 16.0 - room, area.top()), area.max - vec2(16.0, 0.0));
    let layout = egui::Layout::right_to_left(egui::Align::Center);
    control(&mut ui.new_child(UiBuilder::new().max_rect(place).layout(layout)));
}

/// A card with a switch. The whole card can be pressed. True when it was switched.
pub fn switch_card(ui: &mut Ui, title: &str, detail: &str, on: &mut bool) -> bool {
    let (card, r) = card_box(ui, title, detail, 60.0, Sense::click());
    if r.clicked() {
        *on = !*on;
    }
    r.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, *on, title));
    let t = theme(ui);
    let area = Rect::from_center_size(pos2(card.right() - 38.0, card.center().y), vec2(44.0, 24.0));
    let part = ui.ctx().animate_bool_responsive(r.id, *on);
    round_box(ui, area, 12, super::theme::mix(t.raised, t.accent, part));
    let x = egui::lerp(area.left() + 12.0..=area.right() - 12.0, part);
    ui.painter().circle_filled(pos2(x, area.center().y), 8.0, if *on { t.on_accent } else { t.dim });
    ring(ui, &r, R_CARD);
    pressable(r).clicked()
}

/// − value + : goes through `steps`; a value in between is kept until it is changed.
pub fn stepper(ui: &mut Ui, name: &str, value: &mut u64, steps: &[u64], show: impl Fn(u64) -> String) -> bool {
    let t = theme(ui);
    // "Never" is 0, and comes after the longest time.
    let rank = |v: u64| if v == 0 { u64::MAX } else { v };
    let up = steps.iter().copied().filter(|s| rank(*s) > rank(*value)).min_by_key(|s| rank(*s));
    let down = steps.iter().copied().filter(|s| rank(*s) < rank(*value)).max_by_key(|s| rank(*s));
    let before = *value;
    let (area, r) = ui.allocate_exact_size(vec2(168.0, CONTROL), Sense::hover());
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, format!("{name}: {}", show(before))));
    round_box(ui, area, R_CONTROL + 1, t.raised);
    for (left, sign, next, word) in [(area.left(), "−", down, "Shorter"), (area.right() - CONTROL, "+", up, "Longer")]
    {
        let b = Rect::from_min_size(pos2(left, area.top()), vec2(CONTROL, CONTROL));
        let r = ui.interact(b, ui.id().with((name, sign)), Sense::click());
        r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, next.is_some(), format!("{word}: {name}")));
        if r.hovered() && next.is_some() {
            round_box(ui, b, R_CONTROL + 1, super::theme::mix(t.raised, t.text, 0.10));
        }
        ring(ui, &r, R_CONTROL + 1);
        let ink = if next.is_some() { t.text } else { super::theme::mix(t.raised, t.dim, 0.4) };
        ui.painter().text(b.center(), Align2::CENTER_CENTER, sign, semibold(16.0), ink);
        if let (true, Some(next)) = (r.clicked(), next) {
            *value = next;
        }
    }
    line_in(ui, &show(*value), semibold(13.0), t.text, area.shrink2(vec2(CONTROL, 0.0)), egui::Align::Center);
    *value != before
}

/// A line of the side bar: a symbol, a name, and a number or time on the right.
pub fn side_item(ui: &mut Ui, icon: Icon, name: &str, note: &str, open: bool) -> Response {
    let t = theme(ui);
    let (area, r) = ui.allocate_exact_size(vec2(ui.available_width(), CONTROL), Sense::click());
    r.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, open, name));
    if open {
        round_box(ui, area, R_CONTROL, t.raised);
    } else if r.hovered() {
        round_box(ui, area, R_CONTROL, super::theme::mix(t.background, t.raised, 0.5));
    }
    ring(ui, &r, R_CONTROL);
    let ink = if open { t.text } else { t.dim };
    let symbol = Rect::from_min_size(area.min + vec2(4.0, 0.0), vec2(32.0, CONTROL));
    icons::paint(ui.painter(), icon, symbol, 17.0, if open { t.accent } else { ink });
    let right = Rect::from_min_max(pos2(area.right() - 60.0, area.top()), area.max - vec2(12.0, 0.0));
    let used = line_in(ui, note, regular(12.5), t.dim, right, egui::Align::Max);
    let words =
        Rect::from_min_max(pos2(area.left() + 42.0, area.top()), pos2(right.right() - used - 6.0, area.bottom()));
    line_in(ui, name, if open { semibold(14.0) } else { regular(14.0) }, ink, words, egui::Align::Min);
    pressable(r)
}

/// Colours for the letter tiles, picked by the entry's title. White is readable on all of them.
const TILES: [u32; 8] = [0x6d5ce0, 0xb8488a, 0xbf5440, 0x2d6fe8, 0x137aa8, 0x1f7f70, 0x3b7f47, 0x9c6410];

pub fn paint_tile(painter: &egui::Painter, center: egui::Pos2, size: f32, title: &str) {
    let h = title.to_lowercase().bytes().fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
    let c = TILES[h as usize % TILES.len()];
    let fill = Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8);
    let area = Rect::from_center_size(center, vec2(size, size));
    painter.rect_filled(area, CornerRadius::same((size * 0.25).round() as u8), fill);
    let letter: String = title.trim().chars().next().map_or("?".into(), |c| c.to_uppercase().collect());
    painter.text(center, Align2::CENTER_CENTER, letter, semibold(size * 0.47), Color32::WHITE);
}

pub const ROW: f32 = 50.0;

/// One entry in the list, at `area`.
pub fn entry_row(
    ui: &Ui,
    area: Rect,
    id: &str,
    title: &str,
    user: &str,
    marks: (bool, bool),
    chosen: bool,
) -> Response {
    let t = theme(ui);
    let r = ui.interact(area, Id::new(("row", id)), Sense::click());
    r.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, chosen, title));
    let inner = area.shrink2(vec2(0.0, 1.0));
    if chosen {
        round_box(ui, inner, 8, t.chosen());
    } else if r.hovered() {
        round_box(ui, inner, 8, t.hover(t.surface));
    }
    ring(ui, &r, 8);
    paint_tile(ui.painter(), pos2(inner.left() + 26.0, inner.center().y), 32.0, title);
    let (favorite, attention) = marks;
    let mut right = inner.right() - 10.0;
    for (on, icon, ink) in [(favorite, Icon::StarFull, t.warn), (attention, Icon::Warning, t.warn)] {
        if on {
            let at = Rect::from_center_size(pos2(right - 7.0, inner.center().y), vec2(14.0, 14.0));
            icons::paint(ui.painter(), icon, at, 14.0, ink);
            right -= 20.0;
        }
    }
    let words = Rect::from_min_max(pos2(inner.left() + 52.0, inner.top()), pos2(right - 4.0, inner.bottom()));
    if user.is_empty() {
        line_in(ui, title, regular(14.0), t.text, words, egui::Align::Min);
    } else {
        let (top, bottom) = words.split_top_bottom_at_fraction(0.5);
        line_in(ui, title, regular(14.0), t.text, top.translate(vec2(0.0, 3.0)), egui::Align::Min);
        let ink = if chosen { super::theme::mix(t.dim, t.text, 0.35) } else { t.dim };
        line_in(ui, user, regular(12.5), ink, bottom.translate(vec2(0.0, -3.0)), egui::Align::Min);
    }
    pressable(r)
}

/// What a text field is made of.
pub struct Field<'a> {
    pub id: Id,
    pub hint: &'a str,
    pub icon: Option<Icon>,
    /// Shown as dots; such a field also keeps no undo history.
    pub hidden: Option<bool>,
    pub mono: bool,
    pub rows: usize,
    pub fill: Color32,
}

impl<'a> Field<'a> {
    pub fn new(ui: &Ui, id: impl std::hash::Hash, hint: &'a str) -> Self {
        Self { id: Id::new(id), hint, icon: None, hidden: None, mono: false, rows: 1, fill: theme(ui).background }
    }

    pub fn show(self, ui: &mut Ui, text: &mut String, width: f32) -> Response {
        let t = theme(ui);
        let height = if self.rows > 1 { 18.0 * self.rows as f32 + 20.0 } else { CONTROL + 2.0 };
        let (area, back) = ui.allocate_exact_size(vec2(width, height), Sense::click());
        round_box(ui, area, R_CONTROL, self.fill);
        let mut inner = area.shrink2(vec2(12.0, if self.rows > 1 { 9.0 } else { 0.0 }));
        if let Some(icon) = self.icon {
            let at = Rect::from_min_size(area.min + vec2(6.0, 0.0), vec2(26.0, height));
            icons::paint(ui.painter(), icon, at, 15.0, t.dim);
            inner.min.x += 24.0;
        }
        let mut child = ui.new_child(UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)));
        let font = if self.mono { FontId::monospace(14.0) } else { regular(14.0) };
        let hint = egui::RichText::new(self.hint).font(regular(14.0)).color(t.dim);
        let edit = if self.rows > 1 { TextEdit::multiline(text) } else { TextEdit::singleline(text) };
        let edit = edit
            .id(self.id)
            .font(font)
            .hint_text(hint)
            .password(self.hidden == Some(true))
            .frame(false)
            .margin(egui::Margin::ZERO)
            .vertical_align(if self.rows > 1 { egui::Align::Min } else { egui::Align::Center })
            .desired_width(inner.width());
        let r = if self.rows > 1 {
            egui::ScrollArea::vertical()
                .id_salt(self.id)
                .max_height(inner.height())
                .auto_shrink(false)
                .show(&mut child, |ui| ui.add(edit.desired_rows(self.rows)))
                .inner
        } else {
            child.add_sized(inner.size(), edit)
        };
        if self.hidden.is_some() {
            forget_history(ui.ctx(), r.id);
        }
        if back.clicked() {
            r.request_focus();
        }
        outline(ui, area, R_CONTROL, if r.has_focus() { t.accent } else { t.line });
        r
    }
}

/// egui keeps earlier texts of a field for Ctrl+Z. For a password that means it could be brought back after the
/// field was emptied, even on the lock screen, so those fields have no history.
fn forget_history(ctx: &egui::Context, id: Id) {
    if let Some(mut state) = TextEditState::load(ctx, id) {
        state.clear_undoer();
        state.store(ctx, id);
    }
}

/// A password field with a button to show it.
pub fn secret_field(
    ui: &mut Ui,
    id: impl std::hash::Hash,
    text: &mut String,
    shown: &mut bool,
    hint: &str,
) -> Response {
    let mut field = Field::new(ui, id, hint);
    field.hidden = Some(!*shown);
    field.mono = *shown;
    let width = ui.available_width();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let r = field.show(ui, text, width - CONTROL - 4.0);
        eye(ui, shown);
        r
    })
    .inner
}

pub fn eye(ui: &mut Ui, shown: &mut bool) {
    let ink = theme(ui).dim;
    let (icon, name) = if *shown { (Icon::EyeOff, "Hide") } else { (Icon::Eye, "Show") };
    if icon_button(ui, icon, name, ink).clicked() {
        *shown = !*shown;
    }
}

pub fn score_ink(t: &Theme, score: u8) -> Color32 {
    match score {
        0 | 1 => t.bad,
        2 => t.warn,
        _ => t.good,
    }
}

/// A thin bar, filled up to `part` (0 to 1).
pub fn bar(ui: &mut Ui, part: f32, ink: Color32) {
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 4.0), Sense::hover());
    round_box(ui, area, 2, theme(ui).raised);
    let filled = Rect::from_min_size(area.min, vec2(area.width() * part.clamp(0.0, 1.0), area.height()));
    round_box(ui, filled, 2, ink);
}

/// How strong a password is: a bar and the verdict.
pub fn strength_meter(ui: &mut Ui, password: &str) {
    if password.is_empty() {
        return;
    }
    let s = strength::assess(password, &[]);
    let t = theme(ui);
    let ink = score_ink(&t, s.score);
    bar(ui, (s.score as f32 + 1.0) / 5.0, ink);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(egui::RichText::new(sentence(strength::label(s.score))).font(semibold(12.5)).color(ink));
        ui.label(dim(ui, format!("Cracking it offline takes {}", s.crack_time)).size(12.5));
    });
    if let Some(w) = s.warning {
        ui.label(dim(ui, w).size(12.5));
    }
}

/// With a capital letter.
pub fn sentence(text: &str) -> String {
    let mut c = text.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

pub fn error(ui: &mut Ui, error: &Option<String>) {
    if let Some(e) = error {
        ui.label(egui::RichText::new(sentence(e)).size(13.0).color(theme(ui).bad));
    }
}

/// A full-width hint with a warning symbol.
pub fn warning(ui: &mut Ui, text: &str) {
    let t = theme(ui);
    let width = ui.available_width();
    let words = ui.painter().layout(text.to_owned(), regular(13.0), t.text, width - 52.0);
    let (area, r) = ui.allocate_exact_size(vec2(width, words.size().y + 20.0), Sense::hover());
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, text));
    round_box(ui, area, R_CONTROL, super::theme::mix(t.surface, t.warn, 0.13));
    let at = Rect::from_center_size(pos2(area.left() + 22.0, area.center().y), vec2(16.0, 16.0));
    icons::paint(ui.painter(), Icon::Warning, at, 16.0, t.warn);
    ui.painter().galley(pos2(area.left() + 42.0, area.top() + 10.0), words, t.text);
}

/// The small name above a field.
pub fn caption(ui: &mut Ui, text: &str) {
    ui.label(dim(ui, text).size(12.5));
}

/// A page next to the side bar: a title, and cards below it.
pub fn page(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    egui::ScrollArea::vertical().id_salt(title).auto_shrink(false).show(ui, |ui| {
        ui.set_max_width(ui.available_width().min(660.0) - 10.0);
        ui.add_space(10.0);
        ui.label(super::theme::title(ui, title, 20.0));
        ui.add_space(6.0);
        add(ui);
        ui.add_space(20.0);
    });
}

/// "Made by Akulav" and a red heart.
pub fn signature(ui: &mut Ui, size: f32) {
    let t = theme(ui);
    let mut job = LayoutJob::default();
    let part = |font, color| egui::TextFormat { font_id: font, color, ..Default::default() };
    job.append("Made by Akulav", 0.0, part(semibold(size), t.text));
    job.append("♥", size * 0.4, part(semibold(size), t.heart));
    ui.label(job);
}

/// A line at the bottom of the window that goes away by itself. True when its button was pressed.
pub fn notice(ctx: &egui::Context, id: &str, text: &str, bad: bool, press: Option<&str>, up: f32) -> bool {
    let t = Theme::of(ctx.style().visuals.dark_mode);
    let mut pressed = false;
    egui::Area::new(Id::new(id))
        .order(egui::Order::Tooltip)
        .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -24.0 - up))
        .interactable(press.is_some())
        .show(ctx, |ui| {
            let ink = Color32::WHITE;
            let most = ctx.screen_rect().width() - 100.0;
            let words = one_line(ui, text, semibold(13.0), ink, most);
            let action = press.map(|p| one_line(ui, p, semibold(13.0), t.accent, 200.0));
            let more = action.as_ref().map_or(0.0, |a| a.size().x + 40.0);
            let size = vec2((words.size().x + 40.0 + more).max(280.0), 38.0);
            let (area, r) = ui.allocate_exact_size(size, Sense::hover());
            r.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, text));
            round_box(ui, area, 19, if bad { super::theme::LIGHT.bad } else { t.accent });
            let free = area.width() - more;
            let at = pos2(area.left() + (free - words.size().x) / 2.0, area.center().y - words.size().y / 2.0);
            ui.painter().galley(at, words, ink);
            if let (Some(name), Some(a)) = (press, action) {
                let b = Rect::from_min_max(
                    pos2(area.right() - a.size().x - 32.0, area.top() + 5.0),
                    area.max - vec2(5.0, 5.0),
                );
                let r = ui.interact(b, Id::new((id, "press")), Sense::click());
                r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, name));
                round_box(ui, b, 14, ink);
                ui.painter().galley(b.center() - a.size() / 2.0, a, t.accent);
                pressed = pressable(r).clicked();
            }
        });
    pressed
}

/// Upload the app icon once so screens can draw it.
pub fn load_logo(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../../assets/seepass-256.png")).ok()?;
    let image = egui::ColorImage::from_rgba_unmultiplied([icon.width as usize, icon.height as usize], &icon.rgba);
    let smooth =
        egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR };
    Some(ctx.load_texture("seepass-logo", image, smooth))
}

/// The app icon at `size` points, or nothing if it failed to load.
pub fn logo(ui: &mut Ui, logo: &Option<egui::TextureHandle>, size: f32) {
    if let Some(tex) = logo {
        ui.add(egui::Image::new((tex.id(), vec2(size, size))));
    }
}

/// "3 days ago" for a unix time.
pub fn ago(unix: u64) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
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
