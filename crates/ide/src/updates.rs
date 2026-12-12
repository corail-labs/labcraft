//! A newer version (ide.md 2, "A newer version"; decisions of the owner, 2026-12-11, #331): the app asks GitHub, in the
//! background, and gives the window what it found; the window shows a mark beside its version in the top bar, and the
//! dialog that a click on it, or `Help > Check for Updates`, opens. Only the desktop app asks: the window of the web
//! page, which always serves the latest, never gets an answer, and the operator window has no top bar.

use egui::RichText;

/// A release newer than this window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    /// As semver writes it, without the `v` of the tag: `0.8.0`.
    pub version: String,
    /// The notes of the release, as GitHub gives them.
    pub notes: String,
    /// Its page on GitHub, which `Open the release page` opens.
    pub page: String,
}

/// What a check came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    Newer(Release),
    /// The release GitHub gives as the latest is not newer than this window.
    UpToDate,
    /// Why the check failed, in English.
    Failed(String),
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
}

/// What the dialog shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Dialog {
    #[default]
    Closed,
    /// `Help > Check for Updates` is waiting for its answer.
    Checking,
    /// The newer release known.
    Newer,
    UpToDate,
    Failed(String),
    Off,
}

/// The newer release known, the mark and the dialog.
#[derive(Debug, Default)]
pub struct Notice {
    newer: Option<Release>,
    /// `Remind me later`: no mark until the next answer of a check, at the next start or the next day.
    later: bool,
    dialog: Dialog,
}

impl Notice {
    /// `Help > Check for Updates` asked: the dialog waits for the answer.
    pub fn checking(&mut self) {
        self.dialog = Dialog::Checking;
    }

    /// What a check came to: `asked` by `Help > Check for Updates`, which always answers in the dialog, else one of
    /// those at start and each day, which say nothing but the mark. True when the release `skipped` was found again by
    /// hand: it is no longer skipped.
    pub fn found(&mut self, found: Found, asked: bool, skipped: &str) -> bool {
        // Only an answer that the dialog shows: one that nobody waits for any more unskips nothing.
        let shown = asked && self.dialog == Dialog::Checking;
        let unskip = matches!(&found, Found::Newer(release) if shown && same_version(skipped, &release.version));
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

    /// The release that the mark of the top bar says, if one shows: newer, not skipped and not put off.
    pub fn mark(&self, skipped: &str) -> Option<&Release> {
        self.newer.as_ref().filter(|release| !self.later && !same_version(skipped, &release.version))
    }

    /// A click on the mark: the dialog of the release.
    pub fn open(&mut self) {
        if self.newer.is_some() {
            self.dialog = Dialog::Newer;
        }
    }

    pub fn is_checking(&self) -> bool {
        self.dialog == Dialog::Checking
    }

    pub fn is_open(&self) -> bool {
        self.dialog != Dialog::Closed
    }

    /// The dialog, while it is open: what a click asks. `version`: that of the window.
    pub fn show(&mut self, ctx: &egui::Context, version: &str) -> Option<Asked> {
        if !self.is_open() {
            return None;
        }
        let title = |ui: &mut egui::Ui, text: &str| {
            ui.label(RichText::new(text).strong().size(16.0));
        };
        let mut asked = None;
        let mut close = false;
        let modal = egui::Modal::new(egui::Id::unique("ide-updates")).show(ctx, |ui| {
            ui.set_width(520.0);
            match (&self.dialog, &self.newer) {
                (Dialog::Newer, Some(release)) => {
                    title(ui, &format!("LabCraft {} is out", release.version));
                    ui.label(RichText::new(format!("You have {version}.")).weak());
                    ui.add_space(6.0);
                    if !release.notes.trim().is_empty() {
                        egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                            ui.label(release.notes.trim());
                        });
                        ui.add_space(6.0);
                    }
                    ui.horizontal(|ui| {
                        if ui.button("Open the release page").clicked() {
                            asked = Some(Asked::Open(release.page.clone()));
                        }
                        if ui.button("Skip this version").clicked() {
                            asked = Some(Asked::Skip(release.version.clone()));
                            close = true;
                        }
                        if ui.button("Remind me later").clicked() {
                            self.later = true;
                            close = true;
                        }
                    });
                }
                (Dialog::Checking, _) => {
                    title(ui, "Check for Updates");
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Checking…");
                    });
                }
                (answer, _) => {
                    title(ui, "Check for Updates");
                    ui.add_space(6.0);
                    ui.label(match answer {
                        Dialog::Failed(why) => format!("The check failed: {why}."),
                        Dialog::Off => "This computer does not check for updates (LABCRAFT_NO_UPDATE_CHECK).".to_owned(),
                        // Up to date, or a release no longer newer (a later check found none).
                        _ => format!("LabCraft {version} is up to date."),
                    });
                }
            }
            ui.add_space(6.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                close |= ui.button("Close").clicked();
            });
        });
        if close || modal.should_close() {
            self.dialog = Dialog::Closed;
        }
        asked
    }
}

/// Whether two versions are the same, with or without the `v` of a tag; `""` is none.
fn same_version(a: &str, b: &str) -> bool {
    !a.is_empty() && a.trim_start_matches('v') == b.trim_start_matches('v')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(version: &str) -> Release {
        Release { version: version.to_owned(), notes: String::new(), page: format!("https://example.org/{version}") }
    }

    #[test]
    fn the_mark_shows_a_newer_release_unless_skipped_or_put_off() {
        let mut notice = Notice::default();
        assert!(!notice.found(Found::Newer(release("0.8.0")), false, ""));
        assert_eq!(notice.mark("").map(|release| release.version.as_str()), Some("0.8.0"));
        assert!(!notice.is_open(), "a check at start or each day opens nothing");
        assert!(notice.mark("0.8.0").is_none(), "skipped");
        assert!(notice.mark("v0.8.0").is_none(), "skipped, as a tag names it");
        notice.later = true;
        assert!(notice.mark("").is_none(), "put off");
        notice.found(Found::Newer(release("0.8.0")), false, "");
        assert!(notice.mark("").is_some(), "the next day's check shows it again");
        notice.found(Found::Failed("offline".to_owned()), false, "");
        assert!(notice.mark("").is_some(), "a failure changes nothing");
        notice.found(Found::UpToDate, false, "");
        assert!(notice.mark("").is_none());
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
        notice.found(Found::Failed("GitHub answered HTTP 500".to_owned()), true, "");
        assert_eq!(notice.dialog, Dialog::Failed("GitHub answered HTTP 500".to_owned()));
    }
}
