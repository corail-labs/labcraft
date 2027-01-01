//! `Report a bug` (ide.md 2, #698): a form that shows exactly what leaves, and three ways out by the hand of the user: sent to the
//! maintainers by the app ([`Sending`]), a new issue of GitHub filled with it, and a copy. The text and the link are those of `diagnostics.bug_report`
//! ([`labcraft_engine::bug_report`]). A file, the journal and a picture of the window are in it only once ticked, and what is
//! ticked is forgotten when the form closes; what is typed stays ([`Kept`]).

use std::sync::Arc;

use craft_ui_contract::runtime::windows::{ScreenshotSlot, WindowHost};
use egui::{ColorImage, RichText, TextEdit, TextureHandle};
use kit_i18n::{Said, en, says, tf, tl};
use kit_shell::theme::{RADIUS, primary_button};
use labcraft_engine::bug_report::{Draft, Kind, Machine, Report, report};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::host::{Host, Reply};
use crate::{keys, table};

/// The width of the form, and of what the user fills in, where the window has the room; under `TWO_COLUMNS` what is sent goes
/// under the rest.
const WIDTH: f32 = 920.0;
const FILLED: f32 = 500.0;
const TWO_COLUMNS: f32 = 720.0;
/// What the title of the form, its last row and its margins take of the height of the window.
const AROUND: f32 = 170.0;
/// The most height of the field of the description.
const DESCRIPTION: f32 = 180.0;
/// The most characters of a field of a line, and of the description: an issue of GitHub holds 65,536 in all.
const MOST_ON_A_LINE: usize = 200;
const MOST_TYPED: usize = 40_000;
/// The picture shown in the form, and over it, to read it.
const READABLE: egui::Vec2 = egui::Vec2::new(900.0, 560.0);
const THUMBNAIL: egui::Vec2 = egui::Vec2::new(160.0, 76.0);
/// The largest picture taken: that of a window of 8,192 x 4,320 pixels.
const MAX_PICTURE: usize = 8_192 * 4_320 * 4;
/// How long the form waits for a picture, in seconds.
const PATIENCE: f64 = 3.0;

/// What the user typed, which stays when the form closes and when LabCraft starts again.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    pub kind: Kind,
    pub title: String,
    pub description: String,
    pub contact: String,
    /// The error put in the description, which goes with the form when nothing else was typed.
    filled: Option<String>,
}

impl Kept {
    /// Takes out an error that nobody wrote about. A form with nothing written is of a bug.
    fn settle(&mut self) {
        if self.title.trim().is_empty() && self.filled.as_ref() == Some(&self.description) {
            self.description.clear();
        }
        self.filled = None;
        if self.title.trim().is_empty() && self.description.trim().is_empty() {
            self.kind = Kind::default();
        }
    }
}

/// A part that the session gives, once ticked.
#[derive(Default)]
enum Part {
    #[default]
    Off,
    Asked(Reply),
    Here(String),
    Refused(String),
}

impl Part {
    fn is_on(&self) -> bool {
        !matches!(self, Part::Off)
    }

    fn text(&self) -> Option<&str> {
        match self {
            Part::Here(text) => Some(text),
            _ => None,
        }
    }

    /// Takes the answer of the session, if it came. Whether it did.
    fn follow(&mut self) -> bool {
        let Part::Asked(reply) = self else { return false };
        let Some(answer) = reply.take() else { return false };
        *self = match answer {
            Ok(value) => Part::Here(value.get("attached").and_then(Value::as_str).unwrap_or_default().to_owned()),
            Err(error) => Part::Refused(error.message),
        };
        true
    }
}

/// The picture of the window, which the form leaves while it is taken.
#[derive(Default)]
enum Picture {
    #[default]
    Off,
    /// Since when; no slot until a frame without the form is drawn.
    Taking(f64, Option<ScreenshotSlot>),
    Here(Arc<ColorImage>, TextureHandle),
    Failed(Said),
}

/// Whether the app sends a report itself (`Send`), which the app says once.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sends {
    /// It cannot, as on the web page: the form has no `Send`.
    #[default]
    No,
    /// This computer does not (`LABCRAFT_NO_SEND`, cli.md 8): the form says so.
    Off,
    Yes,
}

/// What `Send` gives the app: the text that the form shows, the picture when it is ticked, and nothing else.
#[derive(Clone, Debug, PartialEq)]
pub struct Sending {
    pub text: String,
    pub picture: Option<Arc<ColorImage>>,
}

/// Why a report did not arrive, or may not have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotSent {
    /// Nothing left this computer: no network, or no service at the address.
    NoAnswer,
    /// It left, and no answer came: it may have arrived.
    Unknown,
    /// Too many reports at the moment.
    Busy,
    /// The picture is larger than the service takes.
    TooLarge,
    /// The service said no.
    Refused,
}

impl NotSent {
    pub fn says(self) -> Said {
        match self {
            NotSent::NoAnswer => says!("Not sent: the service does not answer. Your text is kept."),
            NotSent::Unknown => says!("No answer came: the report may not have arrived. Your text is kept."),
            NotSent::Busy => says!("Not sent: too many reports at the moment. Try again in a minute. Your text is kept."),
            NotSent::TooLarge => says!("Not sent: the picture is too large. Untick it, then send again."),
            NotSent::Refused => says!("Not sent: the service does not take reports at the moment. Your text is kept."),
        }
    }
}

/// The buttons of the last row of the form, the main one first.
#[derive(Clone, Copy)]
enum Last {
    Send,
    Open,
    Copy,
}

/// The button that opens the issue, in English.
const OPEN_ISSUE: &str = en!("Open GitHub Issue");

/// Who reads what that button gives.
fn public() -> String {
    tf!("{button} is public: everyone can read it.", button = kit_i18n::text(OPEN_ISSUE))
}

/// What a report came to, for the user.
fn says(end: Result<(), NotSent>) -> Said {
    end.map_or_else(NotSent::says, |()| says!("Sent. Thank you: the maintainers of LabCraft have it."))
}

/// The form.
#[derive(Default)]
pub struct Form {
    open: bool,
    /// A report is on its way, which goes on when the form closes.
    sending: bool,
    /// What the last one came to, until the report changes.
    ended: Option<Result<(), NotSent>>,
    /// The main button takes the keyboard, which the end of a sending left to nobody.
    to_main: bool,
    /// Give the box the keyboard back when the form returns from taking a picture.
    to_picture: bool,
    title_cut: bool,
    /// The frames before the title takes the keyboard, once: at the first one, a field behind the form does not know yet that a
    /// dialog shuts it out, and would end its edit ([`kit_shell::behind`]).
    enter: Option<u8>,
    /// The file that the user may tick, as it was when the form opened.
    file: Option<String>,
    of_file: Part,
    of_journal: Part,
    picture: Picture,
    /// The report as the form shows it, made again when something changes.
    made: Option<Report>,
    /// What the last button did, and what is left to the user.
    said: Option<Said>,
    /// The height of what the user fills in, at the last frame.
    height: f32,
}

/// What a frame of the form asks of the window.
#[derive(Debug, Default, PartialEq)]
pub struct Shown {
    /// `Open GitHub Issue`: this page, in the browser.
    pub opens: Option<String>,
    /// `Send`: this report, whose end the app gives with [`Form::sent_to`].
    pub sends: Option<Sending>,
    /// What is typed changed: it is kept.
    pub typed: bool,
}

/// The sentence that ends the description for this error.
fn of_error(error: &str) -> String {
    format!("The error:\n{error}")
}

impl Form {
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Opens the form on what was typed, with `error`, the last one, when nothing was; `asked`: the user reports that error, which
    /// goes after what they typed. `file`: the one of that error, or the one that the window shows.
    pub fn open(&mut self, kept: &mut Kept, error: Option<&str>, asked: bool, file: Option<String>) {
        if self.open {
            return;
        }
        if self.sending {
            // What is on its way shows as it left, with what was ticked.
            self.open = true;
            self.said = asked.then(|| says!("Another report is on its way: report this error once it has arrived."));
            return;
        }
        if matches!(self.ended, Some(Err(_))) {
            // It did not arrive while the form was closed: it says so, and is there to send again.
            (self.open, self.enter) = (true, Some(1));
            if !asked {
                return;
            }
            self.changed();
        } else {
            *self = Form { open: true, enter: Some(1), file, ..Form::default() };
            // LabCraft may have closed on an open form.
            kept.settle();
        }
        let Some(error) = error.map(of_error) else { return };
        if kept.description.trim().is_empty() {
            kept.description.clone_from(&error);
            kept.filled = Some(error);
        } else if asked && !kept.description.contains(&error) {
            kept.description = format!("{}\n\n{error}", kept.description.trim_end());
        }
    }

    /// Closes the form: what is ticked goes, and an error that nobody wrote about.
    fn close(&mut self, kept: &mut Kept) {
        kept.settle();
        if self.sending {
            self.open = false;
        } else {
            *self = Form::default();
        }
    }

    /// What `Send` came to. A report that arrived empties the form. What to say elsewhere, when the form closed meanwhile.
    pub fn sent_to(&mut self, kept: &mut Kept, end: Result<(), NotSent>) -> Option<Said> {
        (self.sending, self.said) = (false, None);
        if end.is_ok() {
            self.empty(kept);
        }
        self.ended = Some(end);
        if self.open {
            self.to_main = true;
            return None;
        }
        if end.is_ok() {
            *self = Form::default();
        }
        Some(says(end))
    }

    /// Takes out what is typed and what is ticked.
    fn empty(&mut self, kept: &mut Kept) {
        *kept = Kept::default();
        self.title_cut = false;
        (self.of_file, self.of_journal, self.picture) = (Part::Off, Part::Off, Picture::Off);
        self.changed();
    }

    /// The report is another: it is made again, and what the last button did is past.
    fn changed(&mut self) {
        self.made = None;
        self.said = None;
        self.ended = None;
    }

    /// The form, while it is open. `host`: the session, none on the start page.
    pub fn show(&mut self, ctx: &egui::Context, kept: &mut Kept, machine: &Machine, sends: Sends, host: Option<&dyn Host>) -> Shown {
        let mut shown = Shown::default();
        if !self.open {
            return shown;
        }
        if self.takes_picture(ctx) {
            // A dialog that is not seen: the keys and the pointer do nothing behind the form meanwhile.
            let nothing =
                egui::Modal::new(egui::Id::unique("ide-report-picture")).frame(egui::Frame::NONE).backdrop_color(egui::Color32::TRANSPARENT);
            let _ = kit_shell::dialog::show(ctx, nothing, |_| {});
            return shown;
        }
        if self.of_file.follow() | self.of_journal.follow() {
            self.changed();
        }
        let before = kept.clone();
        let mut close = false;
        let modal = kit_shell::dialog::show(ctx, egui::Modal::new(egui::Id::unique("ide-report")), |ui| {
            ui.set_width(kit_shell::dialog::width(ctx, WIDTH));
            ui.horizontal(|ui| {
                ui.label(RichText::new(tl!("Report a bug")).strong().size(16.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    close |= kit_shell::icon::button(ui, kit_shell::icon::Icon::Close, true, tl!("Close")).clicked();
                });
            });
            ui.add_space(6.0);
            let height = (ctx.content_rect().height() - AROUND).max(80.0);
            // A bar beside what goes on, always there: nothing that is sent is out of sight without a sign of it.
            ui.spacing_mut().scroll = egui::style::ScrollStyle { foreground_color: true, ..egui::style::ScrollStyle::solid() };
            // Its whole height at the first frame: the form would grow at each one, and its buttons move.
            egui::ScrollArea::vertical().max_height(height).min_scrolled_height(height).show(ui, |ui| {
                if ui.available_width() >= TWO_COLUMNS {
                    ui.horizontal_top(|ui| {
                        let filled = ui.vertical(|ui| {
                            ui.set_width(FILLED);
                            self.fields(ui, kept, host);
                        });
                        // The room of the picture is there before it is taken, where the window has it: the boxes stay under the pointer.
                        let taken = matches!(self.picture, Picture::Here(..));
                        let picture = if taken { 0.0 } else { THUMBNAIL.y + ui.spacing().item_spacing.y };
                        let filled = filled.response.rect.height();
                        self.height = (filled + picture).min(height).max(filled);
                        ui.add_space(14.0);
                        ui.vertical(|ui| {
                            ui.set_min_height(self.height);
                            self.sent(ui, kept, machine, self.height);
                        });
                    });
                } else {
                    self.fields(ui, kept, host);
                    ui.add_space(8.0);
                    self.sent(ui, kept, machine, 240.0);
                }
            });
            ui.add_space(10.0);
            close |= self.ways_out(ui, kept, sends, &mut shown);
        });
        close |= modal.should_close();
        if close {
            self.close(kept);
        }
        shown.typed = *kept != before;
        shown
    }

    /// Follows the picture being taken: the form is away meanwhile, so that the picture is that of the window.
    fn takes_picture(&mut self, ctx: &egui::Context) -> bool {
        let Picture::Taking(since, slot) = &mut self.picture else { return false };
        let late = ctx.input(|input| input.time) - *since > PATIENCE;
        let Some(asked) = slot else {
            *slot = Some(WindowHost::of(ctx).screenshot(ctx.viewport_id(), MAX_PICTURE));
            ctx.request_repaint();
            return true;
        };
        let most = ctx.input(|input| input.max_texture_side);
        self.picture = match asked.take() {
            Some(Ok(image)) if image.size.iter().all(|side| *side <= most) => {
                let texture = ctx.load_texture("ide-report-picture", egui::ImageData::Color(image.clone()), egui::TextureOptions::LINEAR);
                Picture::Here(image, texture)
            }
            Some(Ok(_)) => Picture::Failed(says!("the window is too large")),
            Some(Err(error)) => Picture::Failed(Said::as_it_is(error.to_string())),
            None if late => Picture::Failed(says!("the system gave none")),
            None => {
                ctx.request_repaint_after(std::time::Duration::from_millis(50));
                return true;
            }
        };
        self.changed();
        false
    }

    /// What the user fills in.
    fn fields(&mut self, ui: &mut egui::Ui, kept: &mut Kept, host: Option<&dyn Host>) {
        let before = kept.clone();
        // What is on its way is what the form shows.
        if self.sending {
            ui.disable();
        }
        ui.horizontal(|ui| {
            egui::Frame::new().stroke(ui.visuals().widgets.inactive.bg_stroke).corner_radius(RADIUS).inner_margin(1).show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 1.0;
                for kind in Kind::ALL {
                    ui.selectable_value(&mut kept.kind, kind, kit_i18n::text(kind.title()));
                }
            });
            let typed = [&kept.title, &kept.description, &kept.contact].iter().any(|text| !text.is_empty());
            let ticked = self.of_file.is_on() || self.of_journal.is_on() || !matches!(self.picture, Picture::Off);
            let filled = typed || ticked || kept.kind != Kind::default();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add_enabled(filled, egui::Button::new(tl!("Clear"))).on_hover_text(tl!("Empty the form")).clicked() {
                    self.empty(kept);
                }
            });
        });
        ui.add_space(6.0);
        let mut edit = Title { text: std::mem::take(&mut kept.title), cut: false };
        let title = field(ui, tl!("Title"), TextEdit::singleline(&mut edit).return_key(None));
        kept.title = edit.text;
        self.title_cut = edit.cut || (self.title_cut && !title.changed());
        if self.title_cut {
            let cut = tf!("A title holds {most} characters: the rest was cut.", most = MOST_ON_A_LINE);
            ui.label(RichText::new(cut).color(ui.visuals().warn_fg_color).small());
        }
        self.enter = match self.enter {
            Some(0) => {
                title.request_focus();
                None
            }
            Some(frames) => {
                ui.ctx().request_repaint();
                Some(frames - 1)
            }
            None => None,
        };
        let label = ui.label(RichText::new(tl!("Description")).weak()).id;
        // A long text scrolls in its field: what there is to tick stays in view.
        egui::ScrollArea::vertical().id_salt("ide-report-description").max_height(DESCRIPTION).show(ui, |ui| {
            let edit = TextEdit::multiline(&mut kept.description)
                .char_limit(MOST_TYPED)
                .desired_rows(6)
                .desired_width(f32::INFINITY)
                .hint_text(tl!("What you did, what happened, what you expected.\nKeep it generic: no name of a client or of a real project."));
            ui.add(edit).labelled_by(label);
        });
        ui.add_space(6.0);
        ui.label(RichText::new(tl!("Add to the report")).weak());
        self.ticks(ui, host);
        ui.add_space(6.0);
        field(
            ui,
            tl!("To answer you (optional)"),
            TextEdit::singleline(&mut kept.contact).char_limit(MOST_ON_A_LINE).return_key(None).hint_text(tl!("An e-mail address or a GitHub name")),
        );
        // Before the report is shown and leaves, in this same frame.
        if *kept != before {
            self.changed();
        }
    }

    /// The parts to tick, each with what it can name.
    fn ticks(&mut self, ui: &mut egui::Ui, host: Option<&dyn Host>) {
        let mut on = !matches!(self.picture, Picture::Off);
        let mut take = false;
        let shows = tl!("Shows names, addresses and folders: nothing in it is hidden.");
        let picture = tick(ui, &mut on, true, tl!("A picture of the window"), shows);
        if std::mem::take(&mut self.to_picture) {
            picture.request_focus();
        }
        if picture.changed() {
            self.to_picture = on && picture.has_focus();
            self.changed();
            self.picture = Picture::Off;
            take = on;
        }
        match &self.picture {
            Picture::Here(image, texture) => {
                ui.horizontal_top(|ui| {
                    ui.set_min_height(THUMBNAIL.y);
                    ui.add_space(ui.spacing().icon_width + ui.spacing().icon_spacing);
                    let shown = egui::Image::new(texture).fit_to_exact_size(THUMBNAIL).maintain_aspect_ratio(true);
                    ui.add(shown.alt_text(tl!("The picture of the window"))).on_hover_ui(|ui| {
                        ui.set_max_width(READABLE.x);
                        ui.add(egui::Image::new(texture).fit_to_exact_size(READABLE).maintain_aspect_ratio(true));
                    });
                    ui.vertical(|ui| {
                        take |= ui.button(tl!("Take again")).clicked();
                        if ui.button(tl!("Copy picture")).clicked() {
                            ui.ctx().copy_image(ColorImage::clone(image));
                            self.said = Some(says!("The picture is on the clipboard."));
                        }
                    });
                });
            }
            Picture::Failed(why) => refused(ui, &tf!("No picture: {why}", why)),
            Picture::Off | Picture::Taking(..) => {}
        }
        if take {
            self.picture = Picture::Taking(ui.input(|input| input.time), None);
            ui.ctx().request_repaint();
        }
        let name = self.file.as_deref().map_or_else(|| tl!("The text of the function shown").to_owned(), |file| tf!("The text of {file}", file));
        let file = host.zip(self.file.as_deref()).map(|(host, file)| (host, json!({ "file": file })));
        if part(ui, &mut self.of_file, file, &name, tl!("The whole file as it is written, with its names and its constants.")) {
            self.changed();
        }
        let journal = host.map(|host| (host, json!({ "journal": true })));
        let (lines, edits) = (tl!("The last lines of the journal"), tl!("The last edits, with the names of the files and what was typed."));
        if part(ui, &mut self.of_journal, journal, lines, edits) {
            self.changed();
        }
    }

    /// The report as it leaves.
    fn made(&mut self, kept: &Kept, machine: &Machine) -> &Report {
        let attached: Vec<&str> = [&self.of_file, &self.of_journal].into_iter().filter_map(Part::text).collect();
        let picture = match &self.picture {
            Picture::Here(image, _) => Some(image.size),
            _ => None,
        };
        self.made.get_or_insert_with(|| {
            let Kept { kind, title, description, contact, filled: _ } = kept;
            report(&Draft { kind: *kind, title, description, contact, picture, attached: &attached }, machine)
        })
    }

    /// Exactly what is sent, `height` high with its name.
    fn sent(&mut self, ui: &mut egui::Ui, kept: &Kept, machine: &Machine, height: f32) {
        let label = ui.label(RichText::new(tl!("Exactly what is sent")).weak()).id;
        let height = (height - ui.text_style_height(&egui::TextStyle::Body) - ui.spacing().item_spacing.y).max(160.0);
        let mut text = self.made(kept, machine).text.as_str();
        egui::ScrollArea::vertical().id_salt("ide-report-sent").max_height(height).show(ui, |ui| {
            let rows = (height / ui.text_style_height(&egui::TextStyle::Monospace)).floor() as usize;
            let shown =
                TextEdit::multiline(&mut text).font(egui::TextStyle::Monospace).desired_width(f32::INFINITY).desired_rows(rows.saturating_sub(1));
            ui.add(shown).labelled_by(label);
        });
    }

    /// Who reads what each button gives, or what the last one did.
    fn about_the_ways(&self, ui: &mut egui::Ui, sends: Sends) {
        if let Some(said) = &self.said {
            ui.label(said.to_string());
        } else if self.sending {
            // No spinner: it would draw the window at each frame for as long as the sending lasts.
            ui.label(tl!("Sending…"));
        } else if let Some(end) = self.ended {
            let said = RichText::new(says(end).to_string());
            if end.is_ok() {
                ui.label(said);
            } else {
                ui.label(said.color(ui.visuals().warn_fg_color));
                // Now more than before: the way that is left is public.
                ui.label(RichText::new(public()).weak());
            }
        } else {
            match sends {
                Sends::No => {}
                Sends::Off => drop(ui.label(RichText::new(tl!("This computer does not send reports (LABCRAFT_NO_SEND).")).weak())),
                Sends::Yes => {
                    let send = tf!("{send} goes to the maintainers of LabCraft, in a private place. No account needed.", send = tl!("Send"));
                    ui.label(RichText::new(send).weak());
                }
            }
            ui.label(RichText::new(public()).weak());
        }
    }

    /// The last rows: what each way out is, then their buttons. Whether the user closes the form there.
    fn ways_out(&mut self, ui: &mut egui::Ui, kept: &Kept, sends: Sends, shown: &mut Shown) -> bool {
        // The height of its two lines whatever it says: the buttons stay under the pointer.
        let lines = if sends == Sends::No { 1.0 } else { 2.0 };
        let height = lines * ui.text_style_height(&egui::TextStyle::Body) + (lines - 1.0) * ui.spacing().item_spacing.y;
        ui.vertical(|ui| {
            ui.set_min_height(height);
            self.about_the_ways(ui, sends);
        });
        ui.add_space(6.0);
        if self.ended == Some(Ok(())) {
            let mut close = false;
            kit_shell::dialog::buttons(ui, &[], &[()], |ui, ()| {
                let button = primary_button(ui, tl!("Close"));
                if std::mem::take(&mut self.to_main) {
                    button.request_focus();
                }
                close |= button.clicked();
            });
            return close;
        }
        let waits = matches!(self.of_file, Part::Asked(_)) || matches!(self.of_journal, Part::Asked(_));
        // The form of GitHub asks for a description of a bug, but takes what is ticked for one.
        let missing = if kept.title.trim().is_empty() {
            Some(tl!("Give it a title first"))
        } else if kept.kind == Kind::Bug && kept.description.trim().is_empty() {
            Some(tl!("Describe the bug first"))
        } else {
            None
        };
        let ready = missing.is_none() && !waits;
        let why = missing.unwrap_or(if self.sending { tl!("Sending…") } else { tl!("Reading…") });
        let (mut leaves, mut opens, mut copies) = (false, false, false);
        let all = [Last::Send, Last::Open, Last::Copy];
        let end = if sends == Sends::Yes { &all[..] } else { &all[1..] };
        ui.add_enabled_ui(!self.sending, |ui| {
            kit_shell::dialog::buttons(ui, &[], end, |ui, last| match last {
                Last::Send => {
                    let name = match self.ended {
                        _ if self.sending => tl!("Sending…"),
                        Some(Err(_)) => tl!("Try again"),
                        _ => tl!("Send"),
                    };
                    let send = ui.add_enabled_ui(ready, |ui| primary_button(ui, name)).inner;
                    if std::mem::take(&mut self.to_main) {
                        send.request_focus();
                    }
                    leaves |= send.on_disabled_hover_text(why).clicked();
                }
                Last::Open => {
                    let open = ui.add_enabled_ui(ready, |ui| match sends {
                        Sends::Yes => ui.button(kit_i18n::text(OPEN_ISSUE)),
                        Sends::No | Sends::Off => primary_button(ui, kit_i18n::text(OPEN_ISSUE)),
                    });
                    opens |= open.inner.on_disabled_hover_text(why).clicked();
                }
                Last::Copy => copies |= ui.add_enabled(!waits, egui::Button::new(tl!("Copy report"))).clicked(),
            });
        });
        let Some(made) = &self.made else { return false };
        if leaves {
            let picture = match &self.picture {
                Picture::Here(image, _) => Some(image.clone()),
                _ => None,
            };
            shown.sends = Some(Sending { text: made.text.clone(), picture });
            (self.sending, self.said, self.ended) = (true, None, None);
        }
        if copies {
            ui.ctx().copy_text(made.text.clone());
            self.said = Some(says!("The report is on the clipboard."));
        }
        if opens {
            shown.opens = Some(made.link.clone());
            // In the form of a bug, a picture pasted anywhere but in `More` is lost (`labcraft_engine::bug_report`).
            let bug = kept.kind == Kind::Bug;
            // One thing at a time on the clipboard: the text first, which `Copy picture` comes after.
            self.said = Some(match (&self.picture, made.fits) {
                // The page that opens takes the focus, without which a browser refuses the clipboard.
                (Picture::Here(..), true) if cfg!(target_arch = "wasm32") => {
                    if bug {
                        says!("Then {copy}, and paste it under More.", copy = says!("Copy picture"))
                    } else {
                        says!("Then {copy}, and paste it in the issue.", copy = says!("Copy picture"))
                    }
                }
                (Picture::Here(image, _), true) => {
                    ui.ctx().copy_image(ColorImage::clone(image));
                    if bug {
                        says!("The picture is on the clipboard: paste it under More.")
                    } else {
                        says!("The picture is on the clipboard: paste it in the issue.")
                    }
                }
                (picture, false) => {
                    ui.ctx().copy_text(made.text.clone());
                    match picture {
                        Picture::Here(..) if bug => {
                            says!(
                                "The report is too long for a link: it is on the clipboard, paste it in the issue. Then {copy}, and paste it under More.",
                                copy = says!("Copy picture"),
                            )
                        }
                        Picture::Here(..) => {
                            says!(
                                "The report is too long for a link: it is on the clipboard, paste it in the issue. Then {copy}, and paste it too.",
                                copy = says!("Copy picture"),
                            )
                        }
                        _ => says!("The report is too long for a link: it is on the clipboard, paste it in the issue."),
                    }
                }
                _ => says!("The issue is in your browser: read it there, then submit it."),
            });
        }
        false
    }
}

/// The title tells the user when an insertion did not fit. Limit the insertion itself, so that typing in
/// the middle of a full title never costs the last character.
struct Title {
    text: String,
    cut: bool,
}

impl egui::TextBuffer for Title {
    fn is_mutable(&self) -> bool {
        true
    }

    fn as_str(&self) -> &str {
        &self.text
    }

    fn insert_text(&mut self, text: &str, at: egui::text::CharIndex) -> usize {
        let room = MOST_ON_A_LINE.saturating_sub(self.text.chars().count());
        if let Some((end, _)) = text.char_indices().nth(room) {
            self.cut = true;
            return self.text.insert_text(text.get(..end).unwrap_or_default(), at);
        }
        self.text.insert_text(text, at)
    }

    fn delete_char_range(&mut self, range: std::ops::Range<egui::text::CharIndex>) {
        self.text.delete_char_range(range);
    }

    fn type_id(&self) -> std::any::TypeId {
        std::any::TypeId::of::<Self>()
    }
}

/// A field under its name. Enter leaves the keyboard in one of a line: a field behind the form would take it.
fn field(ui: &mut egui::Ui, name: &str, edit: TextEdit<'_>) -> egui::Response {
    let label = ui.label(RichText::new(name).weak());
    let response = ui.add(edit.desired_width(f32::INFINITY)).labelled_by(label.id);
    ui.add_space(6.0);
    response
}

/// A box to tick, and under it what it can name.
fn tick(ui: &mut egui::Ui, on: &mut bool, enabled: bool, name: &str, says: &str) -> egui::Response {
    let response = ui.add_enabled(enabled, egui::Checkbox::new(on, name)).on_disabled_hover_text(tl!("No function is shown"));
    under(ui, |ui| {
        ui.label(RichText::new(says).weak().small());
    });
    response
}

/// What goes under a box, at its text.
fn under(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let left = (ui.spacing().icon_width + ui.spacing().icon_spacing).round() as i8;
    egui::Frame::new().inner_margin(egui::Margin { left, ..egui::Margin::ZERO }).show(ui, add);
}

fn refused(ui: &mut egui::Ui, why: &str) {
    under(ui, |ui| {
        ui.label(RichText::new(why).color(ui.visuals().warn_fg_color).small());
    });
}

/// The box of a part that the session gives: `asks`, the session and what to ask it for, none where it has nothing to give.
/// Whether the report changes at once.
fn part(ui: &mut egui::Ui, part: &mut Part, asks: Option<(&dyn Host, Value)>, name: &str, says: &str) -> bool {
    let mut on = part.is_on();
    // In place of what the box says: a line more would move the boxes under it for a frame or two.
    let says = if matches!(part, Part::Asked(_)) { tl!("Reading…") } else { says };
    let changed = tick(ui, &mut on, asks.is_some(), name, says).changed();
    if changed {
        *part = match asks {
            Some((host, params)) if on => Part::Asked(host.send(keys::BUG_REPORT, params)),
            _ => Part::Off,
        };
        // The answer may be there already.
        ui.ctx().request_repaint();
    }
    if let Part::Refused(why) = part {
        refused(ui, &kit_i18n::message(why));
    }
    changed
}

/// The name of the button of the top bar.
pub fn hover() -> &'static str {
    table::name(keys::REPORT_BUG).trim_end_matches('…')
}
