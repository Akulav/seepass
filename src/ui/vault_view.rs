//! The unlocked vault: entry list, details, editor and generator.

use std::time::{Duration, Instant};

use eframe::egui::{self, Key, Modifiers, RichText};
use seepass::generator::{self, GeneratorOptions};
use seepass::strength;
use seepass::vault::{Entry, Vault};
use zeroize::Zeroizing;

use super::dialogs::{self, Dialog};
use super::widgets::{self, WARNING};
use super::{Next, Shared};

/// Passwords older than this get a gentle "consider changing" note.
const OLD_PASSWORD_SECS: u64 = 365 * 86_400;
const UNDO_WINDOW: Duration = Duration::from_secs(10);

pub struct Unlocked {
    pub vault: Vault,
    search: String,
    sort: Sort,
    selected: Option<String>,
    editor: Option<Editor>,
    reveal: bool,
    generator: Generator,
    pub settings_open: bool,
    pub settings_tab: usize,
    pub dialog: Option<Dialog>,
    /// Last deleted entry, offered for undo for a few seconds.
    pub undo: Option<(Entry, Instant)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sort {
    Name,
    Recent,
}

/// Where the user wants to go next; held back while unsaved edits are pending.
#[derive(Clone, PartialEq, Eq)]
pub enum Nav {
    Select(Option<String>),
    New,
}

struct Editor {
    draft: Entry,
    /// What the draft looked like when editing started, to detect unsaved changes.
    original: Entry,
    is_new: bool,
    show_password: bool,
    error: Option<String>,
}

impl Editor {
    fn dirty(&self) -> bool {
        self.draft != self.original
    }
}

struct Generator {
    open: bool,
    opts: GeneratorOptions,
    output: Zeroizing<String>,
}

impl Unlocked {
    pub fn new(vault: Vault) -> Self {
        let opts = GeneratorOptions::default();
        Self {
            vault,
            search: String::new(),
            sort: Sort::Name,
            selected: None,
            editor: None,
            reveal: false,
            generator: Generator { open: false, opts, output: generator::generate(&opts).unwrap_or_default() },
            settings_open: false,
            settings_tab: 0,
            dialog: None,
            undo: None,
        }
    }

    /// Navigate, or ask first if the editor has unsaved changes.
    pub fn request(&mut self, nav: Nav) {
        if self.editor.as_ref().is_some_and(Editor::dirty) {
            self.dialog = Some(Dialog::DiscardChanges(nav));
        } else {
            self.apply(nav);
        }
    }

    pub fn apply(&mut self, nav: Nav) {
        self.reveal = false;
        self.editor = None;
        self.settings_open = false;
        match nav {
            Nav::Select(id) => self.selected = id,
            Nav::New => {
                self.selected = None;
                let e = Entry::new();
                self.editor =
                    Some(Editor { original: e.clone(), draft: e, is_new: true, show_password: true, error: None });
            }
        }
    }

    fn start_edit(&mut self, entry: Entry) {
        self.editor =
            Some(Editor { original: entry.clone(), draft: entry, is_new: false, show_password: false, error: None });
    }

    /// Ids of the entries currently shown in the list, in display order.
    fn visible_ids(&self) -> Vec<String> {
        let mut items: Vec<&Entry> = self.vault.entries().iter().filter(|e| e.matches(&self.search)).collect();
        match self.sort {
            Sort::Name => items.sort_by_cached_key(|e| (!e.favorite, e.title.to_lowercase())),
            Sort::Recent => items.sort_by_key(|e| (!e.favorite, std::cmp::Reverse(e.updated))),
        }
        items.into_iter().map(|e| e.id.clone()).collect()
    }
}

pub fn show(ctx: &egui::Context, u: &mut Unlocked, shared: &mut Shared) -> Option<Next> {
    let mut next = None;
    let typing = ctx.memory(|m| m.focused().is_some());
    let modal_open = u.dialog.is_some();

    // Global shortcuts.
    let (lock_key, find_key, new_key) = ctx.input_mut(|i| {
        (
            i.consume_key(Modifiers::COMMAND, Key::L),
            i.consume_key(Modifiers::COMMAND, Key::F),
            i.consume_key(Modifiers::COMMAND, Key::N),
        )
    });
    if lock_key {
        return Some(Next::Locked);
    }
    if new_key && !modal_open {
        u.request(Nav::New);
    }
    if !typing && !modal_open && u.editor.is_none() {
        list_shortcuts(ctx, u, shared);
    }
    if u.undo.as_ref().is_some_and(|(_, at)| at.elapsed() >= UNDO_WINDOW) {
        u.undo = None;
    }

    egui::TopBottomPanel::top("toolbar").frame(toolbar_frame(ctx)).show_separator_line(false).show(ctx, |ui| {
        let row = ui.available_rect_before_wrap();
        let mut brand_right = row.left();
        let mut tools_left = row.right();
        ui.horizontal(|ui| {
            ui.set_min_height(widgets::CONTROL_H);
            widgets::logo(ui, &shared.logo, 24.0);
            brand_right =
                ui.label(RichText::new("SeePass").size(16.0).strong().color(widgets::pal(ui).text)).rect.right();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(widgets::primary_button("➕ New")).on_hover_text("Add an entry (Ctrl+N)").clicked() {
                    u.request(Nav::New);
                }
                if ui.button("🔒 Lock").on_hover_text("Lock now (Ctrl+L)").clicked() {
                    next = Some(Next::Locked);
                }
                if widgets::toggle_button(ui, u.settings_open, "⚙ Settings").clicked() {
                    u.settings_open = !u.settings_open;
                }
                if widgets::toggle_button(ui, u.generator.open, "🎲 Generator").clicked() {
                    u.generator.open = !u.generator.open;
                }
                tools_left = ui.min_rect().left();
            });
        });
        // Search sits in the centre of the bar, or of the free space between the name and the buttons when the
        // window is too narrow for that.
        let (lo, hi) = (brand_right + 24.0, tools_left - 24.0);
        let w = 360.0_f32.min(hi - lo).max(120.0);
        let mut cx = row.center().x;
        if cx - w / 2.0 < lo || cx + w / 2.0 > hi {
            cx = (lo + hi) / 2.0;
        }
        let rect = egui::Rect::from_center_size(
            egui::pos2(cx, row.top() + widgets::CONTROL_H / 2.0),
            egui::vec2(w, widgets::CONTROL_H),
        );
        let search = ui.put(
            rect,
            widgets::text_input(egui::TextEdit::singleline(&mut u.search).hint_text("🔍  Search   Ctrl+F"), w),
        );
        if find_key {
            search.request_focus();
        }
        if search.has_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
            u.search.clear();
            search.surrender_focus();
        }
        if !u.search.is_empty() {
            let x =
                egui::Rect::from_center_size(egui::pos2(rect.right() - 16.0, rect.center().y), egui::vec2(22.0, 22.0));
            if ui.put(x, egui::Button::new("✖").small().frame(false)).on_hover_text("Clear search").clicked() {
                u.search.clear();
            }
        }
    });

    entry_list(ctx, u);

    egui::CentralPanel::default()
        .frame(egui::Frame::central_panel(&ctx.style()).inner_margin(egui::Margin::same(24)))
        .show(ctx, |ui| {
            undo_banner(ui, u, shared);

            if u.settings_open {
                widgets::centered(ui, 720.0, |ui| dialogs::settings_page(ui, u, shared));
            } else if u.editor.is_some() {
                widgets::centered(ui, 640.0, |ui| {
                    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| editor(ui, u, shared));
                });
            } else if let Some(id) = u.selected.clone() {
                widgets::centered(ui, 640.0, |ui| {
                    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| details(ui, u, shared, &id));
                });
            } else {
                empty_state(ui, u, &shared.logo);
            }
        });

    generator_window(ctx, u, shared);

    if let Some(n) = dialogs::show_dialog(ctx, u, shared) {
        next = Some(n);
    }
    if u.undo.is_some() {
        ctx.request_repaint_after(Duration::from_millis(250));
    }
    next
}

fn toolbar_frame(ctx: &egui::Context) -> egui::Frame {
    let p = widgets::palette(ctx.style().visuals.dark_mode);
    egui::Frame::new()
        .fill(p.surface)
        .stroke(egui::Stroke::new(1.0_f32, p.border))
        .inner_margin(egui::Margin::symmetric(16, 10))
}

/// Arrow keys move through the list; Ctrl+C / Ctrl+B copy; E edits; Delete deletes.
fn list_shortcuts(ctx: &egui::Context, u: &mut Unlocked, shared: &mut Shared) {
    let (up, down, copy_pw, copy_user, edit, delete, fav) = ctx.input_mut(|i| {
        (
            i.consume_key(Modifiers::NONE, Key::ArrowUp),
            i.consume_key(Modifiers::NONE, Key::ArrowDown),
            i.consume_key(Modifiers::COMMAND, Key::C),
            i.consume_key(Modifiers::COMMAND, Key::B),
            i.consume_key(Modifiers::NONE, Key::E) || i.consume_key(Modifiers::NONE, Key::Enter),
            i.consume_key(Modifiers::NONE, Key::Delete),
            i.consume_key(Modifiers::NONE, Key::S),
        )
    });
    if up || down {
        let ids = u.visible_ids();
        if !ids.is_empty() {
            let pos = u.selected.as_ref().and_then(|s| ids.iter().position(|i| i == s));
            let new = match (pos, down) {
                (None, true) => 0,
                (None, false) => ids.len() - 1,
                (Some(p), true) => (p + 1).min(ids.len() - 1),
                (Some(p), false) => p.saturating_sub(1),
            };
            u.apply(Nav::Select(Some(ids[new].clone())));
        }
    }
    let Some(entry) = u.selected.as_deref().and_then(|id| u.vault.get(id)).cloned() else { return };
    if copy_pw && !entry.password.is_empty() {
        shared.copy_secret("Password", &entry.password);
    }
    if copy_user && !entry.username.is_empty() {
        shared.copy_secret("Username", &entry.username);
    }
    if edit {
        u.start_edit(entry.clone());
    }
    if fav {
        toggle_favorite(u, shared, &entry);
    }
    if delete {
        u.dialog = Some(Dialog::ConfirmDelete { id: entry.id.clone(), title: entry.title.clone() });
    }
}

fn toggle_favorite(u: &mut Unlocked, shared: &mut Shared, entry: &Entry) {
    if let Err(e) = u.vault.set_favorite(&entry.id, !entry.favorite) {
        shared.error(format!("Could not save: {e}"));
    }
}

fn entry_list(ctx: &egui::Context, u: &mut Unlocked) {
    egui::SidePanel::left("entries")
        .resizable(true)
        .default_width(300.0)
        .width_range(240.0..=480.0)
        .show_separator_line(false)
        .frame({
            let p = widgets::palette(ctx.style().visuals.dark_mode);
            egui::Frame::new()
                .fill(p.surface)
                .stroke(egui::Stroke::new(1.0_f32, p.border))
                .inner_margin(egui::Margin::symmetric(10, 12))
        })
        .show(ctx, |ui| {
            let ids = u.visible_ids();
            ui.horizontal(|ui| {
                let total = u.vault.entries().len();
                let label = if u.search.is_empty() {
                    format!("{total} entries")
                } else {
                    format!("{} of {total} match", ids.len())
                };
                ui.add_space(6.0);
                widgets::caption(ui, &label.to_uppercase());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    egui::ComboBox::from_id_salt("sort")
                        .selected_text(match u.sort {
                            Sort::Name => "A–Z",
                            Sort::Recent => "Recent",
                        })
                        .width(80.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut u.sort, Sort::Name, "A–Z");
                            ui.selectable_value(&mut u.sort, Sort::Recent, "Recently edited");
                        });
                });
            });
            ui.add_space(4.0);

            let mut clicked = None;
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.set_width(ui.available_width());
                if ids.is_empty() && !u.search.is_empty() {
                    ui.add_space(20.0);
                    ui.vertical_centered(|ui| ui.label(widgets::muted(ui, "No matches")));
                }
                let first_regular = ids.iter().position(|id| u.vault.get(id).is_some_and(|e| !e.favorite));
                for (i, id) in ids.iter().enumerate() {
                    let Some(e) = u.vault.get(id) else { continue };
                    if i == 0 && e.favorite {
                        section(ui, "★ FAVORITES");
                    }
                    if Some(i) == first_regular && i > 0 {
                        ui.add_space(10.0);
                        section(ui, "ALL ENTRIES");
                    }
                    let selected = u.selected.as_deref() == Some(id.as_str());
                    let resp = widgets::entry_row(ui, selected, &e.title, &e.username, e.favorite);
                    if selected && ui.input(|i| i.key_down(Key::ArrowUp) || i.key_down(Key::ArrowDown)) {
                        resp.scroll_to_me(None);
                    }
                    if resp.clicked() {
                        clicked = Some(id.clone());
                    }
                }
            });
            if let Some(id) = clicked {
                u.request(Nav::Select(Some(id)));
            }
        });
}

fn section(ui: &mut egui::Ui, text: &str) {
    ui.horizontal(|ui| {
        ui.add_space(6.0);
        widgets::caption(ui, text);
    });
}

fn empty_state(ui: &mut egui::Ui, u: &mut Unlocked, logo: &Option<egui::TextureHandle>) {
    let n = u.vault.entries().len();
    ui.add_space((ui.available_height() * 0.18).max(20.0));
    widgets::centered(ui, 460.0, |ui| {
        ui.vertical_centered(|ui| {
            widgets::logo(ui, logo, 64.0);
            ui.add_space(8.0);
            if n == 0 {
                ui.label(RichText::new("Your vault is empty").heading().strong());
                ui.label(widgets::muted(ui, "Add your first login, or bring your passwords over."));
                ui.add_space(16.0);
                let w = 240.0;
                if widgets::primary(ui, "➕ Add your first login", w).clicked() {
                    u.request(Nav::New);
                }
                if widgets::button(ui, "Import encrypted backup...", w).clicked() {
                    dialogs::pick_backup_import(u);
                }
            } else {
                ui.label(RichText::new(format!("{n} entries")).heading().strong());
                ui.label(widgets::muted(ui, "Pick an entry, or move through the list with the arrow keys."));
                ui.add_space(16.0);
            }
        });
        if n > 0 {
            shortcut_help(ui);
        }
    });
}

fn shortcut_help(ui: &mut egui::Ui) {
    let rows = [
        ("Ctrl+N", "new entry"),
        ("Ctrl+F", "search"),
        ("↑ ↓", "move in list"),
        ("E", "edit"),
        ("Ctrl+C", "copy password"),
        ("Ctrl+B", "copy username"),
        ("S", "favorite"),
        ("Del", "delete"),
        ("Ctrl+S", "save"),
        ("Ctrl+L", "lock"),
    ];
    widgets::card(ui).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let col = (ui.available_width() - 24.0) / 2.0;
        let p = widgets::pal(ui);
        for (i, pair) in rows.chunks(2).enumerate() {
            if i > 0 {
                ui.add_space(2.0);
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 24.0;
                for (k, what) in pair {
                    ui.allocate_ui_with_layout(
                        egui::vec2(col, 22.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.set_width(col);
                            ui.label(RichText::new(*what).color(p.muted));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                // Monospace: the proportional font has no arrow glyphs.
                                egui::Frame::new()
                                    .fill(p.control)
                                    .stroke(egui::Stroke::new(1.0_f32, p.border))
                                    .corner_radius(egui::CornerRadius::same(6))
                                    .inner_margin(egui::Margin::symmetric(6, 1))
                                    .show(ui, |ui| ui.label(RichText::new(*k).monospace().size(12.5).color(p.text)));
                            });
                        },
                    );
                }
            });
        }
    });
}

fn undo_banner(ui: &mut egui::Ui, u: &mut Unlocked, shared: &mut Shared) {
    let Some((entry, at)) = &u.undo else { return };
    let left = UNDO_WINDOW.saturating_sub(at.elapsed()).as_secs() + 1;
    let title = entry.title.clone();
    let mut restore = false;
    widgets::centered(ui, 640.0, |ui| {
        widgets::banner(WARNING).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(format!("Deleted \"{title}\"."));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    restore = ui.button("Undo").clicked();
                    ui.label(widgets::muted(ui, format!("{left} s")).small());
                });
            });
        });
    });
    ui.add_space(12.0);
    if restore {
        if let Some((entry, _)) = u.undo.take() {
            let id = entry.id.clone();
            match u.vault.restore(entry) {
                Ok(()) => {
                    shared.toast("Entry restored");
                    u.apply(Nav::Select(Some(id)));
                }
                Err(e) => shared.error(format!("Could not restore: {e}")),
            }
        }
    }
}

/// Width of the action buttons on the right of a field row, so they line up down the card.
const FIELD_BTN: f32 = 88.0;

fn details(ui: &mut egui::Ui, u: &mut Unlocked, shared: &mut Shared, id: &str) {
    let Some(entry) = u.vault.get(id).cloned() else {
        u.apply(Nav::Select(None));
        return;
    };
    let reused = u.vault.reuse_count(id);
    let title = if entry.title.is_empty() { "(untitled)" } else { entry.title.as_str() };

    // Header: centred avatar, title, subtitle, then the actions in one centred row.
    ui.add_space(8.0);
    ui.vertical_centered(|ui| {
        widgets::avatar(ui, title, 64.0);
        ui.add_space(6.0);
        ui.label(RichText::new(title).heading().strong());
        let mut sub = format!("Edited {}", widgets::ago(entry.updated));
        if !entry.url.is_empty() {
            sub = format!("{} · {sub}", short_host(&entry.url));
        }
        ui.label(widgets::muted(ui, sub).small());
    });
    ui.add_space(12.0);
    let mut fav = false;
    let mut edit = false;
    let mut delete = false;
    widgets::centered_row(ui, 3, 104.0, |ui, i, w| match i {
        0 => {
            let (text, tip) = if entry.favorite {
                (RichText::new("★ Starred").color(WARNING), "Remove from favorites (S)")
            } else {
                (RichText::new("☆ Star"), "Add to favorites (S)")
            };
            fav = widgets::button(ui, text, w).on_hover_text(tip).clicked();
        }
        1 => edit = widgets::button(ui, "✏ Edit", w).on_hover_text("Edit (E)").clicked(),
        _ => delete = widgets::danger_button(ui, "🗑", w).on_hover_text("Delete (Del)").clicked(),
    });
    if fav {
        toggle_favorite(u, shared, &entry);
    }
    if edit {
        u.start_edit(entry.clone());
    }
    if delete {
        u.dialog = Some(Dialog::ConfirmDelete { id: entry.id.clone(), title: entry.title.clone() });
    }
    ui.add_space(20.0);

    // Warnings.
    if reused > 0 {
        widgets::banner(WARNING).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let others = if reused == 1 { "1 other entry".to_string() } else { format!("{reused} other entries") };
            ui.label(format!("⚠ This password is also used by {others}. If one site leaks, all of them are exposed."));
        });
        ui.add_space(8.0);
    }
    if !entry.password.is_empty() && entry.password_age_secs() > OLD_PASSWORD_SECS {
        widgets::banner(WARNING).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(format!(
                "⏳ Password last changed {}. Consider rotating it.",
                widgets::human_age(entry.password_age_secs())
            ));
        });
        ui.add_space(8.0);
    }

    let has_any =
        !(entry.username.is_empty() && entry.password.is_empty() && entry.url.is_empty() && entry.notes.is_empty());
    if !has_any {
        ui.vertical_centered(|ui| {
            ui.label(widgets::muted(ui, "This entry has no details yet. Press Edit to add some."));
        });
        return;
    }

    // Fields: one card, rows split by hairlines.
    widgets::card(ui).inner_margin(egui::Margin::symmetric(20, 6)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let mut first = true;
        let mut sep = |ui: &mut egui::Ui| {
            if !std::mem::replace(&mut first, false) {
                widgets::divider(ui);
            }
        };
        if !entry.username.is_empty() {
            sep(ui);
            field_row(
                ui,
                "USERNAME",
                |ui| {
                    ui.label(RichText::new(&entry.username).monospace().size(15.0));
                },
                |ui| {
                    if widgets::button(ui, "📋 Copy", FIELD_BTN).on_hover_text("Ctrl+B").clicked() {
                        shared.copy_secret("Username", &entry.username);
                    }
                },
            );
        }
        if !entry.password.is_empty() {
            sep(ui);
            let s = strength::assess(&entry.password, &[&entry.title, &entry.username]);
            let reveal = u.reveal;
            field_row(
                ui,
                "PASSWORD",
                |ui| {
                    let shown = if reveal {
                        entry.password.clone()
                    } else {
                        "•".repeat(entry.password.chars().count().min(18))
                    };
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(shown).monospace().size(15.0));
                        widgets::pill(ui, strength::label(s.score), widgets::score_color(s.score));
                    });
                },
                |ui| {
                    if widgets::button(ui, "📋 Copy", FIELD_BTN).on_hover_text("Ctrl+C").clicked() {
                        shared.copy_secret("Password", &entry.password);
                    }
                    if widgets::icon_toggle(ui, u.reveal, "👁")
                        .on_hover_text(if u.reveal { "Hide" } else { "Reveal" })
                        .clicked()
                    {
                        u.reveal = !u.reveal;
                    }
                },
            );
        }
        if !entry.url.is_empty() {
            sep(ui);
            let url = if entry.url.contains("://") { entry.url.clone() } else { format!("https://{}", entry.url) };
            field_row(
                ui,
                "WEBSITE",
                |ui| {
                    ui.label(&entry.url);
                },
                |ui| {
                    if widgets::button(ui, "↗ Open", FIELD_BTN).on_hover_text(&url).clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(&url));
                    }
                },
            );
        }
        if !entry.notes.is_empty() {
            sep(ui);
            field_row(
                ui,
                "NOTES",
                |ui| {
                    ui.add(egui::Label::new(&entry.notes).wrap());
                },
                |_| {},
            );
        }
    });

    ui.add_space(12.0);
    ui.vertical_centered(|ui| {
        ui.label(
            widgets::muted(
                ui,
                format!(
                    "Created {} · password changed {}",
                    widgets::ago(entry.created),
                    widgets::human_age(entry.password_age_secs())
                ),
            )
            .small(),
        );
    });
}

fn field_row(ui: &mut egui::Ui, label: &str, value: impl FnOnce(&mut egui::Ui), actions: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            widgets::caption(ui, label);
            value(ui);
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), actions);
    });
    ui.add_space(10.0);
}

fn short_host(url: &str) -> &str {
    let rest = url.split("://").nth(1).unwrap_or(url);
    rest.split(['/', '?', '#']).next().unwrap_or(rest).trim_start_matches("www.")
}

fn editor(ui: &mut egui::Ui, u: &mut Unlocked, shared: &mut Shared) {
    let reuse = u.editor.as_ref().map_or(0, |ed| u.vault.count_with_password(&ed.draft.password, &ed.draft.id));
    let Some(ed) = u.editor.as_mut() else { return };
    let mut save = false;
    let mut cancel = false;
    let dirty = ed.dirty();

    ui.add_space(8.0);
    ui.vertical_centered(|ui| {
        let preview = if ed.draft.title.trim().is_empty() { "?" } else { ed.draft.title.as_str() };
        widgets::avatar(ui, preview, 64.0);
        ui.add_space(6.0);
        ui.label(RichText::new(if ed.is_new { "New entry" } else { "Edit entry" }).heading().strong());
        if dirty {
            ui.label(RichText::new("• Unsaved changes").small().color(WARNING));
        } else {
            ui.label(widgets::muted(ui, "No changes").small());
        }
    });
    ui.add_space(16.0);

    widgets::card(ui).inner_margin(egui::Margin::same(20)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let w = ui.available_width();
        let gap = 14.0;

        widgets::caption(ui, "TITLE");
        let title =
            ui.add(widgets::text_input(egui::TextEdit::singleline(&mut ed.draft.title).hint_text("e.g. GitHub"), w));
        if ed.is_new && ed.draft.title.is_empty() && ed.error.is_none() && !ui.memory(|m| m.focused().is_some()) {
            title.request_focus();
        }
        ui.add_space(gap);

        widgets::caption(ui, "USERNAME");
        ui.add(widgets::text_input(
            egui::TextEdit::singleline(&mut ed.draft.username).hint_text("user name or e-mail"),
            w,
        ));
        ui.add_space(gap);

        widgets::caption(ui, "PASSWORD");
        let spacing = ui.spacing().item_spacing.x;
        ui.horizontal(|ui| {
            ui.add(widgets::text_input(
                egui::TextEdit::singleline(&mut ed.draft.password)
                    .password(!ed.show_password)
                    .font(egui::TextStyle::Monospace),
                w - 2.0 * (widgets::ICON_BTN + spacing),
            ));
            if widgets::icon_toggle(ui, ed.show_password, "👁").on_hover_text("Show / hide").clicked() {
                ed.show_password = !ed.show_password;
            }
            if widgets::icon_button(ui, "🎲").on_hover_text("Generate (uses the generator's settings)").clicked() {
                if let Some(pw) = generator::generate(&u.generator.opts) {
                    ed.draft.password = pw.to_string();
                    ed.show_password = true;
                }
            }
        });
        widgets::strength_meter(ui, &ed.draft.password);
        if reuse > 0 {
            ui.label(
                RichText::new(format!("⚠ Already used by {reuse} other entr{}", if reuse == 1 { "y" } else { "ies" }))
                    .small()
                    .color(WARNING),
            );
        }
        ui.add_space(gap);

        widgets::caption(ui, "WEBSITE");
        ui.add(widgets::text_input(egui::TextEdit::singleline(&mut ed.draft.url).hint_text("https://example.com"), w));
        ui.add_space(gap);

        widgets::caption(ui, "NOTES");
        ui.add(
            egui::TextEdit::multiline(&mut ed.draft.notes)
                .desired_rows(4)
                .desired_width(w - 20.0)
                .margin(egui::vec2(10.0, 8.0)),
        );
        ui.add_space(gap);

        ui.checkbox(&mut ed.draft.favorite, "★ Favorite");
    });

    widgets::error_label(ui, &ed.error);
    ui.add_space(12.0);
    widgets::end_row(ui, 2, 120.0, |ui, i, w| {
        if i == 0 {
            cancel = widgets::button(ui, "Cancel", w).on_hover_text("Esc").clicked();
        } else {
            save = widgets::primary(ui, "💾 Save", w).on_hover_text("Ctrl+S").clicked();
        }
    });
    save |= ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::S));
    cancel |= ui.input(|i| i.key_pressed(Key::Escape));

    if save {
        if ed.draft.title.trim().is_empty() {
            ed.error = Some("Give the entry a title.".into());
            return;
        }
        let entry = ed.draft.clone();
        let id = entry.id.clone();
        match u.vault.upsert(entry) {
            Ok(()) => {
                shared.toast("Saved");
                u.apply(Nav::Select(Some(id)));
            }
            Err(e) => ed.error = Some(format!("Could not save: {e}")),
        }
    } else if cancel {
        let back = (!ed.is_new).then(|| ed.draft.id.clone());
        u.request(Nav::Select(back));
    }
}

fn generator_window(ctx: &egui::Context, u: &mut Unlocked, shared: &mut Shared) {
    let mut open = u.generator.open;
    egui::Window::new("🎲 Password generator")
        .open(&mut open)
        .resizable(false)
        .collapsible(false)
        .default_width(420.0)
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(ctx.screen_rect().center())
        .show(ctx, |ui| {
            ui.set_width(420.0);
            let g = &mut u.generator;
            let before = g.opts;
            let p = widgets::pal(ui);

            // The output first: it's what people came for.
            egui::Frame::new()
                .fill(p.base)
                .stroke(egui::Stroke::new(1.0_f32, p.border))
                .corner_radius(egui::CornerRadius::same(widgets::R_CONTROL))
                .inner_margin(egui::Margin::symmetric(16, 14))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.vertical_centered(|ui| {
                        ui.add(
                            egui::Label::new(RichText::new(g.output.as_str()).monospace().size(17.0).color(p.text))
                                .wrap_mode(egui::TextWrapMode::Wrap),
                        );
                    });
                });
            let bits = g.opts.entropy_bits();
            let color = widgets::score_color(match bits as u32 {
                0..=39 => 0,
                40..=59 => 2,
                60..=79 => 3,
                _ => 4,
            });
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(format!("≈ {bits:.0} bits of entropy")).small().color(color));
            });
            ui.add_space(6.0);

            widgets::caption(ui, "LENGTH");
            ui.spacing_mut().slider_width = ui.available_width() - 60.0;
            ui.add(egui::Slider::new(&mut g.opts.length, generator::MIN_LENGTH..=generator::MAX_LENGTH));
            ui.add_space(6.0);
            widgets::caption(ui, "CHARACTERS");
            ui.horizontal(|ui| {
                ui.checkbox(&mut g.opts.lowercase, "a-z");
                ui.checkbox(&mut g.opts.uppercase, "A-Z");
                ui.checkbox(&mut g.opts.digits, "0-9");
                ui.checkbox(&mut g.opts.symbols, "!@#");
            });
            ui.checkbox(&mut g.opts.avoid_ambiguous, "Avoid look-alikes (l1O0)");
            ui.add_space(10.0);

            let mut regenerate = false;
            let has = !g.output.is_empty();
            let in_editor = u.editor.is_some();
            let n = if in_editor { 3 } else { 2 };
            let gap = ui.spacing().item_spacing.x;
            let bw = (ui.available_width() - gap * (n as f32 - 1.0)) / n as f32;
            let mut copy = false;
            let mut use_it = false;
            widgets::end_row(ui, n, bw, |ui, i, w| match i {
                0 => regenerate = widgets::button(ui, "🔄 Regenerate", w).clicked(),
                1 => copy = ui.add_enabled_ui(has, |ui| widgets::primary(ui, "📋 Copy", w)).inner.clicked(),
                _ => use_it = ui.add_enabled_ui(has, |ui| widgets::button(ui, "Use in entry", w)).inner.clicked(),
            });
            if copy {
                let pw = g.output.clone();
                shared.copy_secret("Password", &pw);
            }
            if use_it {
                if let Some(ed) = u.editor.as_mut() {
                    ed.draft.password = g.output.to_string();
                    ed.show_password = true;
                }
            }
            if regenerate || g.opts != before {
                g.output = generator::generate(&g.opts).unwrap_or_default();
            }
        });
    u.generator.open = open;
}
