//! Modal dialogs: delete, discard, change password, backups, strengthen, delete the vault.

use std::path::{Path, PathBuf};

use eframe::egui::{self, Key};
use seepass::crypto::{self, KdfParams, MasterKey};
use seepass::strength;
use seepass::vault::{self, Vault, VaultData};
use seepass::{Error, Result};
use zeroize::Zeroizing;

use super::task::{self, Task};
use super::theme::{dim, theme, title};
use super::vault_view::{Nav, Unlocked};
use super::widgets::{self, Field, Kind};
use super::{Next, Shared};

pub enum Dialog {
    ConfirmDelete {
        id: String,
        title: String,
    },
    /// The editor has unsaved changes and the user tried to leave it.
    DiscardChanges(Nav),
    ChangePassword {
        form: PasswordForm,
        task: Option<Task<Result<MasterKey>>>,
    },
    ExportBackup {
        path: PathBuf,
        form: PasswordForm,
        task: Option<Task<Result<()>>>,
    },
    ImportBackup {
        path: PathBuf,
        form: PasswordForm,
        task: Option<Task<Result<VaultData>>>,
    },
    DestroyVault {
        typed: String,
    },
    /// Re-key with the same master password and key-derivation settings tuned to this computer.
    Strengthen {
        form: PasswordForm,
        task: Option<Task<Result<MasterKey>>>,
    },
}

#[derive(Default)]
pub struct PasswordForm {
    current: Zeroizing<String>,
    new: Zeroizing<String>,
    confirm: Zeroizing<String>,
    show: bool,
    strong: bool,
    error: Option<String>,
}

impl PasswordForm {
    fn problem(&self) -> Option<String> {
        strength::master_password_problem(&self.new)
            .or_else(|| (*self.new != *self.confirm).then(|| "The passwords do not match.".into()))
    }
}

impl Dialog {
    pub fn change_password() -> Self {
        Dialog::ChangePassword { form: PasswordForm::default(), task: None }
    }

    pub fn strengthen() -> Self {
        Dialog::Strengthen { form: PasswordForm::default(), task: None }
    }

    fn busy(&self) -> bool {
        match self {
            Dialog::ChangePassword { task, .. } | Dialog::Strengthen { task, .. } => task.is_some(),
            Dialog::ExportBackup { task, .. } => task.is_some(),
            Dialog::ImportBackup { task, .. } => task.is_some(),
            _ => false,
        }
    }
}

fn files() -> rfd::FileDialog {
    rfd::FileDialog::new().add_filter("SeePass vault", &["seepass"])
}

/// Ask for a backup file, then open the import dialog for it.
pub fn pick_import(u: &mut Unlocked) {
    if let Some(path) = files().add_filter("All files", &["*"]).set_title("Import SeePass backup").pick_file() {
        u.dialog = Some(Dialog::ImportBackup { path, form: PasswordForm::default(), task: None });
    }
}

/// Ask where the backup goes, then open the export dialog for it.
pub fn pick_export(u: &mut Unlocked, shared: &mut Shared) {
    let ask = files().set_title("Export encrypted backup").set_file_name("seepass-backup.seepass");
    if let Some(path) = ask.save_file() {
        if vault::is_own_file(u.vault.path(), &path) {
            shared.error("That is the vault itself. Choose another name for the backup.");
        } else {
            u.dialog = Some(Dialog::ExportBackup { path, form: PasswordForm::default(), task: None });
        }
    }
}

/// Check the password against the vault on the disk, then derive a new key. Slow: for a worker thread.
fn new_key(vault: &Path, current: &str, new: &str, strong: bool) -> Result<MasterKey> {
    crypto::open(current, &std::fs::read(vault)?).map_err(|e| match e {
        Error::Decrypt => Error::WrongPassword,
        other => other,
    })?;
    MasterKey::derive_new(new, if strong { KdfParams::strong() } else { KdfParams::recommended() })
}

/// The buttons at the bottom right. `Some(true)` for the main one, `Some(false)` for "Cancel".
fn buttons(ui: &mut egui::Ui, main: &str, kind: Kind, cancel: &str, enabled: bool, busy: bool) -> Option<bool> {
    let mut pressed = None;
    ui.add_space(6.0);
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), widgets::CONTROL),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            ui.add_enabled_ui(enabled && !busy, |ui| {
                if widgets::button(ui, None, main, kind, 0.0).clicked() {
                    pressed = Some(true);
                }
            });
            ui.add_enabled_ui(!busy, |ui| {
                if widgets::button(ui, None, cancel, Kind::Plain, 0.0).clicked() {
                    pressed = Some(false);
                }
            });
            if busy {
                ui.add(egui::Spinner::new().size(18.0).color(theme(ui).accent));
            }
        },
    );
    pressed
}

fn heading(ui: &mut egui::Ui, text: &str) {
    ui.label(title(ui, text, 18.0));
}

fn words(ui: &mut egui::Ui, text: &str) {
    ui.add(egui::Label::new(dim(ui, text)).wrap());
}

/// A password field of a dialog. True when Enter was pressed in it.
fn secret(ui: &mut egui::Ui, id: &str, text: &mut String, show: &mut bool, hint: &str) -> bool {
    let r = widgets::secret_field(ui, ("dialog", id), text, show, hint);
    r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
}

pub fn show(ctx: &egui::Context, u: &mut Unlocked, shared: &mut Shared) -> Option<Next> {
    let dialog = u.dialog.as_mut()?;
    let mut close = false;
    let mut next = None;
    let mut after: Option<Nav> = None;
    let busy = dialog.busy();

    let frame = egui::Frame::window(&ctx.style()).inner_margin(egui::Margin::same(22));
    let modal = egui::Modal::new(egui::Id::new("dialog")).frame(frame).show(ctx, |ui| {
        ui.set_width(400.0);
        match dialog {
            Dialog::ConfirmDelete { id, title } => {
                heading(ui, "Delete this entry?");
                words(ui, &format!("“{title}” is removed from the vault. You can undo it for a few seconds."));
                let pressed = buttons(ui, "Delete entry", Kind::Danger, "Cancel", true, false);
                // Enter means "Delete" only while no button is reached with Tab: on "Cancel" it must cancel.
                let enter = ui.memory(|m| m.focused().is_none()) && ui.input(|i| i.key_pressed(Key::Enter));
                if pressed == Some(true) || enter {
                    match u.vault.remove(id) {
                        Ok(Some(entry)) => {
                            u.undo = Some((entry, std::time::Instant::now()));
                            after = Some(Nav::Select(None));
                        }
                        Ok(None) => {}
                        Err(e) => shared.error(format!("Could not delete it: {e}")),
                    }
                    close = true;
                }
                close |= pressed.is_some();
            }

            Dialog::DiscardChanges(nav) => {
                heading(ui, "Discard changes?");
                words(ui, "This entry has changes that are not saved.");
                let pressed = buttons(ui, "Discard", Kind::Danger, "Keep editing", true, false);
                if pressed == Some(true) {
                    after = Some(nav.clone());
                }
                close = pressed.is_some();
            }

            Dialog::ChangePassword { form, task } => {
                if let Some(result) = task::take(task) {
                    match result.and_then(|key| u.vault.set_key(key)) {
                        Ok(()) => {
                            shared.toast("Master password changed");
                            close = true;
                        }
                        Err(e) => form.error = Some(e.to_string()),
                    }
                }
                heading(ui, "Change the master password");
                ui.add_enabled_ui(!busy, |ui| {
                    secret(ui, "current", &mut form.current, &mut form.show, "Current master password");
                    secret(ui, "new", &mut form.new, &mut form.show, "New master password");
                    widgets::strength_meter(ui, &form.new);
                    let enter = secret(ui, "repeat", &mut form.confirm, &mut form.show, "Repeat the new one");
                    let names = ["Normal", "Extra strong"];
                    let mut strong = usize::from(form.strong);
                    ui.horizontal(|ui| {
                        widgets::choice(ui, &names, &mut strong, 104.0);
                        ui.label(dim(ui, if form.strong { "About 2 s to unlock" } else { "Under 1 s to unlock" }));
                    });
                    form.strong = strong == 1;
                    widgets::error(ui, &form.error);
                    let pressed = buttons(ui, "Change", Kind::Accent, "Cancel", true, busy);
                    if (pressed == Some(true) || enter) && !busy {
                        form.error = form.problem();
                        if form.error.is_none() {
                            let path = u.vault.path().to_path_buf();
                            let (current, new, strong) = (form.current.clone(), form.new.clone(), form.strong);
                            *task = Some(Task::spawn(ui.ctx(), move || new_key(&path, &current, &new, strong)));
                        }
                    }
                    close |= pressed == Some(false);
                });
            }

            Dialog::Strengthen { form, task } => {
                if let Some(result) = task::take(task) {
                    match result.and_then(|key| u.vault.set_key(key)) {
                        Ok(()) => {
                            shared.toast(format!("Protected with {} now", u.vault.kdf_params().describe()));
                            close = true;
                        }
                        Err(e) => form.error = Some(e.to_string()),
                    }
                }
                heading(ui, "Stronger protection");
                words(
                    ui,
                    "The vault is encrypted again, with the same master password. Unlocking takes a little longer, \
                     guessing the password much longer.",
                );
                let enter = secret(ui, "current", &mut form.current, &mut form.show, "Master password");
                widgets::error(ui, &form.error);
                let ready = !form.current.is_empty();
                let pressed = buttons(ui, "Strengthen", Kind::Accent, "Cancel", ready, busy);
                if (pressed == Some(true) || enter) && ready && !busy {
                    let (path, password) = (u.vault.path().to_path_buf(), form.current.clone());
                    form.error = None;
                    *task = Some(Task::spawn(ui.ctx(), move || new_key(&path, &password, &password, false)));
                }
                close |= pressed == Some(false);
            }

            Dialog::ExportBackup { path, form, task } => {
                if let Some(result) = task::take(task) {
                    match result {
                        Ok(()) => {
                            shared.toast("Backup saved");
                            close = true;
                        }
                        Err(e) => form.error = Some(e.to_string()),
                    }
                }
                heading(ui, "Export a backup");
                words(ui, &path.display().to_string());
                words(ui, "Choose a password for it. You need it to open the backup.");
                secret(ui, "new", &mut form.new, &mut form.show, "Backup password");
                widgets::strength_meter(ui, &form.new);
                let enter = secret(ui, "repeat", &mut form.confirm, &mut form.show, "Repeat it");
                widgets::error(ui, &form.error);
                let pressed = buttons(ui, "Export", Kind::Accent, "Cancel", true, busy);
                if (pressed == Some(true) || enter) && !busy {
                    form.error = form.problem();
                    if form.error.is_none() {
                        let (dest, password, data) = (path.clone(), form.new.clone(), u.vault.snapshot());
                        let own = u.vault.kdf_params();
                        *task = Some(Task::spawn(ui.ctx(), move || {
                            // An old vault's cheap settings are no reason for a weak backup.
                            let tuned = KdfParams::recommended();
                            let params = if own.at_least(tuned) { own } else { tuned };
                            vault::write_backup(&dest, &password, params, &data)
                        }));
                    }
                }
                close |= pressed == Some(false);
            }

            Dialog::ImportBackup { path, form, task } => {
                if let Some(result) = task::take(task) {
                    match result.and_then(|data| u.vault.merge(data)) {
                        Ok(r) => {
                            let (new, newer, same) = (r.added, r.updated, r.unchanged);
                            shared.toast(format!("Imported: {new} new, {newer} updated, {same} unchanged"));
                            close = true;
                        }
                        Err(Error::Decrypt) => {
                            form.error = Some("Wrong password for this backup, or the file is damaged.".into());
                        }
                        Err(e) => form.error = Some(e.to_string()),
                    }
                }
                heading(ui, "Import");
                words(ui, &path.display().to_string());
                let enter = secret(ui, "current", &mut form.current, &mut form.show, "Password of the backup");
                widgets::error(ui, &form.error);
                let ready = !form.current.is_empty();
                let pressed = buttons(ui, "Import", Kind::Accent, "Cancel", ready, busy);
                if (pressed == Some(true) || enter) && ready && !busy {
                    let (src, password) = (path.clone(), form.current.clone());
                    form.error = None;
                    *task = Some(Task::spawn(ui.ctx(), move || Vault::read_backup(&src, &password)));
                }
                close |= pressed == Some(false);
            }

            Dialog::DestroyVault { typed } => {
                heading(ui, "Delete this vault?");
                words(
                    ui,
                    "The vault file and its previous version are deleted for good. Without a backup, all entries \
                     are gone. Type DELETE to go on.",
                );
                let width = ui.available_width();
                Field::new(ui, "destroy", "DELETE").show(ui, typed, width);
                let pressed = buttons(ui, "Delete vault", Kind::Danger, "Cancel", typed == "DELETE", false);
                if pressed == Some(true) {
                    match vault::destroy(u.vault.path()) {
                        Ok(()) => {
                            shared.toast("Vault deleted");
                            next = Some(Next::Setup);
                        }
                        Err(e) => shared.error(format!("Could not delete it: {e}")),
                    }
                }
                close = pressed.is_some();
            }
        }
    });

    // Escape or a click outside closes the dialog, except while work is running.
    let running = u.dialog.as_ref().is_some_and(Dialog::busy);
    if close || (modal.should_close() && !running) {
        u.dialog = None;
        // What was typed into its fields goes with it.
        if u.editor.is_none() {
            ctx.memory_mut(|m| m.data.remove_by_type::<egui::text_edit::TextEditState>());
        }
    }
    if let Some(nav) = after {
        u.apply(nav);
    }
    next
}
