//! A newer version (ide.md 2, "A newer version"; decisions of the owner, 2026-12-11, #331): the app asks GitHub, in the
//! background, and gives the window what it found; the window shows a button beside its version in the top bar, and the
//! dialog that a click on it, or `Help > Check for updates`, opens. Only the desktop app asks: the window of the web
//! page, which always serves the latest, never gets an answer, and the operator window has no top bar.

use egui::RichText;
use kit_i18n::{Said, tf, tl};
use kit_shell::theme::{Tokens, primary_button};

use crate::{keys, table};

/// A release newer than this window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    /// As semver writes it, without the `v` of the tag: `0.8.0`.
    pub version: String,
    /// The notes of the release, as GitHub gives them.
    pub notes: String,
    /// Its page on GitHub, which `Open the release page` opens.
    pub page: String,
    /// This copy installs it itself, `Install now`: the copy that the MSI installed, on Windows, and a release that has
    /// the MSI (ide.md 2).
    pub installs: bool,
}

/// What a check came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    Newer(Release),
    /// The release GitHub gives as the latest is not newer than this window.
    UpToDate,
    /// Why the check failed.
    Failed(Said),
    /// This computer does not check (`LABCRAFT_NO_UPDATE_CHECK`, cli.md 8).
    Off,
}

/// What a click in the dialog asks of the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    /// `Open the release page`.
    Open(String),
    /// `Skip this version`: keep it in `updates.skipped`.
    Skip(String),
    /// `Install and close LabCraft`: download this version, check it, then install it.
    Install(String),
    /// `Cancel` while the MSI downloads.
    CancelInstall,
}

/// What the dialog shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Dialog {
    #[default]
    Closed,
    /// `Help > Check for updates` is waiting for its answer.
    Checking,
    /// The newer release known.
    Newer,
    UpToDate,
    Failed(Said),
    Off,
    /// `Install now` asks what the update stops, before anything.
    Confirm,
    /// The MSI downloads: the bytes done and all of them, when known.
    Installing(u64, Option<u64>),
    /// The Windows Installer is being started: nothing to cancel any more, and the window closes.
    Starting,
    /// Why the update stopped.
    InstallFailed(Said),
}

/// The newer release known, its button and the dialog.
#[derive(Debug, Default)]
pub struct Notice {
    newer: Option<Release>,
    /// `Remind me later`: no button until the next answer of a check, at the next start or the next day.
    later: bool,
    /// LabCraft opens again once the update is installed.
    pub opens_again: bool,
    dialog: Dialog,
    /// What a check found while `Install now` went, for when it stops.
    meanwhile: Option<Found>,
}

impl Notice {
    /// `Help > Check for updates` asked: the dialog waits for the answer.
    pub fn checking(&mut self) {
        self.dialog = Dialog::Checking;
    }

    /// What a check came to: `asked` by `Help > Check for updates`, which always answers in the dialog, else one of
    /// those at start and each day, which show nothing but the button. True when the release `skipped` was found again by
    /// hand: it is no longer skipped.
    pub fn found(&mut self, found: Found, asked: bool, skipped: &str) -> bool {
        // Only an answer that the dialog shows: one that nobody waits for any more unskips nothing.
        let shown = asked && self.dialog == Dialog::Checking;
        let unskip = matches!(&found, Found::Newer(release) if shown && same_version(skipped, &release.version));
        // While `Install now` goes, its release stays: a check of the day changes nothing under it, until it stops.
        let answers = matches!(found, Found::Newer(_) | Found::UpToDate);
        if self.is_installing() {
            if answers {
                self.meanwhile = Some(found);
            }
            return false;
        }
        // What an update that was cancelled left is older than this answer.
        if answers {
            self.meanwhile = None;
        }
        let answer = match found {
            Found::Newer(release) => {
                self.later = false;
                self.newer = Some(release);
                Dialog::Newer
            }
            Found::UpToDate => {
                self.newer = None;
                Dialog::UpToDate
            }
            Found::Failed(why) => Dialog::Failed(why),
            Found::Off => Dialog::Off,
        };
        // An answer that nobody waits for any more (the dialog closed meanwhile) opens nothing.
        if shown {
            self.dialog = answer;
        }
        unskip
    }

    /// The release that the button of the top bar offers, if it shows: newer, not skipped and not put off.
    pub fn offered(&self, skipped: &str) -> Option<&Release> {
        self.newer.as_ref().filter(|release| !self.later && !same_version(skipped, &release.version))
    }

    /// A click on the button: the dialog of the release.
    pub fn open(&mut self) {
        if self.newer.is_some() {
            self.dialog = Dialog::Newer;
        }
    }

    /// How far the download of the MSI is (ide.md 2, `Install now`).
    pub fn downloading(&mut self, done: u64, total: Option<u64>) {
        if matches!(self.dialog, Dialog::Installing(..)) {
            self.dialog = Dialog::Installing(done, total);
        }
    }

    /// The MSI is there: the Windows Installer is being started.
    pub fn starting(&mut self) {
        self.dialog = Dialog::Starting;
    }

    /// Why the update stopped: said in the dialog, which offers to try again and the release page.
    pub fn install_failed(&mut self, why: Said) {
        match self.meanwhile.take() {
            Some(Found::Newer(release)) => self.newer = Some(release),
            Some(Found::UpToDate) => self.newer = None,
            _ => {}
        }
        self.dialog = Dialog::InstallFailed(why);
    }

    /// The dialog asks what the update stops: the window gives it the list.
    pub fn is_confirming(&self) -> bool {
        self.dialog == Dialog::Confirm
    }

    /// `Install now` goes: confirmed, downloading, or starting the installer.
    pub fn is_installing(&self) -> bool {
        matches!(self.dialog, Dialog::Confirm | Dialog::Installing(..) | Dialog::Starting)
    }

    pub fn is_checking(&self) -> bool {
        self.dialog == Dialog::Checking
    }

    pub fn is_open(&self) -> bool {
        self.dialog != Dialog::Closed
    }

    /// The dialog, while it is open: what a click asks. `version`: that of the window; `stops`: what an update would stop,
    /// which `Install now` says before it goes on.
    pub fn show(&mut self, ctx: &egui::Context, version: &str, stops: &[String]) -> Option<Asked> {
        if !self.is_open() {
            return None;
        }
        let title = |ui: &mut egui::Ui, text: &str| {
            ui.label(RichText::new(text).strong().size(16.0));
        };
        let mut asked = None;
        let mut close = false;
        let mut next = None;
        // Its top held in place and one width in every state: the dialog never moves under the pointer when a state
        // of another height follows.
        let id = egui::Id::unique("ide-updates");
        let area = egui::Modal::default_area(id).anchor(egui::Align2::CENTER_TOP, [0.0, 120.0]);
        let modal = kit_shell::dialog::show(ctx, egui::Modal::new(id).area(area), |ui| {
            ui.set_width(kit_shell::dialog::width(ctx, 520.0));
            // The buttons of each state have ids of their own: a click is never taken by the button that a new state
            // puts in the same place.
            let state = std::mem::discriminant(&self.dialog);
            ui.push_id(state, |ui| match (&self.dialog, &self.newer) {
                (Dialog::Newer, Some(release)) => {
                    title(ui, &tf!("LabCraft {version} is out", version = release.version));
                    ui.label(RichText::new(tf!("You have {version}.", version)).weak());
                    let summary = summary(&release.notes);
                    if !summary.is_empty() {
                        ui.add_space(8.0);
                        ui.label(summary);
                    }
                    // `Install now` takes the place of the main action: the page stays a link.
                    if release.installs {
                        ui.add_space(4.0);
                        if ui.link(tl!("Open the release page")).clicked() {
                            asked = Some(Asked::Open(release.page.clone()));
                        }
                    }
                    ui.add_space(12.0);
                    kit_shell::dialog::buttons(ui, &[Last::Skip], &[Last::Main, Last::Back], |ui, last| match last {
                        Last::Skip => {
                            if ui.button(tl!("Skip this version")).clicked() {
                                asked = Some(Asked::Skip(release.version.clone()));
                                close = true;
                            }
                        }
                        Last::Main if release.installs => {
                            if primary_button(ui, tl!("Install now")).clicked() {
                                next = Some(Dialog::Confirm);
                            }
                        }
                        Last::Main | Last::Page => {
                            if primary_button(ui, tl!("Open the release page")).clicked() {
                                asked = Some(Asked::Open(release.page.clone()));
                            }
                        }
                        Last::Back => {
                            if ui.button(tl!("Remind me later")).clicked() {
                                self.later = true;
                                close = true;
                            }
                        }
                    });
                }
                (Dialog::Confirm, Some(release)) => {
                    title(ui, &tf!("Install LabCraft {version}", version = release.version));
                    ui.add_space(8.0);
                    ui.label(if self.opens_again {
                        tl!("LabCraft downloads the installer, checks it, then closes. Windows installs the new version, and LabCraft opens again where you were.")
                    } else {
                        tl!("LabCraft downloads the installer, checks it, then closes, and Windows installs the new version. This window runs as an administrator, so LabCraft will not open again by itself.")
                    });
                    if !stops.is_empty() {
                        ui.add_space(4.0);
                        ui.label(tl!("Closing stops:"));
                        for stop in stops {
                            ui.label(format!("  •  {stop}"));
                        }
                    }
                    ui.add_space(12.0);
                    kit_shell::dialog::end(ui, &[Last::Main, Last::Back], |ui, last| {
                        if matches!(last, Last::Back) {
                            if ui.button(tl!("Cancel")).clicked() {
                                next = Some(Dialog::Newer);
                            }
                        } else if primary_button(ui, tl!("Install and close LabCraft")).clicked() {
                            asked = Some(Asked::Install(release.version.clone()));
                            next = Some(Dialog::Installing(0, None));
                        }
                    });
                }
                (Dialog::Installing(done, total), Some(release)) => {
                    title(ui, &tf!("Install LabCraft {version}", version = release.version));
                    ui.add_space(8.0);
                    let fraction = total.filter(|total| *total > 0).map(|total| *done as f32 / total as f32);
                    let bar = egui::ProgressBar::new(fraction.unwrap_or(0.0)).text(match total {
                        Some(total) => tf!("Downloading the installer: {done} of {total} MB", done = mb(*done), total = mb(*total)),
                        None => tl!("Downloading the installer…").to_owned(),
                    });
                    // The track of the bar, which the white of a dialog would hide.
                    ui.scope(|ui| {
                        ui.visuals_mut().extreme_bg_color = Tokens::of(ui.ctx()).hover;
                        ui.add(bar);
                    });
                    footer_right(ui, |ui| {
                        if ui.button(tl!("Cancel")).clicked() {
                            asked = Some(Asked::CancelInstall);
                            next = Some(Dialog::Newer);
                        }
                    });
                }
                (Dialog::Starting, Some(release)) => {
                    title(ui, &tf!("Install LabCraft {version}", version = release.version));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(tl!("Starting the Windows Installer…"));
                    });
                }
                (Dialog::InstallFailed(why), newer) => {
                    title(ui, tl!("Install now"));
                    ui.add_space(8.0);
                    ui.label(tf!("The update stopped: {why}.", why));
                    ui.add_space(12.0);
                    let buttons: &[Last] = match newer {
                        Some(release) if release.installs => &[Last::Main, Last::Page, Last::Back],
                        Some(_) => &[Last::Page, Last::Back],
                        None => &[Last::Back],
                    };
                    kit_shell::dialog::buttons(ui, &[], buttons, |ui, last| match (last, newer) {
                        // Asked again what it stops, which may have changed.
                        (Last::Main, _) => {
                            if primary_button(ui, tl!("Try again")).clicked() {
                                next = Some(Dialog::Confirm);
                            }
                        }
                        (Last::Page, Some(release)) => {
                            let page = tl!("Open the release page");
                            let page = if release.installs { ui.button(page) } else { primary_button(ui, page) };
                            if page.clicked() {
                                asked = Some(Asked::Open(release.page.clone()));
                            }
                        }
                        _ => close |= ui.button(tl!("Close")).clicked(),
                    });
                }
                (Dialog::Checking, _) => {
                    title(ui, table::name(keys::CHECK_UPDATES));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(tl!("Checking…"));
                    });
                    footer_right(ui, |ui| close |= ui.button(tl!("Close")).clicked());
                }
                (answer, _) => {
                    title(ui, table::name(keys::CHECK_UPDATES));
                    ui.add_space(8.0);
                    ui.label(match answer {
                        Dialog::Failed(why) => tf!("The check failed: {why}.", why),
                        Dialog::Off => tl!("This computer does not check for updates (LABCRAFT_NO_UPDATE_CHECK).").to_owned(),
                        // Up to date, or a release no longer newer (a later check found none).
                        _ => tf!("LabCraft {version} is up to date.", version),
                    });
                    footer_right(ui, |ui| close |= ui.button(tl!("Close")).clicked());
                }
            });
        });
        // Asked once: it takes the key Escape, and a second call would not see it.
        let close = (close || modal.should_close()) && self.dialog != Dialog::Starting;
        // Escape while the MSI downloads cancels it, as its `Cancel` does.
        if close && matches!(self.dialog, Dialog::Installing(..)) {
            asked = Some(Asked::CancelInstall);
        }
        if let Some(next) = next {
            self.dialog = next;
        }
        if close {
            self.dialog = Dialog::Closed;
        }
        asked
    }
}

/// The buttons of the last row of a dialog that has more than one.
#[derive(Clone, Copy)]
enum Last {
    Main,
    /// The page of the release, beside `Try again` or in its place.
    Page,
    /// Leaves what the dialog offers for now.
    Back,
    /// Leaves this version for good.
    Skip,
}

/// The row of buttons that ends a dialog, below a space: its height alone, so that it never stretches the dialog.
fn footer(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(12.0);
    ui.horizontal(add);
}

/// A [`footer`] whose one button sits on the right.
fn footer_right(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    footer(ui, |ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), add);
    });
}

/// The summary of the notes of a release: their first paragraph that is not a heading, its lines joined, since notes
/// are Markdown wrapped by hand; the rest is on the page.
fn summary(notes: &str) -> String {
    let notes = notes.replace("\r\n", "\n");
    let paragraph = notes.split("\n\n").map(str::trim).find(|paragraph| !paragraph.is_empty() && !paragraph.starts_with('#'));
    paragraph.map(|paragraph| paragraph.split_whitespace().collect::<Vec<_>>().join(" ")).unwrap_or_default()
}

/// Bytes as megabytes, one decimal.
fn mb(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / 1_000_000.0)
}

/// Whether two versions are the same, with or without the `v` of a tag; `""` is none.
fn same_version(a: &str, b: &str) -> bool {
    !a.is_empty() && a.trim_start_matches('v') == b.trim_start_matches('v')
}

#[cfg(test)]
mod tests {
    use kit_i18n::says;

    use super::*;

    fn release(version: &str) -> Release {
        Release { version: version.to_owned(), notes: String::new(), page: format!("https://example.org/{version}"), installs: false }
    }

    #[test]
    fn the_button_offers_a_newer_release_unless_skipped_or_put_off() {
        let mut notice = Notice::default();
        assert!(!notice.found(Found::Newer(release("0.8.0")), false, ""));
        assert_eq!(notice.offered("").map(|release| release.version.as_str()), Some("0.8.0"));
        assert!(!notice.is_open(), "a check at start or each day opens nothing");
        assert!(notice.offered("0.8.0").is_none(), "skipped");
        assert!(notice.offered("v0.8.0").is_none(), "skipped, as a tag names it");
        notice.later = true;
        assert!(notice.offered("").is_none(), "put off");
        notice.found(Found::Newer(release("0.8.0")), false, "");
        assert!(notice.offered("").is_some(), "the next day's check shows it again");
        notice.found(Found::Failed(says!("offline")), false, "");
        assert!(notice.offered("").is_some(), "a failure changes nothing");
        notice.found(Found::UpToDate, false, "");
        assert!(notice.offered("").is_none());
    }

    #[test]
    fn a_release_found_while_an_update_goes_is_the_one_to_try_again() {
        let mut notice = Notice::default();
        notice.found(Found::Newer(release("0.8.0")), false, "");
        notice.dialog = Dialog::Confirm;
        notice.found(Found::Newer(release("0.8.1")), false, "");
        notice.found(Found::Failed(says!("offline")), false, "");
        assert_eq!(notice.offered("").map(|release| release.version.as_str()), Some("0.8.0"), "nothing changes under the update");
        notice.install_failed(says!("LabCraft 0.8.0 is no longer the newest release"));
        assert_eq!(notice.offered("").map(|release| release.version.as_str()), Some("0.8.1"));

        // Cancelled, then a check finds a newer one still: what the update left does not come back.
        notice.dialog = Dialog::Confirm;
        notice.found(Found::Newer(release("0.8.2")), false, "");
        notice.dialog = Dialog::Closed;
        notice.found(Found::Newer(release("0.8.3")), false, "");
        notice.install_failed(says!("the connection was lost"));
        assert_eq!(notice.offered("").map(|release| release.version.as_str()), Some("0.8.3"));
    }

    #[test]
    fn the_dialog_shows_the_first_paragraph_of_the_notes_on_one_line() {
        let notes = "## Highlights\r\n\r\nLabCraft 0.6.0, the bench\r\nhas its panel.\r\n\r\n## What is in it\r\n\r\n- More.";
        assert_eq!(summary(notes), "LabCraft 0.6.0, the bench has its panel.");
        assert_eq!(summary("  \n\n"), "");
    }

    #[test]
    fn a_check_by_hand_answers_in_the_dialog_and_unskips() {
        let mut notice = Notice::default();
        notice.checking();
        assert!(notice.found(Found::Newer(release("0.8.0")), true, "0.8.0"), "found again by hand: no longer skipped");
        assert_eq!(notice.dialog, Dialog::Newer);
        notice.dialog = Dialog::Closed;
        notice.found(Found::UpToDate, true, "");
        assert!(!notice.is_open(), "the dialog closed while checking stays closed");
        notice.checking();
        notice.dialog = Dialog::Closed;
        assert!(!notice.found(Found::Newer(release("0.8.0")), true, "0.8.0"), "nor does it unskip what the user did not see");
        notice.checking();
        notice.found(Found::Failed(says!("GitHub answered HTTP 500")), true, "");
        assert_eq!(notice.dialog, Dialog::Failed(says!("GitHub answered HTTP 500")));
    }
}
