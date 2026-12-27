//! Linux/macOS, started outside the install folder: install into a folder of the user's choice,
//! update the installed copy, or just run this one.

use eframe::egui;
use seepass::install::{self, Offer};

use super::theme::dim;
use super::widgets::{self, Field, Kind};

pub enum PromptResult {
    Open,
    /// Installed (or updated) and the installed copy started: close this window.
    Close,
    /// "Just run it".
    JustRun,
}

pub struct InstallPrompt {
    offer: Offer,
    dir: String,
    error: Option<String>,
}

impl InstallPrompt {
    pub fn new(offer: Offer) -> Option<Self> {
        let dir = match &offer {
            Offer::None => return None,
            Offer::Install { suggested } => suggested.display().to_string(),
            Offer::Update { root, .. } => root.display().to_string(),
        };
        Some(Self { offer, dir, error: None })
    }

    pub fn show(&mut self, ctx: &egui::Context, logo: &Option<egui::TextureHandle>) -> PromptResult {
        let mut result = PromptResult::Open;
        let updating = matches!(self.offer, Offer::Update { .. });
        let (title, detail) = match &self.offer {
            Offer::Update { root, installed } => {
                let from = installed.as_deref().map_or("An older version".into(), |v| format!("Version {v}"));
                let (root, new) = (root.display(), install::CURRENT_VERSION);
                let text = format!("{from} is in {root}. Update it to {new}? Your vault and settings stay.");
                ("Update SeePass", text)
            }
            _ => {
                let text = "SeePass and everything it keeps go into one folder: the vault, its copy, the settings.";
                ("Install SeePass", text.to_string())
            }
        };
        super::lock::column(ctx, logo, title, &detail, |ui| {
            if !updating {
                let width = ui.available_width();
                let field = Field::new(ui, "install-folder", "Folder");
                if field.show(ui, &mut self.dir, width).changed() {
                    self.error = None;
                }
                let extras = if cfg!(target_os = "macos") {
                    "Creates SeePass.app in this folder."
                } else {
                    "Also adds a menu entry and the seepass command."
                };
                ui.label(dim(ui, extras));
            }
            widgets::error(ui, &self.error);
            let words = if updating { "Update" } else { "Install" };
            if widgets::button(ui, None, words, Kind::Accent, ui.available_width()).clicked() {
                let r = match &self.offer {
                    Offer::Update { root, .. } => install::install_and_launch(root, &[]),
                    _ => install::parse_install_dir(&self.dir)
                        .and_then(|d| install::install_and_launch(&d, &["--installed"])),
                };
                match r {
                    Ok(()) => result = PromptResult::Close,
                    Err(e) => self.error = Some(e),
                }
            }
            if widgets::button(ui, None, "Just run it", Kind::Plain, ui.available_width()).clicked() {
                result = PromptResult::JustRun;
            }
        });
        result
    }
}
