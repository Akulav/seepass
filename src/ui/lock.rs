//! First-run setup and the lock screen.

use eframe::egui::{self, RichText};
use seepass::crypto::KdfParams;
use seepass::strength;
use seepass::vault::Vault;
use zeroize::Zeroizing;

use super::task::{self, Task};
use super::widgets;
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

/// Centred card used by both screens: logo, title and subtitle centred at the top, then the form.
fn card(
    ctx: &egui::Context,
    logo: Option<egui::TextureHandle>,
    title: &str,
    subtitle: &str,
    add: impl FnOnce(&mut egui::Ui),
) {
    egui::CentralPanel::default().show(ctx, |ui| {
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let width = 420.0_f32.min(ui.available_width() - 16.0);
            ui.add_space((ui.available_height() * 0.12).max(24.0));
            widgets::centered(ui, width, |ui| {
                let p = widgets::pal(ui);
                egui::Frame::new()
                    .fill(p.surface)
                    .stroke(egui::Stroke::new(1.0_f32, p.border))
                    .corner_radius(egui::CornerRadius::same(widgets::R_CARD))
                    .shadow(ui.visuals().window_shadow)
                    .inner_margin(egui::Margin::same(32))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.vertical_centered(|ui| {
                            widgets::logo(ui, &logo, 64.0);
                            ui.add_space(6.0);
                            ui.label(RichText::new(title).size(22.0).strong().color(p.text));
                            ui.add(egui::Label::new(RichText::new(subtitle).color(p.muted)).wrap());
                        });
                        ui.add_space(14.0);
                        add(ui);
                    });
            });
            ui.add_space(16.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("SeePass · offline password manager").small().color(widgets::pal(ui).muted));
            });
        });
    });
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

    let subtitle = "Choose a master password. It is the only way to open your vault - it cannot be recovered or reset.";
    card(ctx, shared.logo.clone(), "Create your vault", subtitle, |ui| {
        widgets::secret_field(ui, &mut s.password, &mut s.show, "Master password");
        widgets::strength_meter(ui, &s.password);
        let enter = widgets::secret_field(ui, &mut s.confirm, &mut s.show, "Repeat master password").lost_focus()
            && ui.input(|i| i.key_pressed(egui::Key::Enter));
        ui.checkbox(&mut s.strong_kdf, "Extra-strong key derivation (about 2 s to unlock)");
        widgets::error_label(ui, &s.error);

        ui.add_space(6.0);
        let w = ui.available_width();
        let create = ui.add_enabled_ui(!busy, |ui| widgets::primary(ui, "Create vault", w)).inner;
        busy_line(ui, busy);
        if (create.clicked() || enter) && !busy {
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

        ui.add_space(10.0);
        widgets::divider(ui);
        ui.add_space(6.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new("Already have a vault?").small().color(widgets::pal(ui).muted));
        });
        let w = ui.available_width();
        if ui.add_enabled_ui(!busy, |ui| widgets::button(ui, "Open existing vault file...", w)).inner.clicked() {
            if let Some(path) = rfd::FileDialog::new()
                .set_title("Open SeePass vault")
                .add_filter("SeePass vault", &["seepass"])
                .add_filter("All files", &["*"])
                .pick_file()
            {
                shared.set_vault_path(path);
                next = Some(Next::Locked);
            }
        }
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
                s.password.clear();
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

    card(ctx, shared.logo.clone(), "Welcome back", "Enter your master password to unlock.", |ui| {
        let resp = widgets::secret_field(ui, &mut s.password, &mut s.show, "Master password");
        if !s.focused {
            resp.request_focus();
            s.focused = true;
        }
        let enter = dev_unlock || (resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
        if s.failures > 1 {
            widgets::error_label(ui, &s.error.as_ref().map(|e| format!("{e} ({} failed attempts)", s.failures)));
        } else {
            widgets::error_label(ui, &s.error);
        }
        ui.add_space(6.0);
        let w = ui.available_width();
        let clicked = ui.add_enabled_ui(!busy, |ui| widgets::primary(ui, "Unlock", w)).inner.clicked();
        busy_line(ui, busy);
        if (clicked || enter) && !busy && !s.password.is_empty() {
            s.error = None;
            let password = s.password.clone();
            let path = shared.vault_path.clone();
            s.task = Some(Task::spawn(ui.ctx(), move || Vault::unlock(path, &password)));
        }

        ui.add_space(10.0);
        widgets::divider(ui);
        ui.add_space(6.0);
        let two = shared.vault_path != shared.paths.default_vault;
        let gap = ui.spacing().item_spacing.x;
        let bw = if two { (ui.available_width() - gap) / 2.0 } else { ui.available_width() };
        ui.add_enabled_ui(!busy, |ui| {
            ui.horizontal(|ui| {
                if widgets::button(ui, "Open a different vault...", bw).clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .set_title("Open SeePass vault")
                        .add_filter("SeePass vault", &["seepass"])
                        .add_filter("All files", &["*"])
                        .pick_file()
                    {
                        shared.set_vault_path(path);
                        *s = LockState::default();
                    }
                }
                if two && widgets::button(ui, "Use default vault", bw).clicked() {
                    let default = shared.paths.default_vault.clone();
                    shared.set_vault_path(default);
                    *s = LockState::default();
                    next = Some(Next::Locked);
                }
            })
        });
    });
    next
}

/// "Deriving key..." with a spinner, centred, while the worker runs.
fn busy_line(ui: &mut egui::Ui, busy: bool) {
    if busy {
        ui.vertical_centered(|ui| {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new("Deriving key...").color(widgets::pal(ui).muted));
            });
        });
    }
}
