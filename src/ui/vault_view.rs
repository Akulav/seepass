//! The unlocked vault: side bar, tool bar, the list of entries, and what is open next to it.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use eframe::egui::{self, vec2, Event, Key, Modifiers, Rect, UiBuilder};
use seepass::generator::{self, GeneratorOptions};
use seepass::vault::{Entry, Vault};
use zeroize::Zeroizing;

use super::dialogs::{self, Dialog};
use super::entry::{self, Editor};
use super::icons::Icon;
use super::theme::{dim, theme, title, Theme};
use super::widgets::{self, Field, Kind};
use super::{pages, Next, Shared};

/// Passwords older than this get a gentle hint to change them.
pub const OLD_PASSWORD_SECS: u64 = 365 * 86_400;
const UNDO_WINDOW: Duration = Duration::from_secs(10);
const SIDE: f32 = 208.0;

pub struct Unlocked {
    pub vault: Vault,
    pub page: Page,
    filter: Filter,
    search: String,
    sort: Sort,
    pub selected: Option<String>,
    /// Bring the selected row into view.
    scroll_to_selected: bool,
    pub editor: Option<Editor>,
    pub reveal: bool,
    pub generator: Generator,
    pub dialog: Option<Dialog>,
    /// Last deleted entry, offered for undo for a few seconds.
    pub undo: Option<(Entry, Instant)>,
    /// Ctrl+C was pressed: copy the password, unless egui copied selected text for it.
    pub copy_asked: bool,
    attention: Attention,
    /// How strong the open entry's password is, worked out once per change.
    pub strength: Option<(String, u64, u8)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Entries,
    Generator,
    Vault,
    Settings,
    About,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Filter {
    All,
    Favorites,
    Attention,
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

pub struct Generator {
    pub opts: GeneratorOptions,
    pub output: Zeroizing<String>,
}

/// The entries whose password is used twice or is old, for the vault as it was at `revision`.
#[derive(Default)]
struct Attention {
    revision: Option<u64>,
    ids: HashSet<String>,
}

impl Attention {
    fn follow(&mut self, vault: &Vault) {
        if self.revision == Some(vault.revision()) {
            return;
        }
        self.revision = Some(vault.revision());
        let mut uses: HashMap<&str, usize> = HashMap::new();
        for e in vault.entries().iter().filter(|e| !e.password.is_empty()) {
            *uses.entry(&e.password).or_default() += 1;
        }
        let asks = |e: &&Entry| {
            !e.password.is_empty() && (uses[e.password.as_str()] > 1 || e.password_age_secs() > OLD_PASSWORD_SECS)
        };
        self.ids = vault.entries().iter().filter(asks).map(|e| e.id.clone()).collect();
    }
}

impl Unlocked {
    pub fn new(vault: Vault) -> Self {
        let opts = GeneratorOptions::default();
        Self {
            vault,
            page: Page::Entries,
            filter: Filter::All,
            search: String::new(),
            sort: Sort::Name,
            selected: None,
            scroll_to_selected: false,
            editor: None,
            reveal: false,
            generator: Generator { opts, output: generator::generate(&opts).unwrap_or_default() },
            dialog: None,
            undo: None,
            copy_asked: false,
            attention: Attention::default(),
            strength: None,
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
        self.page = Page::Entries;
        match nav {
            Nav::Select(id) => self.selected = id,
            Nav::New => {
                self.selected = None;
                self.editor = Some(Editor::new_entry());
            }
        }
    }

    /// Show an entry, also when the search or the side bar's choice would leave it out.
    pub fn show_entry(&mut self, id: String) {
        self.apply(Nav::Select(Some(id.clone())));
        self.attention.follow(&self.vault);
        if !self.visible_ids().contains(&id) {
            self.search.clear();
            self.filter = Filter::All;
        }
        self.scroll_to_selected = true;
    }

    /// Unsaved changes become an entry of their own, so that locking never loses them and never writes over the
    /// entry they were made to. `None` when there are none.
    pub fn keep_draft(&mut self) -> Option<seepass::Result<()>> {
        let editor = self.editor.take().filter(Editor::dirty)?;
        Some(self.vault.upsert(editor.into_draft()))
    }

    /// Ids of the entries currently shown in the list, in display order.
    fn visible_ids(&self) -> Vec<String> {
        let fits = |e: &&Entry| match self.filter {
            Filter::All => true,
            Filter::Favorites => e.favorite,
            Filter::Attention => self.attention.ids.contains(&e.id),
        };
        let mut items: Vec<&Entry> =
            self.vault.entries().iter().filter(fits).filter(|e| e.matches(self.search.trim())).collect();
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
    u.attention.follow(&u.vault);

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
    if find_key && !modal_open {
        u.page = Page::Entries;
        ctx.memory_mut(|m| m.request_focus(egui::Id::new("search")));
    }
    if u.page == Page::Entries && !modal_open {
        if u.editor.is_some() {
            entry::editor_shortcuts(ctx, u, shared);
        } else if !typing {
            list_shortcuts(ctx, u, shared);
        }
    }
    if u.undo.as_ref().is_some_and(|(_, at)| at.elapsed() >= UNDO_WINDOW) {
        u.undo = None;
    }

    let t = Theme::of(ctx.style().visuals.dark_mode);
    let back = egui::Frame::new().fill(t.background);
    egui::SidePanel::left("side")
        .exact_width(SIDE)
        .resizable(false)
        .show_separator_line(false)
        .frame(back.inner_margin(egui::Margin { left: 8, right: 8, top: 10, bottom: 10 }))
        .show(ctx, |ui| {
            if side(ui, u, shared) {
                next = Some(Next::Locked);
            }
        });
    egui::CentralPanel::default()
        .frame(back.inner_margin(egui::Margin { left: 2, right: 10, top: 10, bottom: 10 }))
        .show(ctx, |ui| match u.page {
            Page::Entries => entries(ui, u, shared),
            Page::Generator => pages::generator(ui, u, shared),
            Page::Vault => pages::vault(ui, u, shared),
            Page::Settings => pages::settings(ui, u, shared),
            Page::About => pages::about(ui, shared),
        });

    if let Some(n) = dialogs::show(ctx, u, shared) {
        next = Some(n);
    }
    undo_notice(ctx, u, shared);
    next
}

/// Arrow keys move through the list; Ctrl+C / Ctrl+B copy; E edits; Delete deletes.
fn list_shortcuts(ctx: &egui::Context, u: &mut Unlocked, shared: &mut Shared) {
    let (up, down, copy, copy_user, edit, delete, favorite) = ctx.input_mut(|i| {
        (
            i.consume_key(Modifiers::NONE, Key::ArrowUp),
            i.consume_key(Modifiers::NONE, Key::ArrowDown),
            // Ctrl+C reaches egui as "copy", never as the key C.
            i.events.iter().any(|e| matches!(e, Event::Copy)),
            i.consume_key(Modifiers::COMMAND, Key::B),
            i.consume_key(Modifiers::NONE, Key::E) || i.consume_key(Modifiers::NONE, Key::Enter),
            i.consume_key(Modifiers::NONE, Key::Delete),
            i.consume_key(Modifiers::NONE, Key::S),
        )
    });
    if up || down {
        let ids = u.visible_ids();
        if !ids.is_empty() {
            let at = u.selected.as_ref().and_then(|s| ids.iter().position(|i| i == s));
            let new = match (at, down) {
                (None, true) => 0,
                (None, false) => ids.len() - 1,
                (Some(p), true) => (p + 1).min(ids.len() - 1),
                (Some(p), false) => p.saturating_sub(1),
            };
            u.apply(Nav::Select(Some(ids[new].clone())));
            u.scroll_to_selected = true;
        }
    }
    let copy_password = std::mem::replace(&mut u.copy_asked, copy);
    if copy {
        // Selected text comes first; whether there was any is known in the next frame.
        ctx.request_repaint();
    }
    let Some(entry) = u.selected.as_deref().and_then(|id| u.vault.get(id)).cloned() else { return };
    if copy_password && !entry.password.is_empty() {
        shared.copy_secret("Password", &entry.password);
    }
    if copy_user && !entry.username.is_empty() {
        shared.copy_secret("Username", &entry.username);
    }
    if favorite {
        toggle_favorite(u, shared, &entry);
    }
    if delete {
        u.dialog = Some(Dialog::ConfirmDelete { id: entry.id.clone(), title: entry.title.clone() });
    } else if edit {
        u.editor = Some(Editor::of(entry));
    }
}

pub fn toggle_favorite(u: &mut Unlocked, shared: &mut Shared, entry: &Entry) {
    if let Err(e) = u.vault.set_favorite(&entry.id, !entry.favorite) {
        shared.error(format!("Could not save: {e}"));
    }
}

/// The side bar. True when "Lock" was pressed.
fn side(ui: &mut egui::Ui, u: &mut Unlocked, shared: &mut Shared) -> bool {
    ui.spacing_mut().item_spacing.y = 2.0;
    ui.horizontal(|ui| {
        ui.set_height(36.0);
        ui.add_space(4.0);
        widgets::logo(ui, &shared.logo, 24.0);
        ui.label(title(ui, "SeePass", 16.0));
    });
    ui.add_space(10.0);

    let count = |n: usize| if n == 0 { String::new() } else { n.to_string() };
    let favorites = u.vault.entries().iter().filter(|e| e.favorite).count();
    for (filter, icon, name, note) in [
        (Filter::All, Icon::All, "All entries", count(u.vault.entries().len())),
        (Filter::Favorites, Icon::Star, "Favorites", count(favorites)),
        (Filter::Attention, Icon::Warning, "To check", count(u.attention.ids.len())),
    ] {
        let open = u.page == Page::Entries && u.filter == filter;
        let r = widgets::side_item(ui, icon, name, &note, open);
        let r =
            if filter == Filter::Attention { r.on_hover_text("Passwords used twice, or over a year old") } else { r };
        if r.clicked() {
            u.page = Page::Entries;
            u.filter = filter;
            let gone = u.selected.as_ref().is_some_and(|id| !u.visible_ids().contains(id));
            if gone && u.editor.is_none() {
                u.selected = None;
            }
        }
    }
    ui.add_space(9.0);
    for (page, icon, name) in [
        (Page::Generator, Icon::Dice, "Generator"),
        (Page::Vault, Icon::Vault, "Vault and backup"),
        (Page::Settings, Icon::Gear, "Settings"),
        (Page::About, Icon::Info, "About"),
    ] {
        if widgets::side_item(ui, icon, name, "", u.page == page).clicked() {
            u.page = page;
        }
    }

    let mut lock = false;
    ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
        let left = shared.auto_lock_remaining().map(|d| format!("{}:{:02}", d.as_secs() / 60, d.as_secs() % 60));
        let r = widgets::side_item(ui, Icon::Lock, "Lock", &left.unwrap_or_default(), false);
        lock = r.on_hover_text("Lock now (Ctrl+L). The time is what is left without keyboard or mouse.").clicked();
    });
    lock
}

/// The tool bar, and below it one panel with the list on the left and the open entry on the right.
fn entries(ui: &mut egui::Ui, u: &mut Unlocked, shared: &mut Shared) {
    let t = theme(ui);
    ui.horizontal(|ui| {
        let (sort, new, gap) = (164.0, 84.0, ui.spacing().item_spacing.x);
        let mut field = Field::new(ui, "search", "Search");
        field.icon = Some(Icon::Search);
        field.fill = t.surface;
        let width = (ui.available_width() - sort - new - 2.0 * gap).max(80.0);
        let r = field.show(ui, &mut u.search, width);
        if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
            u.search.clear();
        }
        if !u.search.is_empty() {
            let at = Rect::from_center_size(egui::pos2(r.rect.right() - 8.0, r.rect.center().y), vec2(34.0, 34.0));
            let mut over = ui.new_child(UiBuilder::new().max_rect(at));
            if widgets::icon_button(&mut over, Icon::Close, "Clear the search", t.dim).clicked() {
                u.search.clear();
            }
        }
        let mut by = usize::from(u.sort == Sort::Recent);
        if widgets::quiet_choice(ui, &["A to Z", "Recent"], &mut by, sort / 2.0) {
            u.sort = if by == 1 { Sort::Recent } else { Sort::Name };
        }
        let r = widgets::button(ui, Some(Icon::Plus), "New", Kind::Accent, new);
        if r.on_hover_text("Add an entry (Ctrl+N)").clicked() {
            u.request(Nav::New);
        }
    });

    let panel = ui.available_rect_before_wrap();
    ui.painter().rect_filled(panel, egui::CornerRadius::same(widgets::R_CARD), t.surface);
    let list_width = (panel.width() * 0.40).clamp(220.0, 340.0).round();
    let (left, right) = panel.split_left_right_at_x(panel.left() + list_width);
    ui.painter().vline(left.right(), panel.y_range().shrink(12.0), egui::Stroke::new(1.0_f32, t.line));
    let ids = u.visible_ids();
    let foot = 34.0;
    let (rows, status) = left.split_top_bottom_at_y(left.bottom() - foot);
    list(&mut ui.new_child(UiBuilder::new().id_salt("list").max_rect(rows.shrink2(vec2(8.0, 8.0)))), u, &ids);

    let mut line = ui.new_child(
        UiBuilder::new()
            .max_rect(status.shrink2(vec2(18.0, 0.0)))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    let total = u.vault.entries().len();
    let mut words = if ids.len() == total { plural(total) } else { format!("{} of {}", ids.len(), plural(total)) };
    if let Some(left) = shared.clipboard.remaining() {
        words += &format!("  ·  clipboard cleared in {} s", left.as_secs() + 1);
        line.ctx().request_repaint_after(Duration::from_secs(1));
    }
    line.add(egui::Label::new(dim(&line, words).size(12.5)).truncate());

    // The bottom stays free, so that what scrolls keeps the panel's round corner.
    let mut place = right.shrink2(vec2(20.0, 0.0));
    place.max.y -= 8.0;
    let mut open = ui.new_child(UiBuilder::new().id_salt("open").max_rect(place));
    if u.editor.is_some() {
        entry::editor(&mut open, u, shared);
    } else if let Some(id) = u.selected.clone() {
        entry::details(&mut open, u, shared, &id);
    } else {
        nothing_open(&mut open, u);
    }
}

fn plural(n: usize) -> String {
    format!("{n} {}", if n == 1 { "entry" } else { "entries" })
}

/// Only the rows on the screen are laid out, so long lists stay fast.
fn list(ui: &mut egui::Ui, u: &mut Unlocked, ids: &[String]) {
    if ids.is_empty() {
        let words = match u.filter {
            _ if !u.search.is_empty() => "Nothing found",
            Filter::All => "Nothing here yet",
            Filter::Favorites => "No favorites yet. Press the star of an entry.",
            Filter::Attention => "Nothing to check. No password is used twice or over a year old.",
        };
        ui.add_space(24.0);
        ui.vertical_centered(|ui| ui.add(egui::Label::new(dim(ui, words)).wrap()));
        return;
    }
    let mut clicked = None;
    let wanted = std::mem::take(&mut u.scroll_to_selected);
    egui::ScrollArea::vertical().auto_shrink(false).show_viewport(ui, |ui, seen| {
        ui.set_height(ids.len() as f32 * widgets::ROW);
        let (left, top, width) = (ui.min_rect().left(), ui.min_rect().top(), ui.available_width());
        let area =
            |i: usize| Rect::from_min_size(egui::pos2(left, top + i as f32 * widgets::ROW), vec2(width, widgets::ROW));
        if let (true, Some(id)) = (wanted, &u.selected) {
            if let Some(i) = ids.iter().position(|x| x == id) {
                ui.scroll_to_rect(area(i), None);
            }
        }
        let first = (seen.min.y / widgets::ROW).floor().max(0.0) as usize;
        let last = ((seen.max.y / widgets::ROW).ceil() as usize).min(ids.len());
        for (i, id) in ids.iter().enumerate().take(last).skip(first) {
            let Some(e) = u.vault.get(id) else { continue };
            let name = if e.title.is_empty() { "(no title)" } else { &e.title };
            let marks = (e.favorite, u.attention.ids.contains(id));
            let chosen = u.selected.as_deref() == Some(id);
            if widgets::entry_row(ui, area(i), id, name, &e.username, marks, chosen).clicked() {
                clicked = Some(id.clone());
            }
        }
    });
    if let Some(id) = clicked {
        u.request(Nav::Select(Some(id)));
    }
}

fn nothing_open(ui: &mut egui::Ui, u: &mut Unlocked) {
    let empty = u.vault.entries().is_empty();
    let height = if empty { 170.0 } else { 220.0 };
    ui.add_space(((ui.available_height() - height) / 2.0).max(16.0));
    if empty {
        ui.vertical_centered(|ui| {
            ui.label(title(ui, "Your vault is empty", 18.0));
            ui.add(egui::Label::new(dim(ui, "Add your first login, or bring in a backup.")).wrap());
            ui.add_space(8.0);
            if widgets::button(ui, None, "Add your first login", Kind::Accent, 200.0).clicked() {
                u.request(Nav::New);
            }
            if widgets::button(ui, None, "Import a backup", Kind::Plain, 200.0).clicked() {
                dialogs::pick_import(u);
            }
        });
        return;
    }
    ui.vertical_centered(|ui| {
        ui.label(title(ui, "Pick an entry", 18.0));
        ui.add_space(6.0);
    });
    let width = 230.0_f32.min(ui.available_width());
    let left = (ui.available_width() - width) / 2.0;
    ui.spacing_mut().item_spacing.y = 6.0;
    ui.spacing_mut().interact_size.y = 20.0;
    for (what, key) in SHORTCUTS.iter().take(7) {
        ui.horizontal(|ui| {
            ui.add_space(left);
            shortcut(ui, what, key, width);
        });
    }
}

pub const SHORTCUTS: [(&str, &str); 10] = [
    ("Move through the list", "↑ ↓"),
    ("Copy the password", "Ctrl+C"),
    ("Copy the user name", "Ctrl+B"),
    ("Edit", "E"),
    ("New entry", "Ctrl+N"),
    ("Search", "Ctrl+F"),
    ("Lock", "Ctrl+L"),
    ("Favorite", "S"),
    ("Delete", "Del"),
    ("Save", "Ctrl+S"),
];

pub fn shortcut(ui: &mut egui::Ui, what: &str, key: &str, width: f32) {
    let t = theme(ui);
    let (area, _) = ui.allocate_exact_size(vec2(width, 20.0), egui::Sense::hover());
    let p = ui.painter();
    p.text(area.left_center(), egui::Align2::LEFT_CENTER, what, super::theme::regular(13.0), t.dim);
    // The monospace font has the arrows everywhere.
    p.text(area.right_center(), egui::Align2::RIGHT_CENTER, key, egui::FontId::monospace(12.5), t.text);
}

fn undo_notice(ctx: &egui::Context, u: &mut Unlocked, shared: &mut Shared) {
    let Some((entry, _)) = &u.undo else { return };
    ctx.request_repaint_after(Duration::from_millis(250));
    let words = format!("“{}” deleted", entry.title);
    let up = if shared.has_toast() { 46.0 } else { 0.0 };
    if !widgets::notice(ctx, "undo", &words, false, Some("Undo"), up) {
        return;
    }
    if let Some((entry, at)) = u.undo.take() {
        let id = entry.id.clone();
        match u.vault.restore(entry.clone()) {
            // Not through `request`: an entry being edited stays open.
            Ok(()) if u.editor.is_some() => {}
            Ok(()) => u.show_entry(id),
            Err(e) => {
                shared.error(format!("Could not bring it back: {e}"));
                u.undo = Some((entry, at));
            }
        }
    }
}
