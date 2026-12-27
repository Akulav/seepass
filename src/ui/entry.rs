//! One entry: looking at it, and editing it.

use eframe::egui::{self, vec2, CornerRadius, Key, Modifiers, Sense, UiBuilder, WidgetInfo, WidgetType};
use seepass::generator;
use seepass::strength;
use seepass::vault::Entry;
use zeroize::Zeroize;

use super::dialogs::Dialog;
use super::icons::Icon;
use super::theme::{dim, mix, semibold, theme, title};
use super::vault_view::{toggle_favorite, Nav, Page, Unlocked, OLD_PASSWORD_SECS};
use super::widgets::{self, Field, Kind};
use super::Shared;

pub struct Editor {
    draft: Entry,
    /// What the draft looked like when editing started, to detect unsaved changes.
    original: Entry,
    is_new: bool,
    show_password: bool,
    focused: bool,
    error: Option<String>,
}

impl Editor {
    pub fn new_entry() -> Self {
        let e = Entry::new();
        Self { original: e.clone(), draft: e, is_new: true, show_password: true, focused: false, error: None }
    }

    pub fn of(entry: Entry) -> Self {
        Self { original: entry.clone(), draft: entry, is_new: false, show_password: false, focused: true, error: None }
    }

    pub fn dirty(&self) -> bool {
        self.draft != self.original
    }

    pub fn set_password(&mut self, password: &str) {
        self.draft.password.zeroize();
        self.draft.password = password.to_owned();
        self.show_password = true;
    }

    /// The unsaved changes as an entry of their own.
    pub fn into_draft(self) -> Entry {
        let mut e = self.draft.clone();
        if !self.is_new {
            e.id = Entry::new().id.clone();
        }
        let name = e.title.trim();
        e.title = if name.is_empty() { "New entry (draft)".into() } else { format!("{name} (draft)") };
        e
    }
}

pub fn details(ui: &mut egui::Ui, u: &mut Unlocked, shared: &mut Shared, id: &str) {
    let Some(entry) = u.vault.get(id).cloned() else {
        u.apply(Nav::Select(None));
        return;
    };
    let t = theme(ui);
    let name = if entry.title.is_empty() { "(no title)" } else { &entry.title };
    egui::ScrollArea::vertical().id_salt(("details", id)).auto_shrink(false).show(ui, |ui| {
        ui.add_space(20.0);
        ui.horizontal(|ui| {
            let (tile, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
            widgets::paint_tile(ui.painter(), tile.center(), 44.0, name);
            let room = ui.available_width() - 3.0 * (widgets::CONTROL + 2.0) - 8.0;
            ui.vertical(|ui| {
                ui.set_width(room);
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.add(egui::Label::new(title(ui, name, 18.0)).truncate());
                ui.add(egui::Label::new(dim(ui, format!("Edited {}", widgets::ago(entry.updated)))).truncate());
            });
            ui.spacing_mut().item_spacing.x = 2.0;
            let (icon, tip, ink) = if entry.favorite {
                (Icon::StarFull, "Remove from favorites", t.warn)
            } else {
                (Icon::Star, "Add to favorites", t.text)
            };
            if widgets::icon_button(ui, icon, tip, ink).clicked() {
                toggle_favorite(u, shared, &entry);
            }
            if widgets::icon_button(ui, Icon::Edit, "Edit", t.text).clicked() {
                u.editor = Some(Editor::of(entry.clone()));
            }
            if widgets::icon_button(ui, Icon::Delete, "Delete", t.text).clicked() {
                u.dialog = Some(Dialog::ConfirmDelete { id: entry.id.clone(), title: entry.title.clone() });
            }
        });
        ui.add_space(10.0);

        let reused = u.vault.reuse_count(id);
        if reused > 0 {
            let others = if reused == 1 { "1 other entry".into() } else { format!("{reused} other entries") };
            widgets::warning(ui, &format!("Also used by {others}. If one of them leaks, all of them are open."));
        }
        if !entry.password.is_empty() && entry.password_age_secs() > OLD_PASSWORD_SECS {
            let age = widgets::human_age(entry.password_age_secs());
            widgets::warning(ui, &format!("This password was last changed {age}. Consider a new one."));
        }

        if !entry.username.is_empty() {
            let copy = Some((Icon::Copy, "Copy the user name"));
            if field_box(ui, "User name", &entry.username, false, copy, |_| {}) {
                shared.copy_secret("User name", &entry.username);
            }
        }
        if !entry.password.is_empty() {
            let revision = u.vault.revision();
            let known = u.strength.as_ref().filter(|(i, r, _)| i == id && *r == revision).map(|s| s.2);
            let score = known.unwrap_or_else(|| {
                let score = strength::assess(&entry.password, &[&entry.title, &entry.username]).score;
                u.strength = Some((id.to_owned(), revision, score));
                score
            });
            let dots = "•".repeat(12);
            let shown = if u.reveal { entry.password.as_str() } else { &dots };
            let caption = format!("Password  ·  {}", strength::label(score));
            let copy = Some((Icon::Copy, "Copy the password"));
            if field_box(ui, &caption, shown, true, copy, |ui| widgets::eye(ui, &mut u.reveal)) {
                shared.copy_secret("Password", &entry.password);
            }
        }
        if !entry.url.is_empty() {
            let address = entry.web_address();
            let open = address.as_ref().map(|_| (Icon::Open, "Open the website"));
            if field_box(ui, "Website", &entry.url, false, open, |_| {}) {
                if let Some(address) = address {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(address));
                }
            }
        }
        if !entry.notes.is_empty() {
            egui::Frame::new()
                .fill(t.background)
                .corner_radius(CornerRadius::same(10))
                .inner_margin(egui::Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 4.0;
                    widgets::caption(ui, "Notes");
                    ui.add(egui::Label::new(&entry.notes).wrap().selectable(true));
                });
        }
        if entry.username.is_empty() && entry.password.is_empty() && entry.url.is_empty() && entry.notes.is_empty() {
            ui.label(dim(ui, "Nothing in here yet. Press the pencil to fill it in."));
        }
        ui.add_space(4.0);
        let changed = widgets::human_age(entry.password_age_secs());
        let words = format!("Created {}  ·  password changed {changed}", widgets::ago(entry.created));
        ui.add(egui::Label::new(dim(ui, words).size(12.5)).wrap());
        ui.add_space(20.0);
    });
}

/// A field of an entry. Pressing it anywhere does what its symbol says; true when that happened.
fn field_box(
    ui: &mut egui::Ui,
    name: &str,
    value: &str,
    mono: bool,
    action: Option<(Icon, &str)>,
    more: impl FnOnce(&mut egui::Ui),
) -> bool {
    let t = theme(ui);
    let width = ui.available_width();
    let font = if mono { egui::FontId::monospace(14.0) } else { super::theme::regular(14.0) };
    let mut job = egui::text::LayoutJob::simple(value.to_owned(), font, t.text, width - 28.0 - 2.0 * widgets::CONTROL);
    job.wrap.break_anywhere = mono;
    let words = ui.painter().layout_job(job);
    let height = (words.size().y + 38.0).max(58.0);
    let sense = if action.is_some() { Sense::click() } else { Sense::hover() };
    let (area, r) = ui.allocate_exact_size(vec2(width, height), sense);
    let hot = action.is_some() && r.contains_pointer();
    let fill = if hot { mix(t.background, t.raised, 0.45) } else { t.background };
    ui.painter().rect_filled(area, CornerRadius::same(10), fill);
    let caption = ui.painter().layout_no_wrap(name.to_owned(), super::theme::regular(12.5), t.dim);
    let top = area.center().y - (caption.size().y + 3.0 + words.size().y) / 2.0;
    let below = top + caption.size().y + 3.0;
    ui.painter().galley(egui::pos2(area.left() + 14.0, top), caption, t.dim);
    ui.painter().galley(egui::pos2(area.left() + 14.0, below), words, t.text);
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, if mono { name } else { value }));

    let mut pressed = r.clicked();
    let place = egui::Rect::from_min_max(egui::pos2(area.right() - 84.0, area.top()), area.max - vec2(8.0, 0.0));
    let layout = egui::Layout::right_to_left(egui::Align::Center);
    let mut child = ui.new_child(UiBuilder::new().max_rect(place).layout(layout));
    child.spacing_mut().item_spacing.x = 2.0;
    if let Some((icon, tip)) = action {
        pressed |= widgets::icon_button(&mut child, icon, tip, if hot { t.text } else { t.dim }).clicked();
    }
    more(&mut child);
    if action.is_some() {
        r.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    pressed
}

/// Ctrl+S and Esc. Read before the fields are drawn, and not while a dialog is open: the same Esc would close the
/// "Discard changes?" that it has just opened.
pub fn editor_shortcuts(ctx: &egui::Context, u: &mut Unlocked, shared: &mut Shared) {
    let (save_key, cancel_key) =
        ctx.input_mut(|i| (i.consume_key(Modifiers::COMMAND, Key::S), i.consume_key(Modifiers::NONE, Key::Escape)));
    if save_key {
        save(u, shared);
    } else if cancel_key {
        cancel(u);
    }
}

fn save(u: &mut Unlocked, shared: &mut Shared) {
    let Some(ed) = u.editor.as_mut() else { return };
    if ed.draft.title.trim().is_empty() {
        ed.error = Some("Give the entry a title.".into());
        return;
    }
    let entry = ed.draft.clone();
    let id = entry.id.clone();
    match u.vault.upsert(entry) {
        Ok(()) => {
            shared.toast("Saved");
            u.show_entry(id);
        }
        Err(e) => ed.error = Some(format!("Could not save: {e}")),
    }
}

fn cancel(u: &mut Unlocked) {
    let Some(ed) = &u.editor else { return };
    let back = (!ed.is_new).then(|| ed.draft.id.clone());
    u.request(Nav::Select(back));
}

pub fn editor(ui: &mut egui::Ui, u: &mut Unlocked, shared: &mut Shared) {
    let reuse = u.editor.as_ref().map_or(0, |ed| u.vault.count_with_password(&ed.draft.password, &ed.draft.id));
    let Some(ed) = u.editor.as_mut() else { return };
    let t = theme(ui);
    let (mut do_save, mut do_cancel, mut to_generator) = (false, false, false);

    // Always in view, however long the form is.
    ui.add_space(20.0);
    ui.horizontal(|ui| {
        let room = ui.available_width() - 2.0 * 76.0 - 16.0;
        ui.vertical(|ui| {
            ui.set_width(room);
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.add(egui::Label::new(title(ui, if ed.is_new { "New entry" } else { "Edit entry" }, 18.0)).truncate());
            let (words, ink) = if ed.dirty() { ("Not saved yet", t.warn) } else { ("No changes", t.dim) };
            ui.add(egui::Label::new(egui::RichText::new(words).size(13.0).color(ink)).truncate());
        });
        do_cancel = widgets::button(ui, None, "Cancel", Kind::Plain, 76.0).on_hover_text("Esc").clicked();
        do_save = widgets::button(ui, None, "Save", Kind::Accent, 76.0).on_hover_text("Ctrl+S").clicked();
    });
    widgets::error(ui, &ed.error);
    ui.add_space(8.0);

    egui::ScrollArea::vertical().id_salt(("editor", &ed.draft.id)).auto_shrink(false).show(ui, |ui| {
        // Room for the ring around a field and for the scroll bar.
        ui.set_max_width(ui.available_width() - 6.0);
        ui.spacing_mut().item_spacing.y = 5.0;
        let width = ui.available_width();
        let gap = 9.0;
        // The entry is part of a field's name, so that undo can't bring in text of another entry.
        let id = ed.draft.id.clone();

        widgets::caption(ui, "Title");
        let r = Field::new(ui, ("title", &id), "GitHub").show(ui, &mut ed.draft.title, width);
        if !std::mem::replace(&mut ed.focused, true) {
            r.request_focus();
        }
        ui.add_space(gap);

        widgets::caption(ui, "User name");
        Field::new(ui, ("user", &id), "Name or e-mail").show(ui, &mut ed.draft.username, width);
        ui.add_space(gap);

        widgets::caption(ui, "Password");
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let mut field = Field::new(ui, ("password", &id), "");
            field.hidden = Some(!ed.show_password);
            field.mono = true;
            field.show(ui, &mut ed.draft.password, width - 2.0 * (widgets::CONTROL + 2.0));
            widgets::eye(ui, &mut ed.show_password);
            if widgets::icon_button(ui, Icon::Dice, "Fill in a new password", t.dim).clicked() {
                match generator::generate(&u.generator.opts) {
                    Some(new) => ed.set_password(&new),
                    None => to_generator = true,
                }
            }
        });
        widgets::strength_meter(ui, &ed.draft.password);
        if reuse > 0 {
            let others = if reuse == 1 { "1 other entry".into() } else { format!("{reuse} other entries") };
            let words = format!("Already used by {others}");
            ui.label(egui::RichText::new(words).font(semibold(12.5)).color(t.warn));
        }
        ui.add_space(gap);

        widgets::caption(ui, "Website");
        Field::new(ui, ("url", &id), "example.com").show(ui, &mut ed.draft.url, width);
        ui.add_space(gap);

        widgets::caption(ui, "Notes");
        let mut notes = Field::new(ui, ("notes", &id), "");
        notes.rows = 5;
        notes.show(ui, &mut ed.draft.notes, width);
        ui.add_space(20.0);
    });

    if do_save {
        save(u, shared);
    } else if do_cancel {
        cancel(u);
    } else if to_generator {
        shared.error("Choose at least one kind of character first");
        u.page = Page::Generator;
    }
}
