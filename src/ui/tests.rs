//! Headless UI tests: drive the real app through egui's accessibility tree.
//!
//! These need no window or GPU. Set `SEEPASS_UI_SNAPSHOTS=<dir>` to also render
//! each step to a PNG with wgpu (needs a GPU or a software adapter), which is
//! how the screenshots in the docs are made:
//!
//! ```sh
//! SEEPASS_UI_SNAPSHOTS=target/ui cargo test --bin seepass ui::tests -- --test-threads=1
//! ```

use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use seepass::crypto::KdfParams;
use seepass::settings::AppPaths;
use seepass::vault::{Entry, Vault};

use super::App;

const MASTER: &str = "ui-test-master-password-42";

struct Fixture {
    _dir: tempfile::TempDir,
    paths: AppPaths,
}

fn fixture(entries: &[(&str, &str, &str, bool)]) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let paths =
        AppPaths { default_vault: dir.path().join("vault.seepass"), settings: dir.path().join("settings.json") };
    if !entries.is_empty() {
        let mut v = Vault::create(&paths.default_vault, MASTER, KdfParams::INSECURE_FAST).unwrap();
        for (title, user, pw, fav) in entries {
            let mut e = Entry::new();
            e.title = (*title).into();
            e.username = (*user).into();
            e.password = (*pw).into();
            e.url = format!("https://{}.example", title.to_lowercase());
            e.favorite = *fav;
            v.upsert(e).unwrap();
        }
    }
    Fixture { _dir: dir, paths }
}

fn demo() -> Fixture {
    fixture(&[
        ("GitHub", "octo-dev", "k8#Qz!v2Lp@9wRmT", true),
        ("Bank", "jane@example.com", "Xr4!pL9#qW2zVb7&", false),
        ("Steam", "gamer_jane", "Summer2019!", false),
        ("University", "student-4711", "Summer2019!", false),
    ])
}

fn harness(paths: AppPaths) -> Harness<'static, Option<App>> {
    Harness::builder().with_size(egui::vec2(1000.0, 660.0)).build_state(
        move |ctx, app: &mut Option<App>| {
            // Fonts are there from the frame after they are installed.
            if ctx.cumulative_pass_nr() == 0 {
                super::theme::install_fonts(ctx);
                ctx.request_repaint();
                return;
            }
            app.get_or_insert_with(|| App::with_paths(ctx, paths.clone(), None)).frame(ctx);
        },
        None,
    )
}

/// Step until `done` holds (background tasks finish on their own thread).
fn wait_for(h: &mut Harness<'_, Option<App>>, what: &str, done: impl Fn(&Harness<'_, Option<App>>) -> bool) {
    let start = Instant::now();
    while !done(h) {
        assert!(start.elapsed() < Duration::from_secs(20), "timed out waiting for {what}");
        h.step();
        std::thread::sleep(Duration::from_millis(15));
    }
    h.run_steps(3);
}

fn type_text(h: &mut Harness<'_, Option<App>>, text: &str) {
    h.input_mut().events.push(egui::Event::Text(text.into()));
    h.step();
}

/// Render the current frame to `$SEEPASS_UI_SNAPSHOTS/<name>.png`, if requested.
fn snapshot(h: &mut Harness<'_, Option<App>>, name: &str) {
    let Ok(dir) = std::env::var("SEEPASS_UI_SNAPSHOTS") else { return };
    let dir = PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    match h.render() {
        Ok(img) => img.save(dir.join(format!("{name}.png"))).unwrap(),
        Err(e) => eprintln!("could not render {name}: {e}"),
    }
}

fn unlocked(h: &Harness<'_, Option<App>>) -> bool {
    h.state().as_ref().is_some_and(App::is_unlocked)
}

fn unlock(h: &mut Harness<'_, Option<App>>) {
    h.run_steps(2); // first frame focuses the password field
    type_text(h, MASTER);
    h.press_key(egui::Key::Enter);
    wait_for(h, "unlock", unlocked);
}

#[test]
fn setup_screen_rejects_weak_master_password() {
    let f = fixture(&[]);
    let mut h = harness(f.paths.clone());
    h.run_steps(2);
    snapshot(&mut h, "01-setup");
    h.get_by_label("Create vault").click();
    h.run_steps(2);
    assert!(h.query_by_label_contains("at least 10 characters").is_some());
    assert!(!f.paths.default_vault.exists());
}

#[test]
fn wrong_password_shows_error_and_stays_locked() {
    let f = demo();
    let mut h = harness(f.paths.clone());
    h.run_steps(2);
    snapshot(&mut h, "02-lock");
    type_text(&mut h, "not the password");
    h.press_key(egui::Key::Enter);
    wait_for(&mut h, "error", |h| h.query_by_label_contains("Wrong master password").is_some());
    assert!(!unlocked(&h));
}

fn has(h: &Harness<'_, Option<App>>, text: &str) -> bool {
    h.query_all_by_label_contains(text).count() > 0
}

fn click(h: &mut Harness<'_, Option<App>>, label: &str) {
    h.get_by_label(label).click();
    h.run_steps(4);
}

/// Whether a text field on the screen holds `text`.
fn field_holds(h: &Harness<'_, Option<App>>, text: &str) -> bool {
    h.query_all_by(|n: &egui_kittest::kittest::Node<'_>| n.value().as_deref() == Some(text)).count() > 0
}

fn pressed(h: &mut Harness<'_, Option<App>>, modifiers: egui::Modifiers, key: egui::Key) {
    h.press_key_modifiers(modifiers, key);
    h.run_steps(4);
}

fn saved(f: &Fixture) -> Vault {
    Vault::unlock(&f.paths.default_vault, MASTER).unwrap()
}

#[test]
fn browse_details_edit_and_discard() {
    let f = demo();
    let mut h = harness(f.paths.clone());
    unlock(&mut h);
    snapshot(&mut h, "03-unlocked");

    // Details of an entry whose password is reused.
    click(&mut h, "Steam");
    assert!(has(&h, "Also used by 1 other entry"));
    snapshot(&mut h, "04-details");

    // Edit: change the title and see the unsaved-changes marker.
    click(&mut h, "Edit");
    assert!(has(&h, "No changes"));
    let is_title = |n: &egui_kittest::kittest::Node<'_>| {
        n.role() == egui::accesskit::Role::TextInput && n.value().as_deref() == Some("Steam")
    };
    h.get_by(is_title).focus();
    h.run_steps(2);
    h.get_by(is_title).type_text(" (old)");
    h.run_steps(3);
    assert!(has(&h, "Not saved yet"));
    snapshot(&mut h, "05-editor");

    // Leaving with unsaved changes asks first, with Esc too, and "Discard" throws them away.
    pressed(&mut h, egui::Modifiers::NONE, egui::Key::Escape);
    assert!(has(&h, "Discard changes?"));
    snapshot(&mut h, "06-discard");
    click(&mut h, "Keep editing");
    assert!(has(&h, "Edit entry"));
    click(&mut h, "Cancel");
    click(&mut h, "Discard");
    assert!(!has(&h, "Edit entry"));
    assert!(!has(&h, "(old)"));
}

#[test]
fn side_bar_filters() {
    let f = demo();
    let mut h = harness(f.paths.clone());
    unlock(&mut h);
    click(&mut h, "Favorites");
    assert!(has(&h, "GitHub") && !has(&h, "Bank"));
    click(&mut h, "To check");
    assert!(has(&h, "Steam") && has(&h, "University") && !has(&h, "GitHub"));
    snapshot(&mut h, "12-to-check");
    click(&mut h, "All entries");
    assert!(has(&h, "Bank"));
}

#[test]
fn generator_fills_the_entry_being_edited() {
    let f = demo();
    let mut h = harness(f.paths.clone());
    unlock(&mut h);
    click(&mut h, "Generator");
    assert!(has(&h, "bits of entropy") && !has(&h, "Use in entry"));
    snapshot(&mut h, "07-generator");
    click(&mut h, "All entries");
    click(&mut h, "Bank");
    click(&mut h, "Edit");
    click(&mut h, "Generator");
    click(&mut h, "Use in entry");
    assert!(has(&h, "Edit entry") && has(&h, "Not saved yet"));
    click(&mut h, "Save");
    drop(h);
    assert_ne!(saved(&f).entries().iter().find(|e| e.title == "Bank").unwrap().password, "Xr4!pL9#qW2zVb7&");
}

#[test]
fn new_entry_is_saved_and_selected() {
    let f = demo();
    let mut h = harness(f.paths.clone());
    unlock(&mut h);
    click(&mut h, "Favorites");
    click(&mut h, "New");
    // The title field is focused automatically for new entries.
    type_text(&mut h, "Proton Mail");
    snapshot(&mut h, "13-new");
    click(&mut h, "Save");
    // Shown both in the list and as the details heading, although it is no favorite.
    assert!(h.query_all_by_label("Proton Mail").count() >= 2);
    drop(h);
    assert!(saved(&f).entries().iter().any(|e| e.title == "Proton Mail"));
}

#[test]
fn delete_then_undo() {
    let f = demo();
    let mut h = harness(f.paths.clone());
    unlock(&mut h);
    click(&mut h, "Bank");
    click(&mut h, "Delete");
    snapshot(&mut h, "08-delete");
    click(&mut h, "Delete entry");
    assert!(h.query_by_label("Bank").is_none());
    snapshot(&mut h, "09-undo");
    click(&mut h, "Undo");
    assert!(h.query_all_by_label("Bank").count() >= 1);
}

#[test]
fn enter_on_cancel_does_not_delete() {
    let f = demo();
    let mut h = harness(f.paths.clone());
    unlock(&mut h);
    click(&mut h, "Bank");
    click(&mut h, "Delete");
    h.get_by_label("Cancel").focus();
    h.run_steps(2);
    pressed(&mut h, egui::Modifiers::NONE, egui::Key::Enter);
    assert!(!has(&h, "Delete this entry?"));
    drop(h);
    assert_eq!(saved(&f).entries().len(), 4);
}

#[test]
fn pages_settings_and_lock() {
    let f = demo();
    let mut h = harness(f.paths.clone());
    unlock(&mut h);
    click(&mut h, "Settings");
    snapshot(&mut h, "10-settings");
    click(&mut h, "Longer: Lock after");
    click(&mut h, "Light");
    snapshot(&mut h, "14-settings-light");
    let text = std::fs::read_to_string(&f.paths.settings).unwrap();
    assert!(text.contains("\"auto_lock_secs\": 600") && text.contains("\"dark_mode\": false"), "{text}");
    click(&mut h, "Dark");
    click(&mut h, "Vault and backup");
    snapshot(&mut h, "15-vault");
    click(&mut h, "Change");
    assert!(has(&h, "Change the master password"));
    snapshot(&mut h, "16-change-password");
    click(&mut h, "Cancel");
    click(&mut h, "About");
    snapshot(&mut h, "17-about");
    click(&mut h, "Lock");
    assert!(!unlocked(&h));
}

/// egui keeps the texts a field had for undo. Up to 8.7, Ctrl+Z on the lock screen brought the master password back.
#[test]
fn undo_on_the_lock_screen_brings_nothing_back() {
    let f = demo();
    let mut h = harness(f.paths.clone());
    h.run_steps(2);
    type_text(&mut h, MASTER);
    h.run_steps(12); // a pause before Enter makes an undo point
    h.press_key(egui::Key::Enter);
    wait_for(&mut h, "unlock", unlocked);
    click(&mut h, "Lock");
    assert!(!unlocked(&h));
    pressed(&mut h, egui::Modifiers::COMMAND, egui::Key::Z);
    click(&mut h, "Show");
    assert!(!field_holds(&h, MASTER), "Ctrl+Z on the lock screen shows the master password");

    // The same for a mistyped one.
    h.run_steps(2);
    h.get_by(|n| n.role() == egui::accesskit::Role::TextInput).focus();
    h.run_steps(2);
    type_text(&mut h, "almost the password");
    h.run_steps(12);
    assert!(field_holds(&h, "almost the password"));
    h.press_key(egui::Key::Enter);
    wait_for(&mut h, "error", |h| has(h, "Wrong master password"));
    pressed(&mut h, egui::Modifiers::COMMAND, egui::Key::Z);
    assert!(!field_holds(&h, "almost the password"));
}

#[test]
fn locking_keeps_unsaved_changes_as_a_draft() {
    let f = demo();
    let mut h = harness(f.paths.clone());
    unlock(&mut h);
    click(&mut h, "New");
    type_text(&mut h, "Half done");
    pressed(&mut h, egui::Modifiers::COMMAND, egui::Key::L);
    assert!(!unlocked(&h));
    assert!(has(&h, "kept as a draft") && !has(&h, "Half done"), "says so, without the entry's name");
    snapshot(&mut h, "18-locked-draft");
    drop(h);
    let v = saved(&f);
    assert_eq!(v.entries().len(), 5);
    assert!(v.entries().iter().any(|e| e.title == "Half done (draft)"));
}

#[test]
fn input_after_the_time_is_up_finds_the_vault_locked() {
    let f = demo();
    let mut h = harness(f.paths.clone());
    unlock(&mut h);
    // The computer slept: no frames, then the mouse moves.
    h.state_mut().as_mut().unwrap().rewind_activity(Duration::from_secs(301));
    h.input_mut().events.push(egui::Event::PointerMoved(egui::pos2(300.0, 300.0)));
    h.step();
    assert!(!unlocked(&h));
}

/// Ctrl+C arrives as `Event::Copy`. Nothing may reach the clipboard past the guard that clears it.
#[test]
fn ctrl_c_goes_through_the_guard() {
    let f = demo();
    let mut h = harness(f.paths.clone());
    unlock(&mut h);
    click(&mut h, "GitHub");
    h.input_mut().events.push(egui::Event::Copy);
    h.run_steps(3);
    assert_eq!(h.state().as_ref().unwrap().last_copied(), Some("Password"));

    click(&mut h, "Edit");
    h.get_by(|n| n.value().as_deref() == Some("octo-dev") && n.role() == egui::accesskit::Role::TextInput).focus();
    h.run_steps(2);
    pressed(&mut h, egui::Modifiers::COMMAND, egui::Key::A);
    h.input_mut().events.push(egui::Event::Copy);
    h.step();
    let past = h.output().platform_output.commands.iter().any(|c| matches!(c, egui::OutputCommand::CopyText(_)));
    assert!(!past, "egui put text on the clipboard by itself");
    h.run_steps(2);
    assert_eq!(h.state().as_ref().unwrap().last_copied(), Some("Text"));
}

#[test]
fn a_missing_vault_offers_its_previous_version() {
    let f = demo();
    std::fs::remove_file(&f.paths.default_vault).unwrap();
    let mut h = harness(f.paths.clone());
    h.run_steps(2);
    snapshot(&mut h, "19-restore");
    click(&mut h, "Restore");
    assert!(has(&h, "Your vault is locked"));
    drop(h);
    assert_eq!(saved(&f).entries().len(), 3, "the version before the last change");
}

#[test]
fn light_theme_renders() {
    let f = demo();
    std::fs::write(&f.paths.settings, br#"{"dark_mode": false}"#).unwrap();
    let mut h = harness(f.paths.clone());
    h.run_steps(2);
    snapshot(&mut h, "20-lock-light");
    assert_eq!(h.ctx.style().visuals.panel_fill, super::theme::LIGHT.background);
    unlock(&mut h);
    click(&mut h, "GitHub");
    snapshot(&mut h, "11-light");
}

/// The smallest window, with an empty vault.
#[test]
fn small_and_empty() {
    let f = fixture(&[]);
    Vault::create(&f.paths.default_vault, MASTER, KdfParams::INSECURE_FAST).unwrap();
    let mut h = harness(f.paths.clone());
    h.set_size(egui::vec2(760.0, 500.0));
    unlock(&mut h);
    assert!(has(&h, "Your vault is empty"));
    snapshot(&mut h, "21-empty-small");
    click(&mut h, "New");
    snapshot(&mut h, "22-new-small");
}
