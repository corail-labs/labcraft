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
    /// The question without an answer, and the folder that it is on.
    asking: Option<(String, Reply)>,
    /// The folder and the check that the answer is for.
    answer: Option<(String, u64, Result<Rc<Look>, String>)>,
    /// `Copy into the project`, rather than the link.
    copy: bool,
    /// The command sent, and whether it copies.
    adding: Option<(bool, Reply)>,
    /// Why the session did not add it, until the folder or the choice changes.
    refused: Option<Said>,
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
            // A command sent before is still followed, and the keyboard goes back where it was.
            *self = Dialog { keyboard: self.keyboard, adding: self.adding.take(), ..Dialog::default() };
        }
        self.keyboard.open(again);
        self.open = true;
    }

    /// A folder chosen by the dialog of the system.
    pub fn chosen(&mut self, folder: String) {
        self.from = folder;
        self.typed = Some(f64::NEG_INFINITY);
        self.refused = None;
    }

    fn close(&mut self, ctx: &egui::Context) {
        self.open = false;
        self.asking = None;
        self.keyboard.close(ctx);
    }

    /// Takes the answers that came, and looks at the folder given when it must be.
    fn follow(&mut self, ctx: &egui::Context, given: &Given<'_>) -> Option<Wanted> {
        if let Some((folder, reply)) = self.asking.take() {
            match reply.take() {
                None => self.asking = Some((folder, reply)),
                Some(answer) => {
                    let look = answer.map_err(|error| error.message);
                    let look = look.and_then(|look| serde_json::from_value::<Look>(look).map_err(|error| error.to_string()));
                    self.answer = Some((folder, given.checks, look.map(Rc::new)));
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
                self.asking = Some((folder.clone(), given.host.send("library.look", json!({ "from": folder, "blocks": true }))));
            }
        }
        if self.asking.is_some() || self.adding.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
        match self.take_added()? {
            Ok(added) => {
                self.close(ctx);
                Some(added)
            }
            Err(why) => {
                self.refused = Some(why);
                None
            }
        }
    }

    /// What the command sent came to, once.
    fn take_added(&mut self) -> Option<Result<Wanted, Said>> {
        let (copied, answer) = self.adding.as_ref().and_then(|(copied, reply)| Some((*copied, reply.take()?)))?;
        self.adding = None;
        Some(answer.map(|answer| Wanted::Added { copied, answer }).map_err(|error| Said::message(error.message)))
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
        match look.mode(self.copy).refused() {
            Some(why) => Err(kit_i18n::message(why)),
            None if self.adding.is_some() => Err(tl!("It is being added").to_owned()),
            None => Ok(Rc::clone(look)),
        }
    }

    fn add(&mut self, host: &dyn Host) {
        let mode = if self.copy { "copy" } else { "link" };
        self.refused = None;
        let reply = host.send("library.add", json!({ "from": folder_of(&self.from), "mode": mode }));
        self.adding = Some((self.copy, reply));
    }

    /// The dialog, while it is open: what it asks of the window.
    pub fn show(&mut self, ctx: &egui::Context, given: &Given<'_>) -> Option<Wanted> {
        if !self.open {
            self.keyboard.give_back(ctx);
            if self.adding.is_some() {
                ctx.request_repaint_after(std::time::Duration::from_millis(50));
            }
            return self.take_added()?.ok();
        }
        self.keyboard.before(ctx);
        let mut wanted = self.follow(ctx, given);
        if !self.open {
            return wanted;
        }
        // The one that can be done is chosen: a folder of another drive can only be copied.
        if let Some(Ok(look)) = self.known()
            && look.mode(self.copy).refused().is_some()
            && look.mode(!self.copy).refused().is_none()
        {
            self.copy = !self.copy;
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
    fn content(&mut self, ui: &mut egui::Ui, given: &Given<'_>, wanted: &mut Option<Wanted>, add: &mut bool) {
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
            let field = ui.add(field).accessible_name(label);
            self.keyboard.enter(&field);
            if field.changed() {
                self.typed = Some(given.now);
                self.refused = None;
            }
            if field.has_focus() && ui.input(|input| input.key_pressed(Key::Enter)) {
                // The folder typed is looked at now; once it is known, Enter adds the library.
                match self.known() {
                    None => self.typed = Some(f64::NEG_INFINITY),
                    Some(_) => *add = true,
                }
            }
            let button = ui.button(choose);
            dialog::ring(ui, &button);
            if button.clicked() {
                *wanted = Some(Wanted::Folder);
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
        let before = self.copy;
        for copy in [false, true] {
            self.choice(ui, &look, copy);
            dialog::gap(ui, dialog::ROW);
        }
        if before != self.copy {
            self.refused = None;
        }
        if let Some(why) = &self.refused {
            wrong(ui, &why.to_string());
        }
    }

    /// One of the two modes: its name, what it means, and why it cannot be chosen.
    fn choice(&mut self, ui: &mut egui::Ui, look: &Look, copy: bool) {
        let (name, means) = if copy {
            (table::name("library.copy_into_project"), tl!("The project has all it needs. A change made in that folder no longer comes here."))
        } else {
            (
                tl!("Link to the folder"),
                tl!("A change made in that folder changes this project too. Whoever gets this project needs the folder as well."),
            )
        };
        let mode = look.mode(copy);
        let can = mode.refused().is_none();
        let chosen = self.copy == copy && can;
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
            if let Some(why) = mode.refused().filter(|_| look.stopped().is_none()) {
                under(ui, RichText::new(kit_i18n::message(why)).color(tokens.danger));
            }
            radio.clicked()
        });
        // The whole of it, and not the circle alone; the keyboard goes to the circle.
        let pressed = can && ui.interact(card.response.rect, ui.scope_id().with(("mode", copy)), egui::Sense::CLICK).clicked();
        if card.inner || pressed {
            self.copy = copy;
        }
    }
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
            ui.add(egui::Label::new(description).wrap());
        }
        blocks(ui, look, theme);
        let public = look.functions.iter().filter(|function| !function.private).count();
        weak(
            ui,
            if look.truncated {
                tf!("More than {count} public functions.", count = public)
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
}
