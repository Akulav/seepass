//! First-run setup and the lock screen.

use eframe::egui::{self, vec2, Key};
use seepass::crypto::KdfParams;
use seepass::strength;
use seepass::vault::{self, Vault};
use zeroize::{Zeroize, Zeroizing};

use super::task::{self, Task};
use super::theme::{self, dim, theme};
use super::widgets::{self, Kind};
use super::{Next, Shared};

#[derive(Default)]
pub struct SetupState {
    password: Zeroizing<String>,
    confirm: Zeroizing<String>,
    show: bool,
    strong_kdf: bool,
    error: Option<String>,
    task: Option<Task<seepass::Result<Vault>>>,
}

#[derive(Default)]
pub struct LockState {
    password: Zeroizing<String>,
    show: bool,
    error: Option<String>,
    task: Option<Task<seepass::Result<Vault>>>,
    focused: bool,
    failures: u32,
    #[cfg(debug_assertions)]
    dev_tried: bool,
}

/// A narrow column in the middle of the window: the icon, a title, a line of explanation, then `add`.
pub fn column(
    ctx: &egui::Context,
    logo: &Option<egui::TextureHandle>,
    title: &str,
    detail: &str,
    add: impl FnOnce(&mut egui::Ui),
) {
    let t = theme::Theme::of(ctx.style().visuals.dark_mode);
    egui::TopBottomPanel::bottom("foot")
        .frame(egui::Frame::new().fill(t.background).inner_margin(egui::Margin::same(14)))
        .show_separator_line(false)
        .show(ctx, |ui| ui.vertical_centered(|ui| widgets::signature(ui, 13.0)));
    egui::CentralPanel::default().frame(egui::Frame::new().fill(t.background)).show(ctx, |ui| {
        // As high as it was in the last frame, to put it in the middle.
        let id = egui::Id::new(("column", title));
        let height: f32 = ui.data(|d| d.get_temp(id)).unwrap_or(440.0);
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let whole = ui.available_rect_before_wrap();
            let width = 380.0_f32.min(whole.width() - 32.0);
            let top = ((whole.height() - height) * 0.45).max(16.0);
            let place = egui::Rect::from_min_size(
                egui::pos2((whole.center().x - width / 2.0).round(), (whole.top() + top).round()),
                vec2(width, 0.0),
            );
            let r = ui.scope_builder(egui::UiBuilder::new().max_rect(place), |ui| {
                ui.vertical_centered(|ui| {
                    widgets::logo(ui, logo, 76.0);
                    ui.add_space(6.0);
                    ui.label(theme::title(ui, title, 24.0));
                    ui.add(egui::Label::new(dim(ui, detail).size(14.0)).wrap());
                });
                ui.add_space(14.0);
                add(ui);
            });
            let now = r.response.rect.height();
            if (now - height).abs() > 0.5 {
                ui.data_mut(|d| d.insert_temp(id, now));
                ui.ctx().request_repaint();
            }
            ui.add_space(16.0);
        });
    });
}

fn pick_vault() -> Option<std::path::PathBuf> {
    rfd::FileDialog::new()
        .set_title("Open SeePass vault")
        .add_filter("SeePass vault", &["seepass"])
        .add_filter("All files", &["*"])
        .pick_file()
}

pub fn setup(ctx: &egui::Context, s: &mut SetupState, shared: &mut Shared) -> Option<Next> {
    if let Some(result) = task::take(&mut s.task) {
        match result {
            Ok(vault) => {
                shared.toast("Vault created");
                return Some(Next::Unlocked(vault));
            }
            Err(e) => s.error = Some(e.to_string()),
        }
    }
    let busy = s.task.is_some();
    let mut next = None;
    let logo = shared.logo.clone();

    let detail = "Choose a master password. It is the only way in: nobody can recover or reset it.";
    column(ctx, &logo, "Create your vault", detail, |ui| {
        // The vault is gone but its automatic copy is here: offer that before anything else.
        if vault::backup_path(&shared.vault_path).is_file() {
            let detail = "The vault file is missing, but its previous version is still here.";
            widgets::card(ui, "Restore your vault", detail, 90.0, |ui| {
                if widgets::button(ui, None, "Restore", Kind::Accent, 0.0).clicked() {
                    match vault::restore_previous(&shared.vault_path) {
                        Ok(()) => next = Some(Next::Locked),
                        Err(e) => s.error = Some(format!("Could not restore it: {e}")),
                    }
                }
            });
            ui.add_space(4.0);
        }
        ui.add_enabled_ui(!busy, |ui| {
            widgets::secret_field(ui, "setup-password", &mut s.password, &mut s.show, "Master password");
            widgets::strength_meter(ui, &s.password);
            let last = widgets::secret_field(ui, "setup-repeat", &mut s.confirm, &mut s.show, "Repeat it");
            let enter = last.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            let detail = "Takes about 2 s to unlock, and guessing takes longer too.";
            widgets::switch_card(ui, "Extra strong", detail, &mut s.strong_kdf);
            widgets::error(ui, &s.error);
            let words = if busy { "One moment…" } else { "Create vault" };
            let create = widgets::button(ui, None, words, Kind::Accent, ui.available_width()).clicked();
            if (create || enter) && !busy {
                if let Some(problem) = strength::master_password_problem(&s.password) {
                    s.error = Some(problem);
                } else if *s.password != *s.confirm {
                    s.error = Some("The passwords do not match.".into());
                } else {
                    s.error = None;
                    let password = s.password.clone();
                    let path = shared.vault_path.clone();
                    let strong = s.strong_kdf;
                    // Tuned to this computer (a ~50 ms measurement), on the worker thread.
                    s.task = Some(Task::spawn(ui.ctx(), move || {
                        let params = if strong { KdfParams::strong() } else { KdfParams::recommended() };
                        Vault::create(path, &password, params)
                    }));
                }
            }
            if widgets::button(ui, None, "Open an existing vault", Kind::Plain, ui.available_width()).clicked() {
                if let Some(path) = pick_vault() {
                    shared.set_vault_path(path);
                    next = Some(Next::Locked);
                }
            }
        });
    });
    next
}

pub fn unlock(ctx: &egui::Context, s: &mut LockState, shared: &mut Shared) -> Option<Next> {
    if let Some(result) = task::take(&mut s.task) {
        match result {
            Ok(vault) => return Some(Next::Unlocked(vault)),
            Err(e) => {
                s.failures += 1;
                s.error = Some(e.to_string());
                s.password.zeroize();
                s.focused = false;
            }
        }
    }
    if !shared.vault_path.exists() {
        return Some(Next::Setup);
    }
    // Debug builds only: auto-unlock for UI development (see docs/architecture.md).
    #[cfg(debug_assertions)]
    let dev_unlock = !std::mem::replace(&mut s.dev_tried, true)
        && std::env::var("SEEPASS_DEV_PASSWORD").is_ok_and(|p| {
            *s.password = p;
            true
        });
    #[cfg(not(debug_assertions))]
    let dev_unlock = false;
    let busy = s.task.is_some();
    let mut next = None;
    let logo = shared.logo.clone();

    column(ctx, &logo, "SeePass", "Your vault is locked.", |ui| {
        ui.add_enabled_ui(!busy, |ui| {
            let r = widgets::secret_field(ui, "unlock-password", &mut s.password, &mut s.show, "Master password");
            if !s.focused && !busy {
                r.request_focus();
                s.focused = true;
            }
            let enter = dev_unlock || (r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)));
            if s.failures > 1 {
                widgets::error(ui, &s.error.as_ref().map(|e| format!("{e} ({} failed attempts)", s.failures)));
            } else {
                widgets::error(ui, &s.error);
            }
            let words = if busy { "Unlocking…" } else { "Unlock" };
            let clicked = widgets::button(ui, None, words, Kind::Accent, ui.available_width()).clicked();
            if (clicked || enter) && !busy && !s.password.is_empty() {
                s.error = None;
                let password = s.password.clone();
                let path = shared.vault_path.clone();
                s.task = Some(Task::spawn(ui.ctx(), move || Vault::unlock(path, &password)));
            }

            let other = shared.vault_path != shared.paths.default_vault;
            let gap = ui.spacing().item_spacing.x;
            let width = if other { (ui.available_width() - gap) / 2.0 } else { ui.available_width() };
            ui.horizontal(|ui| {
                if widgets::button(ui, None, "Open another vault", Kind::Plain, width).clicked() {
                    if let Some(path) = pick_vault() {
                        shared.set_vault_path(path);
                        next = Some(Next::Locked);
                    }
                }
                if other && widgets::button(ui, None, "Use the default vault", Kind::Plain, width).clicked() {
                    let default = shared.paths.default_vault.clone();
                    shared.set_vault_path(default);
                    next = Some(Next::Locked);
                }
            });
        });
        if shared.vault_path != shared.paths.default_vault {
            let path = shared.vault_path.display().to_string();
            ui.vertical_centered(|ui| ui.add(egui::Label::new(dim(ui, path).size(12.5)).truncate()));
        }
        // Keeps the height the same while the spinner comes and goes.
        ui.vertical_centered(|ui| {
            if busy {
                ui.add(egui::Spinner::new().size(18.0).color(theme(ui).accent));
            } else {
                ui.add_space(18.0);
            }
        });
    });
    next
}
