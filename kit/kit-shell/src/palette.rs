//! The command palette (ide.md 5): every command of the IDE by its label, with its key, searched as quick insertion
//! searches ([`crate::fuzzy`]); Enter runs the one chosen, and a command that needs parameters opens them in a small
//! form. Typed as an id followed by a JSON object, `node.add {"call": "core.ge"}`, it runs that command with those
//! parameters, and a badge says whether the object is valid before Enter. A command that cannot run now is listed,
//! greyed, with the reason.
//!
//! The palette knows no command: the host gives the list each time it opens it, and runs what comes back.

use egui::{Color32, Key, RichText};
use kit_i18n::{Said, says, tc, tf, tl};
use serde_json::{Map, Value};

use crate::behind::in_front;
use crate::fuzzy;

/// At most this many rows are listed *(proposed)*: the search narrows the rest.
pub const MAX_ROWS: usize = 200;

/// A command, as the palette lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub id: String,
    pub label: String,
    /// Its name in English, which a search finds too.
    pub english: String,
    /// Its key, as the keymap shows it (`Ctrl+Shift+P`).
    pub key: Option<String>,
    pub state: State,
    /// Its parameters, in order.
    pub params: Vec<Param>,
    /// The window asks for them in a place of its own: chosen in the list, the command comes with none, and opens no form.
    pub asks: bool,
    /// What it does, in a sentence, on hover; empty for none.
    pub says: String,
    /// The parameters that the entry itself gives: one command under several names, each with its own.
    pub given: Map<String, Value>,
}

impl Entry {
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Entry {
        let label = label.into();
        Entry {
            id: id.into(),
            english: label.clone(),
            label,
            key: None,
            state: State::Enabled,
            params: Vec::new(),
            asks: false,
            says: String::new(),
            given: Map::new(),
        }
    }

    /// Whether a call typed as an id and a JSON object is for this entry: not for one that gives its own parameters.
    fn takes(&self, id: &str) -> bool {
        self.id == id && self.given.is_empty()
    }

    /// Its id, with what it gives: `view.toggle_panel run`.
    fn call(&self) -> String {
        let given = self.given.values().filter_map(Value::as_str);
        std::iter::once(self.id.as_str()).chain(given).collect::<Vec<_>>().join(" ")
    }
}

/// Whether a command can run now.
#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Enabled,
    /// Why not.
    Disabled(String),
}

/// A parameter of a command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Param {
    pub name: String,
    pub required: bool,
    /// Its value is a text: the form takes it as it is typed, where the other values are JSON.
    pub text: bool,
}

/// The command that the user chose, with its parameters.
#[derive(Clone, Debug, PartialEq)]
pub struct Chosen {
    pub id: String,
    pub params: Value,
}

/// The form of a command's parameters.
#[derive(Clone, Debug, Default)]
struct Form {
    entry: usize,
    values: Vec<String>,
    problem: Option<Said>,
}

/// The state of the palette between frames.
#[derive(Debug, Default)]
pub struct Palette {
    open: bool,
    query: String,
    /// The row under the arrows, among those listed.
    selected: usize,
    form: Option<Form>,
    /// The field takes the focus at the next frame.
    focus: bool,
}

/// What the query is: a search, or an id followed by a JSON object.
#[derive(Clone, Debug, PartialEq)]
pub enum Typed<'a> {
    Search(&'a str),
    /// The id, and the object or why it is not one.
    Call(&'a str, Result<Map<String, Value>, Said>),
}

/// Reads the query: `id {…}` is a call, anything else a search.
pub fn read_query(query: &str) -> Typed<'_> {
    let query = query.trim();
    let Some(brace) = query.find('{') else { return Typed::Search(query) };
    let (id, object) = query.split_at(brace);
    let id = id.trim();
    if id.is_empty() || id.contains(char::is_whitespace) {
        return Typed::Search(query);
    }
    let parsed = match serde_json::from_str::<Value>(object) {
        Ok(Value::Object(map)) => Ok(map),
        Ok(_) => Err(says!("not a JSON object")),
        Err(error) => Err(says!("not JSON: {error}", error = error.to_string())),
    };
    Typed::Call(id, parsed)
}

/// Whether these parameters suit this command: each required one given, none it does not name.
pub fn judge(entry: &Entry, params: &Map<String, Value>) -> Result<(), Said> {
    if let State::Disabled(why) = &entry.state {
        return Err(Said::as_it_is(why.clone()));
    }
    if let Some(unknown) = params.keys().find(|name| !entry.params.iter().any(|param| param.name == **name)) {
        let known: Vec<&str> = entry.params.iter().map(|param| param.name.as_str()).collect();
        return Err(if known.is_empty() {
            says!("`{id}` takes no parameter, not `{unknown}`", id = &entry.id, unknown)
        } else {
            says!("`{id}` has no parameter `{unknown}`: {known}", id = &entry.id, unknown, known = known.join(", "))
        });
    }
    if let Some(missing) = entry.params.iter().find(|param| param.required && !params.contains_key(&param.name)) {
        return Err(says!("`{name}` is required", name = &missing.name));
    }
    Ok(())
}

/// The parameters of a form: a text as typed, the rest as JSON; an empty field that is not required is left out.
fn form_params(entry: &Entry, values: &[String]) -> Result<Map<String, Value>, Said> {
    let mut map = Map::new();
    for (param, value) in entry.params.iter().zip(values) {
        if value.is_empty() && !param.required {
            continue;
        }
        let value = if param.text {
            Value::String(value.clone())
        } else {
            serde_json::from_str(value).map_err(|error| says!("`{name}` is not JSON: {error}", name = &param.name, error = error.to_string()))?
        };
        map.insert(param.name.clone(), value);
    }
    judge(entry, &map).map(|()| map)
}

impl Palette {
    /// Opens it, empty, the field in focus.
    pub fn open(&mut self) {
        *self = Palette { open: true, focus: true, ..Palette::default() };
    }

    /// Opens it with this text typed.
    pub fn open_with(&mut self, query: &str) {
        self.open();
        query.clone_into(&mut self.query);
    }

    pub fn close(&mut self) {
        self.open = false;
        self.form = None;
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    fn modal() -> egui::Modal {
        egui::Modal::new(egui::Id::unique("kit-shell-palette"))
    }

    /// Its layer, by which the host tells the palette from a dialog when a modal is in front.
    pub fn layer() -> egui::LayerId {
        Palette::modal().area.layer()
    }

    /// The rows listed for the query now, as indices into `entries`.
    pub fn rows(&self, entries: &[Entry]) -> Vec<usize> {
        match read_query(&self.query) {
            Typed::Search(search) => {
                // By its id with what it gives, so that a command comes before the rows that give it parameters.
                let calls: Vec<(&Entry, String)> = entries.iter().map(|entry| (entry, entry.call())).collect();
                let mut rows = fuzzy::rank(search, &calls, |(entry, call)| vec![entry.label.as_str(), call.as_str(), entry.english.as_str()]);
                rows.truncate(MAX_ROWS);
                rows
            }
            Typed::Call(id, _) => entries.iter().position(|entry| entry.takes(id)).into_iter().collect(),
        }
    }

    /// Shows it when it is open, over the window; what the user chose this frame.
    pub fn show(&mut self, ctx: &egui::Context, entries: &[Entry]) -> Option<Chosen> {
        if !self.open {
            return None;
        }
        // Opened again while a dialog is in front of it, it comes in front, from the next frame on.
        if self.focus {
            ctx.move_to_top(Palette::layer());
        }
        let mut chosen = None;
        let modal = crate::dialog::show(ctx, Palette::modal(), |ui| {
            ui.set_width(crate::dialog::width(ctx, 560.0));
            chosen = match self.form.take() {
                Some(form) => self.show_form(ui, entries, form),
                None => self.show_list(ui, entries),
            };
        });
        if modal.should_close() {
            self.close();
        }
        if chosen.is_some() {
            self.close();
        }
        chosen
    }

    fn show_list(&mut self, ui: &mut egui::Ui, entries: &[Entry]) -> Option<Chosen> {
        let field = ui.add(
            egui::TextEdit::singleline(&mut self.query)
                .hint_text(tl!("Search a command, or type an id and a JSON object"))
                .desired_width(f32::INFINITY),
        );
        if std::mem::take(&mut self.focus) {
            field.request_focus();
        }
        if field.changed() {
            self.selected = 0;
        }
        let rows = self.rows(entries);
        let typed = read_query(&self.query);
        // The badge of a call typed as JSON.
        if let Typed::Call(id, object) = &typed {
            let verdict = match (entries.iter().find(|entry| entry.takes(id)), object) {
                (None, _) => Err(says!("no command `{id}`", id = *id)),
                (Some(_), Err(why)) => Err(why.clone()),
                (Some(entry), Ok(map)) => judge(entry, map),
            };
            let (text, color) = match &verdict {
                Ok(()) => (tl!("valid: Enter runs it").to_owned(), ui.visuals().text_color()),
                Err(why) => (why.to_string(), ui.visuals().warn_fg_color),
            };
            ui.label(RichText::new(text).color(color));
        }
        // Behind a dialog, its keys are the dialog's (ide.md 2).
        let pressed = |key: Key| in_front(ui) && ui.input(|input| input.key_pressed(key));
        let (up, down, enter) = (pressed(Key::ArrowUp), pressed(Key::ArrowDown), pressed(Key::Enter));
        if down {
            self.selected = (self.selected + 1).min(rows.len().saturating_sub(1));
        }
        if up {
            self.selected = self.selected.saturating_sub(1);
        }
        let mut clicked = None;
        // As tall as its rows, up to 360: shrunk to its content, the list would keep the height of the frame it opened in,
        // inside the modal, and show two rows of a long list.
        let row_height = ui.spacing().interact_size.y + ui.spacing().item_spacing.y + 6.0;
        let wanted = (row_height * f32::from(u16::try_from(rows.len().clamp(1, 100)).unwrap_or(100))).min(360.0);
        egui::ScrollArea::vertical().max_height(360.0).min_scrolled_height(wanted).auto_shrink([false, true]).show(ui, |ui| {
            for (at, &index) in rows.iter().enumerate() {
                let Some(entry) = entries.get(index) else { continue };
                let response = row(ui, entry, at == self.selected);
                if at == self.selected && (up || down) {
                    response.scroll_to_me(None);
                }
                if response.clicked() {
                    clicked = Some(at);
                }
            }
            if rows.is_empty() {
                ui.label(RichText::new(tl!("No command matches")).weak());
            }
        });
        let at = clicked.or_else(|| enter.then_some(self.selected))?;
        let entry = rows.get(at).and_then(|&index| entries.get(index).map(|entry| (index, entry)));
        let (index, entry) = entry?;
        match (&entry.state, typed) {
            (State::Disabled(_), _) => None,
            (State::Enabled, Typed::Call(_, Ok(map))) if clicked.is_none() => {
                judge(entry, &map).ok().map(|()| Chosen { id: entry.id.clone(), params: Value::Object(map) })
            }
            (State::Enabled, Typed::Call(..)) if clicked.is_none() => None,
            (State::Enabled, _) if entry.params.is_empty() || entry.asks => {
                Some(Chosen { id: entry.id.clone(), params: Value::Object(entry.given.clone()) })
            }
            (State::Enabled, _) => {
                self.form = Some(Form { entry: index, values: vec![String::new(); entry.params.len()], problem: None });
                self.focus = true;
                None
            }
        }
    }

    fn show_form(&mut self, ui: &mut egui::Ui, entries: &[Entry], mut form: Form) -> Option<Chosen> {
        let entry = entries.get(form.entry)?;
        ui.label(RichText::new(&entry.label).strong());
        ui.label(RichText::new(&entry.id).monospace().weak());
        let mut first = true;
        egui::Grid::new("kit-shell-palette-form").num_columns(2).show(ui, |ui| {
            for (param, value) in entry.params.iter().zip(form.values.iter_mut()) {
                let name = if param.required { param.name.clone() } else { tf!("{name} (optional)", name = param.name) };
                ui.label(name);
                let hint = if param.text { tl!("text") } else { "JSON" };
                let field = ui.add(egui::TextEdit::singleline(value).hint_text(hint).desired_width(320.0_f32.min(ui.available_width())));
                if first && std::mem::take(&mut self.focus) {
                    field.request_focus();
                }
                first = false;
                ui.end_row();
            }
        });
        if let Some(problem) = &form.problem {
            ui.label(RichText::new(problem.to_string()).color(ui.visuals().warn_fg_color));
        }
        let mut run = in_front(ui) && ui.input(|input| input.key_pressed(Key::Enter));
        ui.horizontal(|ui| {
            run |= ui.button(tc!("a button", "Run")).clicked();
            if ui.button(tl!("Back")).clicked() {
                self.focus = true;
                form.values.clear();
            }
        });
        if form.values.is_empty() {
            return None;
        }
        if run {
            match form_params(entry, &form.values) {
                Ok(map) => return Some(Chosen { id: entry.id.clone(), params: Value::Object(map) }),
                Err(problem) => form.problem = Some(problem),
            }
        }
        self.form = Some(form);
        None
    }
}

/// Under this width, a row shows the label and the key alone.
const NARROW: f32 = 420.0;

/// A row of the list: the label, the id, the key; greyed with its reason when it cannot run.
fn row(ui: &mut egui::Ui, entry: &Entry, selected: bool) -> egui::Response {
    let weak = ui.visuals().weak_text_color();
    let (note, color): (Option<String>, Option<Color32>) = match &entry.state {
        State::Enabled => (None, None),
        State::Disabled(why) => (Some(why.clone()), Some(weak)),
    };
    let response = ui
        .horizontal(|ui| {
            let mut label = RichText::new(&entry.label);
            if let Some(color) = color {
                label = label.color(color);
            }
            // In a narrow window, the name is cut before the key goes out of it, and the id has no room.
            let narrow = ui.available_width() < NARROW;
            let response = if narrow {
                let key = entry.key.as_deref().map_or(0.0, |key| crate::key::width(ui, key) + ui.spacing().item_spacing.x);
                let room = egui::vec2((ui.available_width() - key).max(0.0), ui.spacing().interact_size.y);
                ui.allocate_ui_with_layout(room, egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(egui::Button::selectable(selected, label).truncate())
                })
                .inner
            } else {
                ui.selectable_label(selected, label)
            };
            if !narrow {
                ui.label(RichText::new(entry.call()).monospace().small().color(weak));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(key) = &entry.key {
                    crate::key::show(ui, key);
                }
                if let Some(note) = note.as_ref().filter(|_| !narrow) {
                    // Cut where it has no room: a longer one would push the whole list out of the window.
                    ui.add(egui::Label::new(RichText::new(note).small().italics().color(weak)).truncate());
                }
            });
            response
        })
        .inner;
    match &entry.state {
        State::Disabled(why) => response.on_hover_text(why.as_str()),
        _ if entry.says.is_empty() => response,
        _ => response.on_hover_text(entry.says.as_str()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn add() -> Entry {
        Entry {
            params: vec![
                Param { name: "call".to_owned(), required: true, text: true },
                Param { name: "at".to_owned(), required: false, text: false },
            ],
            ..Entry::new("node.add", "Add a node")
        }
    }

    /// An id typed gives the command that asks for its parameters, not a row that gives them (`view.toggle_area bottom`).
    #[test]
    fn an_id_finds_its_command_before_the_rows_that_give_it_parameters() {
        let given =
            |area: &str, label: &str| Entry { given: json!({ "area": area }).as_object().unwrap().clone(), ..Entry::new("view.toggle_area", label) };
        let entries = [given("bottom", "Bottom area"), given("left", "Left area"), Entry::new("view.toggle_area", "Toggle area")];
        let mut palette = Palette::default();
        for typed in ["view.toggle_area", "view.toggle_a"] {
            palette.open_with(typed);
            assert_eq!(palette.rows(&entries).first(), Some(&2), "{typed}");
        }
        palette.open_with("view.toggle_area left");
        assert_eq!(palette.rows(&entries), [1]);
        palette.open_with("bottom area");
        assert_eq!(palette.rows(&entries).first(), Some(&0));
    }

    #[test]
    fn an_id_and_an_object_is_a_call() {
        assert_eq!(
            read_query("node.add {\"call\": \"core.ge\"}"),
            Typed::Call("node.add", Ok(json!({"call": "core.ge"}).as_object().unwrap().clone()))
        );
        assert!(matches!(read_query("node.add {"), Typed::Call("node.add", Err(_))));
        assert!(matches!(read_query("node.add [1]"), Typed::Search(_)));
        assert!(matches!(read_query("node.add {1: 2}"), Typed::Call(_, Err(_))));
        assert!(matches!(read_query("open folder"), Typed::Search("open folder")));
        assert!(matches!(read_query("two words {}"), Typed::Search(_)));
    }

    #[test]
    fn the_badge_names_what_is_wrong() {
        let entry = add();
        assert_eq!(judge(&entry, json!({"call": "core.ge"}).as_object().unwrap()), Ok(()));
        assert_eq!(judge(&entry, &Map::new()).map_err(|why| why.english()), Err("`call` is required".to_owned()));
        let unknown = judge(&entry, json!({"call": "x", "colour": 1}).as_object().unwrap()).unwrap_err().english();
        assert!(unknown.contains("no parameter `colour`: call, at"), "{unknown}");
        let disabled = Entry { state: State::Disabled("open a project first".to_owned()), ..add() };
        let why = judge(&disabled, json!({"call": "x"}).as_object().unwrap()).map_err(|why| why.english());
        assert_eq!(why, Err("open a project first".to_owned()));
    }

    #[test]
    fn the_form_takes_a_text_as_typed_and_the_rest_as_json() {
        let entry = add();
        let map = form_params(&entry, &["core.ge".to_owned(), "[10, 20]".to_owned()]).unwrap();
        assert_eq!(Value::Object(map), json!({"call": "core.ge", "at": [10, 20]}));
        let map = form_params(&entry, &["core.ge".to_owned(), String::new()]).unwrap();
        assert_eq!(Value::Object(map), json!({"call": "core.ge"}));
        assert!(form_params(&entry, &["core.ge".to_owned(), "[10,".to_owned()]).unwrap_err().english().contains("`at` is not JSON"));
    }

    #[test]
    fn a_call_lists_its_command_alone() {
        let entries = vec![Entry::new("history.undo", "Undo"), add()];
        let mut palette = Palette::default();
        palette.open_with("node.add {}");
        assert_eq!(palette.rows(&entries), [1]);
        palette.open_with("undo");
        assert_eq!(palette.rows(&entries), [0]);
    }
}
