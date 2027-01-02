//! The dialog `Add library` (ide.md 4): the folder of a library, what it holds and what stops it, read by `library.look` before the click,
//! then a link to that folder or a copy of it in the project. The window never waits for the session: an answer for a folder given
//! before is never shown for the next one.

use std::rc::Rc;

use egui::{Key, RichText, Vec2};
use kit_i18n::{Said, tf, tl, tn};
use kit_shell::dialog;
use kit_shell::theme::{self, Tokens};
use labcraft_diagram::Drawing;
use labcraft_editor::Theme;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::host::{Host, Reply};
use crate::linking::named;
use crate::table;

/// The width of the dialog, and the most of the height of its window that it takes.
const WIDTH: f32 = 480.0;
const SHARE: f32 = 0.85;
/// A folder typed is looked at once the keys stopped for this long, in seconds *(proposed)*.
const PAUSE: f64 = 0.4;
/// The most of the height of a block of its functions *(proposed)*.
const BLOCK: f32 = 56.0;
/// The most lines of its description, so that the two choices stay near *(proposed)*.
const MAX_LINES: usize = 4;
/// The longest name that the button bears whole: a button is never cut by its dialog *(proposed)*.
const MAX_NAME: usize = 32;

/// A public function of the library, and its block.
#[derive(Debug, Deserialize)]
struct Function {
    private: bool,
    #[serde(default)]
    block: Option<Drawing>,
}

/// A library that this one uses.
#[derive(Debug, Deserialize)]
struct Used {
    library: String,
    from: String,
}

#[derive(Debug, Deserialize)]
struct Refused {
    message: String,
    /// The libraries of the project that use one of those that the copy brings.
    #[serde(default)]
    needs: Vec<String>,
}

/// What `library.add` would do in a mode, or why it would not.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Mode {
    error: Option<Refused>,
    /// All those that a copy makes.
    libraries: Vec<String>,
}

impl Mode {
    fn refused(&self) -> Option<&str> {
        self.error.as_ref().map(|refused| refused.message.as_str())
    }
}

/// What `library.look` gives.
#[derive(Debug, Deserialize)]
struct Look {
    name: String,
    version: Option<String>,
    description: Option<String>,
    functions: Vec<Function>,
    uses: Vec<Used>,
    truncated: bool,
    link: Mode,
    copy: Mode,
}

impl Look {
    /// What stops both modes, when it is one thing: said once, over the two.
    fn stopped(&self) -> Option<&str> {
        self.link.refused().filter(|why| self.copy.refused() == Some(why))
    }

    fn mode(&self, copy: bool) -> &Mode {
        if copy { &self.copy } else { &self.link }
    }

    /// Why one of the two cannot be chosen while the other can. A copy that other libraries need too is made once this one is linked.
    fn refused_alone(&self, copy: bool) -> Option<String> {
        if self.stopped().is_some() {
            return None;
        }
        let refused = self.mode(copy).error.as_ref()?;
        if !copy || refused.needs.is_empty() || self.link.refused().is_some() {
            return Some(kit_i18n::message(&refused.message));
        }
        Some(tf!(
            "A library that comes with {name} is used by {others} too. Link {name} first: `Copy into the project`, in its menu, then copies them together.",
            name = &self.name,
            others = named(refused.needs.iter().cloned()).to_string()
        ))
    }
}

/// A command sent.
struct Adding {
    copies: bool,
    reply: Reply,
}

/// The dialog, open or not.
#[derive(Default)]
pub(crate) struct Dialog {
    open: bool,
    keyboard: dialog::Keyboard,
    place: dialog::Place,
    from: String,
    /// When the folder was typed last, until it is looked at; at once for one chosen.
    typed: Option<f64>,
    /// The question without an answer, the folder that it is on, and the check of the project when it was sent.
    asking: Option<(String, u64, Reply)>,
    /// The folder and the check that the answer is for, at least.
    answer: Option<(String, u64, Result<Rc<Look>, String>)>,
    /// The mode that the user chose, `Copy into the project` or the link: none as long as they chose none.
    picked: Option<bool>,
    /// The command sent for what the dialog shows.
    adding: Option<Adding>,
    /// Those sent before the dialog was closed, or before the folder or the choice changed: each says what it came to in the status bar.
    left: Vec<Adding>,
    /// Why the session did not add it, until the folder or the choice changes.
    refused: Option<Said>,
}

impl Adding {
    /// What it came to, once its answer is there.
    fn came_to(&self) -> Option<Wanted> {
        Some(match self.reply.take()? {
            Ok(answer) => Wanted::Added { copied: self.copies, answer },
            Err(error) => Wanted::Refused(Said::message(error.message)),
        })
    }
}

/// What the dialog is given at each frame.
pub(crate) struct Given<'a> {
    pub host: &'a dyn Host,
    /// `Published::checks`: what stops a library changes with the project.
    pub checks: u64,
    pub theme: Theme,
    pub now: f64,
}

/// What it asks of the window.
#[derive(Debug, PartialEq)]
pub(crate) enum Wanted {
    /// A folder of the disk, asked by the dialog of the system.
    Folder,
    /// The library was added: the answer of the command.
    Added { copied: bool, answer: Value },
    /// It was not, and the dialog shows something else by now.
    Refused(Said),
}

/// A folder as the user gives it: the quotes that `Copy as path` of Windows puts around it are no part of it.
fn folder_of(typed: &str) -> &str {
    let typed = typed.trim();
    typed.strip_prefix('"').and_then(|typed| typed.strip_suffix('"')).unwrap_or(typed)
}

impl Dialog {
    pub fn open(&mut self) {
        let again = self.open;
        if !again {
            // The commands sent before are still followed, and the keyboard goes back where it was.
            *self = Dialog { keyboard: self.keyboard, left: std::mem::take(&mut self.left), ..Dialog::default() };
        }
        self.keyboard.open(again);
        self.open = true;
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// A folder chosen by the dialog of the system, the same as before too: it can have been mended meanwhile.
    pub fn chosen(&mut self, folder: String) {
        self.from = folder;
        self.changed();
        self.look_again();
    }

    /// The folder or the choice changed: what was said, and what a command sent will say, is of another one.
    fn changed(&mut self) {
        self.refused = None;
        self.left.extend(self.adding.take());
    }

    /// The folder given is looked at now, whatever is known of it.
    fn look_again(&mut self) {
        self.typed = Some(f64::NEG_INFINITY);
        self.asking = None;
        self.answer = None;
    }

    fn close(&mut self, ctx: &egui::Context) {
        self.open = false;
        self.asking = None;
        self.changed();
        self.keyboard.close(ctx);
    }

    /// Takes the answers that came, and looks at the folder given when it must be.
    fn follow(&mut self, ctx: &egui::Context, given: &Given<'_>) -> Option<Wanted> {
        if let Some((folder, checks, reply)) = self.asking.take() {
            match reply.take() {
                None => self.asking = Some((folder, checks, reply)),
                Some(answer) => {
                    let look = answer.map_err(|error| error.message);
                    let look = look.and_then(|look| serde_json::from_value::<Look>(look).map_err(|error| error.to_string()));
                    self.answer = Some((folder, checks, look.map(Rc::new)));
                }
            }
        }
        let folder = folder_of(&self.from).to_owned();
        let known = self.answer.as_ref().is_some_and(|(of, checks, _)| *of == folder && *checks == given.checks);
        if folder.is_empty() {
            self.answer = None;
        } else if !known && self.asking.is_none() && self.adding.is_none() {
            let left = self.typed.map_or(0.0, |typed| typed + PAUSE - given.now);
            if left > 0.0 {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
            } else {
                self.typed = None;
                let reply = given.host.send("library.look", json!({ "from": folder, "blocks": true }));
                self.asking = Some((folder, given.checks, reply));
            }
        }
        if self.asking.is_some() || self.adding.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
        let adding = self.adding.as_ref()?;
        let came = adding.came_to()?;
        self.adding = None;
        match came {
            Wanted::Refused(why) => {
                self.refused = Some(why);
                None
            }
            added => {
                self.close(ctx);
                Some(added)
            }
        }
    }

    /// What the commands left behind came to, each once.
    fn follow_left(&mut self, ctx: &egui::Context) -> Vec<Wanted> {
        let mut came = Vec::new();
        self.left.retain(|adding| {
            let now = adding.came_to();
            let waits = now.is_none();
            came.extend(now);
            waits
        });
        if !self.left.is_empty() {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
        came
    }

    /// Whether the library is copied: what the user chose, the link when they chose nothing, or the other when it alone can be done, as for
    /// a folder of another drive.
    fn copies(&self) -> bool {
        let picked = self.picked.unwrap_or(false);
        match self.known() {
            Some(Ok(look)) if look.mode(picked).refused().is_some() && look.mode(!picked).refused().is_none() => !picked,
            _ => picked,
        }
    }

    /// What was read of the folder given, even if the project was checked since: `None` while it is read.
    fn known(&self) -> Option<&Result<Rc<Look>, String>> {
        let folder = folder_of(&self.from);
        self.answer.as_ref().filter(|(of, _, _)| of == folder).map(|(_, _, look)| look)
    }

    /// The library to add, or why none can be now.
    fn ready(&self) -> Result<Rc<Look>, String> {
        if folder_of(&self.from).is_empty() {
            return Err(tl!("Choose the folder of a library first").to_owned());
        }
        let look = match self.known() {
            None => return Err(tl!("Reading…").to_owned()),
            Some(Err(why)) => return Err(kit_i18n::message(why)),
            Some(Ok(look)) => look,
        };
        match look.mode(self.copies()).refused() {
            Some(why) => Err(kit_i18n::message(why)),
            None if self.adding.is_some() => Err(tl!("It is being added").to_owned()),
            None => Ok(Rc::clone(look)),
        }
    }

    fn add(&mut self, host: &dyn Host) {
        let copies = self.copies();
        let mode = if copies { "copy" } else { "link" };
        self.refused = None;
        let reply = host.send("library.add", json!({ "from": folder_of(&self.from), "mode": mode }));
        self.adding = Some(Adding { copies, reply });
    }

    /// The dialog, while it is open: what it asks of the window.
    pub fn show(&mut self, ctx: &egui::Context, given: &Given<'_>) -> Vec<Wanted> {
        let mut wanted = self.follow_left(ctx);
        if !self.open {
            self.keyboard.give_back(ctx);
            return wanted;
        }
        self.keyboard.before(ctx);
        wanted.extend(self.follow(ctx, given));
        if !self.open {
            return wanted;
        }
        let title = table::name("library.add").trim_end_matches('…');
        let room = dialog::room(ctx, WIDTH, SHARE);
        let id = egui::Id::unique("ide-add-library");
        let (mut close, mut add) = (false, false);
        let modal = egui::Modal::new(id).area(self.place.area(ctx, id, title)).frame(dialog::frame(ctx));
        let modal = dialog::show(ctx, modal, |ui| {
            ui.set_width(room.x);
            let bottom = ui.cursor().top() + room.y;
            close = dialog::title(ui, title, &mut self.place);
            dialog::gap(ui, dialog::GROUP);
            let footer = dialog::FOOTER + ui.spacing().interact_size.y;
            let most = (bottom - ui.cursor().top() - footer).max(0.0);
            let content = egui::ScrollArea::vertical().id_salt(id.with("content")).max_height(most).auto_shrink([false, true]);
            // All that the dialog can have at once: else it would grow frame after frame, its buttons moving under the pointer.
            let content = content.min_scrolled_height(most);
            content.show(ui, |ui| self.content(ui, given, &mut wanted, &mut add));
            dialog::gap(ui, dialog::FOOTER);
            let ready = self.ready();
            dialog::end(ui, &[true, false], |ui, main| {
                if main {
                    let text = ready.as_ref().map_or_else(|_| tl!("Add").to_owned(), |look| tf!("Add {name}", name = short(&look.name)));
                    let button = ui.add_enabled_ui(ready.is_ok(), |ui| theme::primary_button(ui, &text)).inner;
                    dialog::ring(ui, &button);
                    add |= button.clicked();
                    if let Err(why) = &ready {
                        button.on_disabled_hover_text(why);
                    }
                } else {
                    let button = ui.button(tl!("Cancel"));
                    dialog::ring(ui, &button);
                    close |= button.clicked();
                }
            });
            add &= ready.is_ok();
        });
        if close || modal.should_close() {
            self.close(ctx);
        } else if add {
            self.add(given.host);
        }
        wanted
    }

    /// What is between the title and the buttons. `add`: Enter in the field.
    fn content(&mut self, ui: &mut egui::Ui, given: &Given<'_>, wanted: &mut Vec<Wanted>, add: &mut bool) {
        let label = tl!("Folder of the library");
        ui.label(RichText::new(label).weak());
        dialog::gap(ui, dialog::TIGHT);
        let choose = tl!("Choose…");
        ui.horizontal(|ui| {
            let button = egui::WidgetText::from(choose).into_galley(ui, None, f32::INFINITY, egui::TextStyle::Button).size().x;
            let after = button + 2.0 * ui.spacing().button_padding.x + ui.spacing().item_spacing.x;
            let width = (ui.available_width() - after - 4.0).max(24.0);
            let hint = tl!("../bench_a/meas");
            let field = egui::TextEdit::singleline(&mut self.from).hint_text(hint).desired_width(width).return_key(None);
            let mut field = ui.add(field).accessible_name(label);
            let whole = egui::WidgetText::from(self.from.as_str()).into_galley(ui, None, f32::INFINITY, egui::TextStyle::Body).size().x;
            if whole > width - 8.0 {
                field = field.on_hover_text(&self.from);
            }
            self.keyboard.enter(&field);
            if field.changed() {
                self.typed = Some(given.now);
                self.changed();
            }
            if ui.memory(|memory| memory.has_focus(field.id)) && ui.input(|input| input.key_pressed(Key::Enter)) {
                // The folder typed is looked at now, and again when it was refused; once the library can be added, Enter adds it.
                if self.ready().is_ok() {
                    *add = true;
                } else if self.adding.is_none() {
                    self.look_again();
                }
            }
            let button = ui.button(choose);
            dialog::ring(ui, &button);
            if button.clicked() {
                wanted.push(Wanted::Folder);
            }
        });
        if folder_of(&self.from).is_empty() {
            let says = tl!("A library of another project. What it holds is shown here before it is added.");
            dialog::gap(ui, dialog::ROW);
            ui.add(egui::Label::new(RichText::new(says).weak()).wrap());
            return;
        }
        let look = match self.known() {
            None => {
                dialog::gap(ui, dialog::ROW);
                ui.label(RichText::new(tl!("Reading…")).weak());
                return;
            }
            Some(Err(why)) => {
                dialog::gap(ui, dialog::ROW);
                wrong(ui, &kit_i18n::message(why));
                return;
            }
            Some(Ok(look)) => Rc::clone(look),
        };
        dialog::gap(ui, dialog::GROUP);
        described(ui, &look, given.theme);
        if let Some(why) = look.stopped() {
            dialog::gap(ui, dialog::ROW);
            wrong(ui, &kit_i18n::message(why));
        }
        dialog::gap(ui, dialog::GROUP);
        let before = self.copies();
        for copy in [false, true] {
            if choice(ui, &look, copy, before == copy) && before != copy {
                self.picked = Some(copy);
                self.changed();
            }
            dialog::gap(ui, dialog::ROW);
        }
        if let Some(why) = &self.refused {
            wrong(ui, &why.to_string());
        }
    }
}

/// One of the two modes: its name, what it means, and why it cannot be chosen; whether it is pressed.
fn choice(ui: &mut egui::Ui, look: &Look, copy: bool, chosen: bool) -> bool {
    let (name, means) = if copy {
        (table::name("library.copy_into_project"), tl!("The project has all it needs. A change made in that folder no longer comes here."))
    } else {
        (tl!("Link to the folder"), tl!("A change made in that folder changes this project too. Whoever gets this project needs the folder as well."))
    };
    let mode = look.mode(copy);
    let can = mode.refused().is_none();
    let chosen = chosen && can;
    let tokens = Tokens::of(ui.ctx());
    let stroke = if chosen { egui::Stroke::new(1.5, tokens.accent) } else { egui::Stroke::new(1.0, tokens.border) };
    let frame = egui::Frame::new().stroke(stroke).corner_radius(theme::RADIUS).inner_margin(egui::Margin::symmetric(10, 8));
    let card = frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        let radio = ui.add_enabled(can, egui::RadioButton::new(chosen, RichText::new(name).strong()));
        dialog::ring(ui, &radio);
        let under = |ui: &mut egui::Ui, text: RichText| {
            ui.horizontal_top(|ui| {
                ui.add_space(ui.spacing().icon_width + ui.spacing().icon_spacing);
                ui.add(egui::Label::new(text).wrap());
            });
        };
        ui.spacing_mut().item_spacing.y = 2.0;
        under(ui, RichText::new(means).weak());
        let with: Vec<&str> = mode.libraries.iter().map(String::as_str).filter(|library| *library != look.name).collect();
        if copy && !with.is_empty() {
            under(ui, RichText::new(tf!("It brings {libraries}, which it uses.", libraries = named(with).to_string())).weak());
        }
        if let Some(why) = look.refused_alone(copy) {
            under(ui, RichText::new(why).color(tokens.danger));
        }
        radio.clicked()
    });
    // The whole of it, and not the circle alone; the keyboard goes to the circle.
    let pressed = can && ui.interact(card.response.rect, ui.scope_id().with(("mode", copy)), egui::Sense::CLICK).clicked();
    card.inner || pressed
}

/// What the library is: a few of its blocks, then its name, its version, its description, what it offers and what it uses.
fn described(ui: &mut egui::Ui, look: &Look, theme: Theme) {
    let tokens = Tokens::of(ui.ctx());
    let weak = |ui: &mut egui::Ui, text: String| {
        ui.add(egui::Label::new(RichText::new(text).weak()).wrap());
    };
    egui::Frame::new().fill(tokens.hover).corner_radius(theme::RADIUS).inner_margin(egui::Margin::same(12)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = dialog::TIGHT;
        ui.horizontal(|ui| {
            let version = look.version.as_deref().unwrap_or_default();
            let most = ui.available_width() - if version.is_empty() { 0.0 } else { 80.0 };
            dialog::cut(ui, RichText::new(&look.name).strong(), most);
            ui.add(egui::Label::new(RichText::new(version).weak()).truncate());
        });
        if let Some(description) = &look.description {
            lines(ui, description);
        }
        blocks(ui, look, theme);
        let public = look.functions.iter().filter(|function| !function.private).count();
        weak(
            ui,
            if look.truncated {
                tf!("At least {count} public functions.", count = public)
            } else {
                tn!(public, "{n} public function.", "{n} public functions.")
            },
        );
        for (from, says) in [
            ("labcraft", kit_i18n::en!("It calls {libraries}, shipped with LabCraft.")),
            ("linked", kit_i18n::en!("It calls {libraries}, from other folders.")),
            ("project", kit_i18n::en!("It calls {libraries}, of this project.")),
            ("lib_path", kit_i18n::en!("It calls {libraries}, from a folder of libraries given to LabCraft.")),
        ] {
            let used: Vec<&str> = look.uses.iter().filter(|used| used.from == from).map(|used| used.library.as_str()).collect();
            if !used.is_empty() {
                weak(ui, kit_i18n::fill(kit_i18n::text(says), &[("libraries", &named(used).to_string())]));
            }
        }
    });
}

/// A text of the library, [`MAX_LINES`] at most, and the whole of it on hover.
fn lines(ui: &mut egui::Ui, text: &str) {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let mut job = egui::text::LayoutJob::simple(text.to_owned(), font, ui.visuals().text_color(), ui.available_width());
    job.wrap.max_rows = MAX_LINES;
    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    let cut = galley.elided;
    let label = ui.label(galley);
    if cut {
        label.on_hover_text(text);
    }
}

/// The blocks of its first public functions, as many as a row holds.
fn blocks(ui: &mut egui::Ui, look: &Look, theme: Theme) {
    let public = || look.functions.iter().filter(|function| !function.private);
    let mut left = ui.available_width();
    let gap = 10.0;
    let sized = |block: &Drawing| {
        let size = labcraft_editor::call_size(Some(block));
        let zoom = (BLOCK / size.y.max(1.0)).min(1.0);
        (zoom, size * zoom)
    };
    let mut row = Vec::new();
    for block in public().filter_map(|function| function.block.as_ref()) {
        let (zoom, size) = sized(block);
        if size.x > left {
            break;
        }
        left -= size.x + gap;
        row.push((block, zoom, size));
    }
    if row.is_empty() {
        return;
    }
    let height = row.iter().map(|(_, _, size)| size.y).fold(0.0, f32::max);
    let (area, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), egui::Sense::hover());
    let mut x = area.left();
    for (block, zoom, size) in row {
        labcraft_editor::paint_call(ui.painter(), ui.ctx(), theme, zoom, egui::pos2(x, area.center().y - size.y / 2.0), block);
        x += size.x + gap;
    }
}

fn short(name: &str) -> String {
    if name.chars().count() <= MAX_NAME { name.to_owned() } else { name.chars().take(MAX_NAME - 1).chain(['…']).collect() }
}

fn wrong(ui: &mut egui::Ui, why: &str) {
    ui.add(egui::Label::new(RichText::new(why).color(Tokens::of(ui.ctx()).danger)).wrap());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_copied_with_its_quotes_is_the_folder() {
        assert_eq!(folder_of(" \"D:\\bench a\\meas\" "), "D:\\bench a\\meas");
        assert_eq!(folder_of("../bench_a/meas"), "../bench_a/meas");
        assert_eq!(folder_of("\"half"), "\"half");
    }

    #[test]
    fn a_long_name_does_not_make_the_button_wider_than_the_dialog() {
        assert_eq!(short("meas"), "meas");
        assert_eq!(short(&"m".repeat(33)), format!("{}…", "m".repeat(31)));
    }

    fn look(link: bool, copy: bool) -> Result<Rc<Look>, String> {
        let mode = |can: bool| if can { json!({ "error": null }) } else { json!({ "error": { "message": "no" } }) };
        let look = json!({
            "name": "meas", "version": null, "description": null, "functions": [], "uses": [], "truncated": false,
            "link": mode(link), "copy": mode(copy),
        });
        serde_json::from_value(look).map(Rc::new).map_err(|error| error.to_string())
    }

    /// On another drive the copy is chosen, for that folder alone: the next one has the link again, or what the user chose.
    #[test]
    fn a_folder_that_can_only_be_copied_changes_nothing_for_the_next_one() {
        let mut dialog = Dialog { from: "meas".to_owned(), ..Dialog::default() };
        let copies = |dialog: &mut Dialog, link: bool, copy: bool| {
            dialog.answer = Some(("meas".to_owned(), 1, look(link, copy)));
            dialog.copies()
        };
        assert!(!copies(&mut dialog, true, true));
        assert!(copies(&mut dialog, false, true));
        assert!(!copies(&mut dialog, true, true), "the link, by default");
        dialog.picked = Some(true);
        assert!(!copies(&mut dialog, true, false));
        assert!(copies(&mut dialog, true, true), "what the user chose");
        assert!(!Dialog::default().copies());
    }
}
