//! egui desktop front end.

mod dialogs;
mod entry;
mod icons;
mod install_prompt;
mod lock;
mod pages;
mod task;
#[cfg(test)]
mod tests;
mod theme;
mod vault_view;
mod widgets;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use eframe::egui;
use seepass::clipboard::ClipboardGuard;
use seepass::settings::{AppPaths, Settings};
use seepass::vault::Vault;
use zeroize::Zeroizing;

pub struct App {
    shared: Shared,
    screen: Screen,
    /// Linux/macOS, started outside the install folder: install / update / just run it.
    install: Option<install_prompt::InstallPrompt>,
}

/// State that outlives any one screen.
pub struct Shared {
    pub paths: AppPaths,
    pub settings: Settings,
    pub vault_path: PathBuf,
    pub clipboard: ClipboardGuard,
    pub logo: Option<egui::TextureHandle>,
    toast: Option<Toast>,
    last_activity: Activity,
    /// The theme that is applied now.
    dark: Option<bool>,
    /// The window, to colour its title bar (Windows).
    window: Option<isize>,
    copied: Copied,
    #[cfg(test)]
    last_copied: Option<String>,
}

/// Text that egui itself wanted to put on the clipboard (Ctrl+C in a field, or on selected text).
type Copied = Arc<Mutex<Vec<Zeroizing<String>>>>;

struct Toast {
    text: String,
    error: bool,
    until: Instant,
}

/// When the user last did something, by two clocks: on Linux the first one stands still while the computer sleeps.
struct Activity {
    steady: Instant,
    wall: SystemTime,
}

impl Activity {
    fn now() -> Self {
        Self { steady: Instant::now(), wall: SystemTime::now() }
    }

    fn idle(&self) -> Duration {
        self.steady.elapsed().max(self.wall.elapsed().unwrap_or_default())
    }
}

enum Screen {
    Setup(lock::SetupState),
    Locked(lock::LockState),
    Unlocked(Box<vault_view::Unlocked>),
}

/// Screen transitions requested by a screen's `show` function.
pub enum Next {
    Setup,
    Locked,
    Unlocked(Vault),
}

impl App {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        vault_override: Option<PathBuf>,
        startup: seepass::install::StartupInfo,
    ) -> Self {
        theme::install_fonts(&cc.egui_ctx);
        let mut app = Self::with_paths(&cc.egui_ctx, AppPaths::discover(), vault_override);
        app.shared.window = theme::window_of(cc);
        app.install = install_prompt::InstallPrompt::new(startup.offer);
        if startup.installed {
            app.shared.toast("SeePass is installed");
        }
        app
    }

    /// Construct without eframe (used by the UI tests). The fonts must be installed already.
    pub fn with_paths(ctx: &egui::Context, paths: AppPaths, vault_override: Option<PathBuf>) -> Self {
        let settings = Settings::load(&paths.settings);
        let vault_path =
            vault_override.or_else(|| settings.vault_path.clone()).unwrap_or_else(|| paths.default_vault.clone());
        let screen = initial_screen(&vault_path);
        let copied = Copied::default();
        catch_copies(ctx, copied.clone());
        let shared = Shared {
            paths,
            settings,
            vault_path,
            clipboard: ClipboardGuard::new(),
            logo: widgets::load_logo(ctx),
            toast: None,
            last_activity: Activity::now(),
            dark: None,
            window: None,
            copied,
            #[cfg(test)]
            last_copied: None,
        };
        Self { shared, screen, install: None }
    }

    /// One frame of the whole app.
    pub fn frame(&mut self, ctx: &egui::Context) {
        self.shared.follow_theme(ctx);

        // Before anything else, and before this frame's input counts as activity: moving the mouse after the
        // computer slept must find the vault locked, not keep it open.
        if let Screen::Unlocked(_) = self.screen {
            let limit = self.shared.settings.auto_lock_secs;
            let minimized = ctx.input(|i| i.viewport().minimized == Some(true));
            if self.shared.settings.lock_on_minimize && minimized {
                self.lock(ctx, "Locked when minimized");
            } else if limit > 0 && self.shared.last_activity.idle() >= Duration::from_secs(limit) {
                self.lock(ctx, "Locked after inactivity");
            }
            // Keep ticking while idle so the auto-lock timer can fire.
            ctx.request_repaint_after(Duration::from_secs(1));
        }
        if ctx.input(|i| !i.events.is_empty() || i.pointer.is_moving()) {
            self.shared.last_activity = Activity::now();
        }

        let copied = std::mem::take(&mut *self.shared.copied.lock().unwrap_or_else(|e| e.into_inner()));
        for text in &copied {
            self.shared.copy_secret("Text", text);
        }
        if let (false, Screen::Unlocked(u)) = (copied.is_empty(), &mut self.screen) {
            u.copy_asked = false;
        }
        if let Some(d) = self.shared.clipboard.tick() {
            ctx.request_repaint_after(d);
        }

        let next = match &mut self.screen {
            Screen::Setup(s) => lock::setup(ctx, s, &mut self.shared),
            Screen::Locked(s) => lock::unlock(ctx, s, &mut self.shared),
            Screen::Unlocked(u) => vault_view::show(ctx, u, &mut self.shared),
        };
        // Above the signature, where there is one.
        let up = if matches!(self.screen, Screen::Unlocked(_)) { 0.0 } else { 28.0 };
        self.shared.show_toast(ctx, up);
        match next {
            Some(Next::Locked) if matches!(self.screen, Screen::Unlocked(_)) => self.lock(ctx, "Vault locked"),
            Some(n) => self.go(ctx, n),
            None => {}
        }
    }

    #[cfg(test)]
    pub fn is_unlocked(&self) -> bool {
        matches!(self.screen, Screen::Unlocked(_))
    }

    /// Pretend the last activity was `by` ago.
    #[cfg(test)]
    pub fn rewind_activity(&mut self, by: Duration) {
        self.shared.last_activity.wall -= by;
    }

    /// What was copied last, by name; also set where a test machine has no clipboard.
    #[cfg(test)]
    pub fn last_copied(&self) -> Option<&str> {
        self.shared.last_copied.as_deref()
    }

    fn go(&mut self, ctx: &egui::Context, next: Next) {
        self.screen = match next {
            Next::Setup => Screen::Setup(Default::default()),
            Next::Locked => Screen::Locked(Default::default()),
            Next::Unlocked(vault) => {
                self.shared.last_activity = Activity::now();
                Screen::Unlocked(Box::new(vault_view::Unlocked::new(vault)))
            }
        };
        // egui remembers what was typed into every field, for undo. None of it may outlive its screen.
        ctx.memory_mut(|m| m.data.remove_by_type::<egui::text_edit::TextEditState>());
        ctx.request_repaint();
    }

    fn lock(&mut self, ctx: &egui::Context, reason: &str) {
        let kept = self.keep_draft();
        // Dropping the Unlocked screen drops the Vault, which zeroizes the key
        // and every entry.
        self.shared.clipboard.clear_if_ours();
        self.go(ctx, Next::Locked);
        match kept {
            None => self.shared.toast(reason),
            Some(Ok(())) => self.shared.toast(format!("{reason}. Your unsaved changes are kept as a draft entry.")),
            Some(Err(e)) => self.shared.error(format!("{reason}. Your unsaved changes could not be kept: {e}")),
        }
    }

    /// Unsaved changes in the editor go into the vault as an entry of their own before the vault closes.
    fn keep_draft(&mut self) -> Option<seepass::Result<()>> {
        match &mut self.screen {
            Screen::Unlocked(u) => u.keep_draft(),
            _ => None,
        }
    }
}

fn initial_screen(vault_path: &std::path::Path) -> Screen {
    if vault_path.exists() {
        Screen::Locked(Default::default())
    } else {
        Screen::Setup(Default::default())
    }
}

/// Everything egui copies goes through [`ClipboardGuard`] like the Copy buttons: out of the clipboard history, and
/// cleared after the time in the settings. Runs after egui's own callback for selected text.
fn catch_copies(ctx: &egui::Context, copied: Copied) {
    let catch = move |ctx: &egui::Context| {
        let mut caught = Vec::new();
        ctx.output_mut(|o| {
            o.commands.retain_mut(|c| match c {
                egui::OutputCommand::CopyText(text) => {
                    caught.push(Zeroizing::new(std::mem::take(text)));
                    false
                }
                _ => true,
            });
        });
        if !caught.is_empty() {
            copied.lock().unwrap_or_else(|e| e.into_inner()).extend(caught);
            ctx.request_repaint();
        }
    };
    ctx.on_end_pass("seepass-copies", Arc::new(catch));
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(prompt) = &mut self.install {
            self.shared.follow_theme(ctx);
            match prompt.show(ctx, &self.shared.logo) {
                install_prompt::PromptResult::Open => {}
                install_prompt::PromptResult::Close => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                install_prompt::PromptResult::JustRun => self.install = None,
            }
            return;
        }
        self.frame(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // Nobody is left to tell when this fails.
        let _ = self.keep_draft();
    }
}

impl Shared {
    pub fn toast(&mut self, text: impl Into<String>) {
        self.toast = Some(Toast { text: text.into(), error: false, until: Instant::now() + Duration::from_secs(4) });
    }

    pub fn error(&mut self, text: impl Into<String>) {
        self.toast = Some(Toast { text: text.into(), error: true, until: Instant::now() + Duration::from_secs(8) });
    }

    fn show_toast(&mut self, ctx: &egui::Context, up: f32) {
        let Some(t) = &self.toast else { return };
        match t.until.checked_duration_since(Instant::now()) {
            Some(left) => {
                widgets::notice(ctx, "toast", &t.text, t.error, None, up);
                ctx.request_repaint_after(left);
            }
            None => self.toast = None,
        }
    }

    pub fn has_toast(&self) -> bool {
        self.toast.is_some()
    }

    /// Apply the chosen theme when it, or the system's, has changed.
    fn follow_theme(&mut self, ctx: &egui::Context) {
        let system = ctx.system_theme().filter(|_| self.settings.follow_system);
        let dark = system.map_or(self.settings.dark_mode, |t| t == egui::Theme::Dark);
        if self.dark != Some(dark) {
            self.dark = Some(dark);
            theme::apply(ctx, dark);
            if let Some(w) = self.window {
                theme::colour_title_bar(w, dark);
            }
        }
    }

    /// Time until auto-lock fires, or `None` when auto-lock is off.
    pub fn auto_lock_remaining(&self) -> Option<Duration> {
        let limit = self.settings.auto_lock_secs;
        (limit > 0).then(|| Duration::from_secs(limit).saturating_sub(self.last_activity.idle()))
    }

    pub fn save_settings(&mut self) {
        if let Err(e) = self.settings.save(&self.paths.settings) {
            self.error(format!("Could not save settings: {e}"));
        }
    }

    /// Copy a secret, scheduling a clipboard wipe per the user's setting.
    pub fn copy_secret(&mut self, what: &str, text: &str) {
        #[cfg(test)]
        {
            self.last_copied = Some(what.to_owned());
        }
        let secs = self.settings.clipboard_clear_secs;
        let clear = (secs > 0).then(|| Duration::from_secs(secs));
        match self.clipboard.copy(text, clear) {
            Ok(()) if secs > 0 => self.toast(format!("{what} copied. The clipboard is cleared in {secs} s")),
            Ok(()) => self.toast(format!("{what} copied")),
            Err(e) => self.error(format!("Copying failed: {e}")),
        }
    }

    /// Point the app at a different vault file and remember the choice.
    pub fn set_vault_path(&mut self, path: PathBuf) {
        self.settings.vault_path = (path != self.paths.default_vault).then(|| path.clone());
        self.vault_path = path;
        self.save_settings();
    }
}
