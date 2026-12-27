//! The pages next to the list: generator, vault and backup, settings, about. Cards, as in Fast Apps.

use eframe::egui::{self, vec2, CornerRadius, RichText};
use seepass::crypto::KdfParams;
use seepass::generator as random;
use seepass::vault;

use super::dialogs::{self, Dialog};
use super::icons::Icon;
use super::theme::{dim, theme, title};
use super::vault_view::{shortcut, Page, Unlocked, SHORTCUTS};
use super::widgets::{self, Kind};
use super::Shared;

pub fn generator(ui: &mut egui::Ui, u: &mut Unlocked, shared: &mut Shared) {
    let t = theme(ui);
    let (mut copy, mut again, mut use_it) = (false, false, false);
    let editing = u.editor.is_some();
    widgets::page(ui, "Generator", |ui| {
        let g = &mut u.generator;
        let before = g.opts;
        egui::Frame::new()
            .fill(t.surface)
            .corner_radius(CornerRadius::same(widgets::R_CARD))
            .inner_margin(egui::Margin::same(16))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.allocate_ui_with_layout(
                    vec2(ui.available_width(), 54.0),
                    egui::Layout::centered_and_justified(egui::Direction::TopDown),
                    |ui| {
                        let words = if g.output.is_empty() { "Choose at least one kind below" } else { &g.output };
                        let text = RichText::new(words).monospace().size(18.0).color(t.text);
                        ui.add(egui::Label::new(text).wrap().selectable(true));
                    },
                );
                let bits = g.opts.entropy_bits();
                let score = match bits as u32 {
                    0..=39 => 0,
                    40..=59 => 2,
                    _ => 4,
                };
                widgets::bar(ui, bits as f32 / 128.0, widgets::score_ink(&t, score));
                ui.horizontal(|ui| {
                    ui.label(dim(ui, format!("{bits:.0} bits of entropy")));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_enabled_ui(!g.output.is_empty(), |ui| {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if editing {
                                    use_it = widgets::button(ui, None, "Use in entry", Kind::Accent, 0.0).clicked();
                                }
                                let kind = if editing { Kind::Plain } else { Kind::Accent };
                                copy = widgets::button(ui, Some(Icon::Copy), "Copy", kind, 0.0).clicked();
                                again = widgets::button(ui, Some(Icon::Refresh), "Another", Kind::Plain, 0.0).clicked();
                            });
                        });
                    });
                });
            });

        let length = format!("{} characters", g.opts.length);
        let room = (ui.available_width() * 0.5).min(300.0);
        widgets::card(ui, "Length", &length, room, |ui| {
            ui.spacing_mut().slider_width = room - 10.0;
            ui.spacing_mut().interact_size.y = 20.0;
            let range = random::MIN_LENGTH..=random::MAX_LENGTH;
            ui.add(egui::Slider::new(&mut g.opts.length, range).show_value(false).logarithmic(true));
        });
        widgets::switch_card(ui, "Small letters", "a to z", &mut g.opts.lowercase);
        widgets::switch_card(ui, "Capital letters", "A to Z", &mut g.opts.uppercase);
        widgets::switch_card(ui, "Digits", "0 to 9", &mut g.opts.digits);
        widgets::switch_card(ui, "Symbols", "! @ # $ % and others", &mut g.opts.symbols);
        let detail = "Leaves out I l 1 O 0 o and the like, for passwords you have to type.";
        widgets::switch_card(ui, "No look-alikes", detail, &mut g.opts.avoid_ambiguous);
        if again || g.opts != before {
            g.output = random::generate(&g.opts).unwrap_or_default();
        }
    });
    if copy {
        shared.copy_secret("Password", &u.generator.output);
    }
    if let (true, Some(ed)) = (use_it, u.editor.as_mut()) {
        ed.set_password(&u.generator.output);
        u.page = Page::Entries;
    }
}

pub fn vault(ui: &mut egui::Ui, u: &mut Unlocked, shared: &mut Shared) {
    widgets::page(ui, "Vault and backup", |ui| {
        let detail = "Saves a copy of the vault, encrypted with a password you choose for it.";
        widgets::card(ui, "Export a backup", detail, 100.0, |ui| {
            if widgets::button(ui, None, "Export", Kind::Accent, 90.0).clicked() {
                dialogs::pick_export(u, shared);
            }
        });
        let detail = "Adds what is in a backup or another vault. For entries in both, the newer one stays.";
        widgets::card(ui, "Import", detail, 100.0, |ui| {
            if widgets::button(ui, None, "Import", Kind::Plain, 90.0).clicked() {
                dialogs::pick_import(u);
            }
        });

        let detail = "Nobody can recover it. The previous version of the vault is re-encrypted too.";
        widgets::card(ui, "Master password", detail, 100.0, |ui| {
            if widgets::button(ui, None, "Change", Kind::Plain, 90.0).clicked() {
                u.dialog = Some(Dialog::change_password());
            }
        });
        // Vaults made on a slower computer (or by an older version) keep their original,
        // cheaper settings until re-keyed. Offer to bring them up to what this one can do.
        let now = u.vault.kdf_params();
        let tuned = KdfParams::recommended();
        if now.at_least(tuned) {
            let detail = format!("Argon2id with {}: every guess at your password costs that much.", now.describe());
            widgets::card(ui, "Protection", &detail, 0.0, |_| {});
        } else {
            let detail = format!("This computer can do {} instead of {}.", tuned.describe(), now.describe());
            widgets::card(ui, "Stronger protection", &detail, 110.0, |ui| {
                if widgets::button(ui, None, "Strengthen", Kind::Accent, 100.0).clicked() {
                    u.dialog = Some(Dialog::strengthen());
                }
            });
        }

        let copy = vault::backup_path(u.vault.path());
        let copy = copy.file_name().unwrap_or_default().to_string_lossy();
        let detail = format!("{}\nThe version before the last change is next to it: {copy}", u.vault.path().display());
        widgets::card(ui, "Vault file", &detail, 0.0, |_| {});
        let detail = "Removes the vault file and its previous version. Without a backup, everything is gone.";
        widgets::card(ui, "Delete this vault", detail, 100.0, |ui| {
            if widgets::button(ui, None, "Delete", Kind::Danger, 90.0).clicked() {
                u.dialog = Some(Dialog::DestroyVault { typed: String::new() });
            }
        });
    });
}

pub fn settings(ui: &mut egui::Ui, _u: &mut Unlocked, shared: &mut Shared) {
    widgets::page(ui, "Settings", |ui| {
        let s = &mut shared.settings;
        let mut changed = false;
        let mut chosen = if s.follow_system { 0 } else { 1 + usize::from(s.dark_mode) };
        widgets::card(ui, "Theme", "System follows Windows or your desktop.", 3.0 * 76.0, |ui| {
            changed |= widgets::choice(ui, &["System", "Light", "Dark"], &mut chosen, 76.0);
        });
        if changed {
            s.follow_system = chosen == 0;
            if chosen > 0 {
                s.dark_mode = chosen == 2;
            }
        }

        let detail = "Minimizing the window locks the vault and clears a copied password.";
        changed |= widgets::switch_card(ui, "Lock when minimized", detail, &mut s.lock_on_minimize);

        let detail = "Without keyboard or mouse for this long, the vault locks by itself.";
        widgets::card(ui, "Lock after", detail, 168.0, |ui| {
            let steps = [60, 120, 300, 600, 900, 1800, 3600, 7200, 14_400, 0];
            let show = |v: u64| match v {
                0 => "Never".into(),
                v if v >= 3600 && v % 3600 == 0 => format!("{} h", v / 3600),
                v if v >= 60 => format!("{} min", v / 60),
                v => format!("{v} s"),
            };
            changed |= widgets::stepper(ui, "Lock after", &mut s.auto_lock_secs, &steps, show);
        });
        let detail = "What you copied is removed again, unless you copied something else since.";
        widgets::card(ui, "Clear the clipboard after", detail, 168.0, |ui| {
            let steps = [5, 10, 20, 30, 60, 120, 300, 600, 0];
            let show = |v: u64| if v == 0 { "Never".into() } else { format!("{v} s") };
            changed |= widgets::stepper(ui, "Clear the clipboard after", &mut s.clipboard_clear_secs, &steps, show);
        });
        if changed {
            shared.save_settings();
        }
    });
}

pub fn about(ui: &mut egui::Ui, shared: &mut Shared) {
    widgets::page(ui, "About", |ui| {
        ui.horizontal(|ui| {
            widgets::logo(ui, &shared.logo, 88.0);
            ui.add_space(12.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.add_space(6.0);
                ui.label(title(ui, "SeePass", 24.0));
                ui.label(dim(ui, format!("Version {}", seepass::VERSION)).size(14.0));
                widgets::signature(ui, 15.0);
            });
        });
        ui.add_space(8.0);
        let detail =
            "SeePass never goes online: no cloud, no account, no telemetry. To update it, run a newer download.";
        widgets::card(ui, "Your passwords, on your disk", detail, 0.0, |_| {});
        let detail = "Argon2id turns your master password into the key, XChaCha20-Poly1305 encrypts the vault.";
        widgets::card(ui, "How it is protected", detail, 0.0, |_| {});

        let t = theme(ui);
        egui::Frame::new()
            .fill(t.surface)
            .corner_radius(CornerRadius::same(widgets::R_CARD))
            .inner_margin(egui::Margin::symmetric(16, 13))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(title(ui, "Keys", 14.0));
                ui.spacing_mut().interact_size.y = 20.0;
                let column = (ui.available_width() - 40.0) / 2.0;
                for pair in SHORTCUTS.chunks(2) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 40.0;
                        for (what, key) in pair {
                            shortcut(ui, what, key, column);
                        }
                    });
                }
            });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            for (name, kind, url) in [
                ("Akulav on GitHub", Kind::Accent, "https://github.com/Akulav"),
                ("Project page", Kind::Plain, "https://github.com/Akulav/seepass"),
            ] {
                if widgets::button(ui, None, name, kind, 0.0).on_hover_text("Opens your browser").clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                }
            }
        });
    });
}
