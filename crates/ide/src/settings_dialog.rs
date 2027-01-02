//! The `Settings` dialog (ide.md 2; decision of the owner, 2026-11-20): modal over the window, or in one of its own
//! (`settings_window.rs`), the store it writes (`User` or `Project`), a field that keeps the keys of commands.md 9.7 whose name or
//! help holds what is typed, and the view of `kit_shell::settings`, which this module gives those keys by group. It writes nothing
//! itself: it says what to set, and the window sets it, by `settings.set` with a project, in its settings without one.

use egui::RichText;
use kit_i18n::{en, tf, tl, tn};
use kit_shell::dialog;
use kit_shell::settings::{Answer, Control, Group, Row, Tab, View};
use labcraft_engine::settings::{
    ADVANCED, AI_ENABLED, GROUPS, KEYS, Key, Kind, LIBRARY_COLORS, Leaf, Stores, find, forget_policy, forget_project, kept_policies, kept_projects,
};
use serde_json::{Map, Value, json};

/// The width of the dialog, less in a narrow window.
pub const WIDTH: f32 = 720.0;
/// The title of the dialog, and its name to a screen reader, in English.
pub const TITLE: &str = en!("Settings");
/// The name of the field that searches, and what it says while it is empty, in English.
const SEARCH: &str = en!("Search settings");
/// The part of the height of the window that the dialog takes.
pub const SHARE: f32 = 0.8;
/// The width of the names in the list under a row, so that what follows them is aligned; a longer name takes what it needs.
const NAMES: f32 = 120.0;

/// The width of the question of `Reset all…`, less in a narrow window.
const QUESTION: f32 = 480.0;

/// The room kept at the end of a line of a list under a row, for its colour or its policy, and its button.
const AFTER_NAME: f32 = 160.0;

/// The dialog, open or not.
#[derive(Debug, Default)]
pub struct Dialog {
    open: bool,
    search: String,
    view: View,
    /// The store it writes: the project's, else the user's.
    project: bool,
    /// The colour of a library being picked, sent once the pointer lets go: a drag in the picker is one write.
    picking: Option<(String, [u8; 3])>,
    keyboard: dialog::Keyboard,
    place: dialog::Place,
    /// Asked for while it was open.
    again: bool,
    /// The question of `Reset all…`, over the dialog.
    asking: bool,
    asking_keyboard: dialog::Keyboard,
    asking_place: dialog::Place,
    /// Everything was just taken out, and `Reset all…` is greyed: `Close` takes the keyboard, once.
    to_close: bool,
}

/// A setting to write: `value` null takes the key out of the store.
#[derive(Clone, Debug, PartialEq)]
pub struct Set {
    pub key: &'static str,
    pub value: Value,
    pub project: bool,
}

/// What the dialog shows, and what it can set.
#[derive(Clone, Copy)]
pub struct Given<'a> {
    pub stores: &'a Stores,
    /// A project is open, whose store can be written.
    pub project: bool,
    /// Those that `Library colors` lists.
    pub libraries: &'a [String],
    /// Those of the project, which a key that names one offers.
    pub functions: &'a [String],
    /// Why the last write was refused, while the window says it, or why the settings of the user are not kept: the dialog may hide
    /// where the window says it.
    pub refused: Option<&'a str>,
}

impl Dialog {
    pub fn open(&mut self) {
        self.keyboard.open(self.open);
        self.again = self.open;
        if !self.open {
            self.place = dialog::Place::default();
        }
        self.open = true;
        self.asking = false;
        self.search.clear();
        self.view.reset();
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Whether it writes the store of the project, not that of the user.
    pub fn writes_project(&self) -> bool {
        self.project
    }

    /// At a frame without the dialog: what had the keyboard before it has it again.
    pub fn give_back(&mut self, ctx: &egui::Context) {
        self.keyboard.give_back(ctx);
    }

    /// It was asked for again while it was open.
    pub fn take_again(&mut self) -> bool {
        std::mem::take(&mut self.again)
    }

    /// Before it is drawn, in the window that has the keyboard as it opens.
    pub fn before(&mut self, ctx: &egui::Context) {
        self.keyboard.before(ctx);
    }

    /// It goes to a window of its own, as it opens or from the window of the project.
    pub fn moves(&mut self) {
        self.keyboard.moves();
    }

    /// It closes; `ctx`, in the window that has the keyboard again.
    pub fn close(&mut self, ctx: &egui::Context) {
        self.open = false;
        self.asking = false;
        self.picking = None;
        self.keyboard.close(ctx);
    }

    /// Shows the dialog, open, over the window of `ctx`: what to set.
    pub fn show(&mut self, ctx: &egui::Context, given: &Given<'_>) -> Vec<Set> {
        let mut asked = Vec::new();
        self.before(ctx);
        let mut close = false;
        let room = dialog::room(ctx, WIDTH, SHARE);
        let id = egui::Id::unique("ide-settings");
        let modal = egui::Modal::new(id).area(self.place.area(ctx, id, kit_i18n::text(TITLE))).frame(dialog::frame(ctx));
        let modal = dialog::show(ctx, modal, |ui| {
            ui.set_width(room.x);
            let bottom = ui.cursor().top() + room.y;
            close = dialog::title(ui, kit_i18n::text(TITLE), &mut self.place);
            close |= self.content(ui, bottom, given, &mut asked);
        });
        close |= modal.should_close();
        self.question(ctx, given.stores, close, &mut asked);
        if close {
            self.close(ctx);
        }
        asked
    }

    /// Shows the dialog in `ui`, the room under its title in a window of its own: whether `Close` or Escape closes it.
    pub fn show_in(&mut self, ui: &mut egui::Ui, given: &Given<'_>, asked: &mut Vec<Set>) -> bool {
        let ctx = ui.ctx().clone();
        // As a modal does: Escape closes what is in front alone, a list or the question.
        let behind = egui::Popup::is_any_open(&ctx) || ctx.memory(egui::Memory::top_modal_layer).is_some();
        let mut close = self.content(ui, ui.max_rect().bottom(), given, asked);
        close |= !behind && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        self.question(&ctx, given.stores, close, asked);
        close
    }

    /// The question of `Reset all…`, while it is asked and the dialog does not close, and what its answer sets.
    fn question(&mut self, ctx: &egui::Context, stores: &Stores, close: bool, asked: &mut Vec<Set>) {
        // Once its button is drawn: at the first frame without the question, egui still takes the keyboard from what was behind it.
        if !self.asking {
            self.asking_keyboard.give_back(ctx);
        }
        if self.asking && !close && self.ask_reset(ctx, stores) {
            let project = self.project;
            asked.extend(resets(stores, project).into_iter().map(|key| Set { key: key.id, value: Value::Null, project }));
            self.picking = None;
        }
    }

    /// What is under the title, down to `bottom`: whether `Close` was pressed.
    fn content(&mut self, ui: &mut egui::Ui, bottom: f32, given: &Given<'_>, asked: &mut Vec<Set>) -> bool {
        let Given { stores, project, libraries, functions, refused } = *given;
        let width = ui.available_width();
        if !project && std::mem::take(&mut self.project) {
            self.asking = false;
        }
        // What `Reset all…` takes out of the store shown; none left, its question has nothing to ask.
        self.asking &= !resets(stores, self.project).is_empty();
        let hover =
            if project { tl!("Writes `.labcraft/config.toml`, versioned with the project") } else { tl!("Open a project to write its settings") };
        let stores_tabs = [
            Tab { title: tl!("User"), hover: tl!("Writes the settings of this computer"), enabled: true },
            Tab { title: tl!("Project"), hover, enabled: project },
        ];
        if let Some(chosen) = kit_shell::settings::tabs(ui, &stores_tabs, usize::from(self.project)) {
            self.project = chosen == 1;
            self.picking = None;
        }
        dialog::gap(ui, dialog::GROUP);
        // Enter leaves the keyboard in it: the search follows what is typed.
        let search = kit_i18n::text(SEARCH);
        let field = egui::TextEdit::singleline(&mut self.search).hint_text(search).desired_width(f32::INFINITY).return_key(None);
        let field = ui.add(field).accessible_name(search);
        self.keyboard.enter(&field);
        // The first keys that a search keeps would else be above a page scrolled down.
        if field.changed() {
            self.view.reset();
        }
        dialog::gap(ui, dialog::GROUP);
        let in_project = self.project;
        let groups = groups(stores, in_project, &kit_i18n::searched(&self.search), functions);
        let picking = &mut self.picking;
        // The page takes what the header above it and `Close` under it leave.
        let refused = refused.map(|why| {
            let font = egui::TextStyle::Body.resolve(ui.style());
            ui.painter().layout(why.to_owned(), font, kit_shell::theme::Tokens::of(ui.ctx()).danger, width)
        });
        let error = refused.as_ref().map_or(0.0, |why| dialog::GROUP + why.size().y);
        let footer = error + dialog::FOOTER + ui.spacing().interact_size.y;
        let page = (bottom - ui.cursor().top() - footer).max(0.0);
        let answers = self.view.show(ui, page, &groups, tl!("No setting holds what is typed"), &mut |ui, id| {
            let Some(key) = find(id) else { return };
            let value = shown(key, stores, in_project);
            match key.kind {
                Kind::LibraryColors => library_colors(ui, picking, &value, libraries, asked),
                Kind::Clients(leaf) => kept(ui, key, leaf, &value, asked),
                Kind::Colour => colour(ui, key, picking, &value, asked),
                Kind::Version => {
                    let version = value.as_str().filter(|version| !version.is_empty()).unwrap_or_else(|| kit_i18n::text(NONE));
                    ui.label(RichText::new(version).weak());
                }
                _ => {}
            }
        });
        // A pick that no row took at the release (its row gone or scrolled away) is dropped, never written later.
        if !ui.input(|input| input.pointer.any_down()) {
            self.picking = None;
        }
        asked.extend(answers.into_iter().filter_map(|answer| set(answer, in_project, functions)));
        if let Some(why) = refused {
            dialog::gap(ui, dialog::GROUP);
            ui.label(why);
        } else {
            // The buttons under it keep their ids, and the keyboard, when it comes or goes.
            ui.skip_ahead_auto_ids(1);
        }
        dialog::gap(ui, dialog::FOOTER);
        let mut close = false;
        // One line in a narrow window too: the two are short, and the page above has the room of one.
        ui.horizontal(|ui| {
            // The other tab may be shown since the frame began.
            let held = resets(stores, self.project);
            let unread;
            let nothing = match (self.project, &stores.unread) {
                (false, _) if keeps_agents(stores) => tl!("You hold no setting to reset. What you allowed the agents stays"),
                (false, _) => tl!("You hold no setting to reset"),
                (true, None) => tl!("The project holds no setting to reset"),
                (true, Some(_)) => {
                    unread = tf!("The settings of the project do not read: {problems} says why", problems = tl!("Problems"));
                    &unread
                }
            };
            let reset = ui.add_enabled(!held.is_empty(), egui::Button::new(tl!("Reset all…"))).on_disabled_hover_text(nothing);
            dialog::ring(ui, &reset);
            if reset.clicked() {
                self.asking = true;
                self.asking_place = dialog::Place::default();
                self.asking_keyboard.open(false);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let button = ui.button(tl!("Close"));
                if std::mem::take(&mut self.to_close) {
                    button.request_focus();
                }
                dialog::ring(ui, &button);
                close |= button.clicked();
            });
        });
        close
    }

    /// The question of `Reset all…`, over the dialog: whether the answer is `Reset`. Escape, the cross and `Cancel` close it alone.
    fn ask_reset(&mut self, ctx: &egui::Context, stores: &Stores) -> bool {
        let keys = resets(stores, self.project);
        self.asking_keyboard.before(ctx);
        let (mut cancel, mut reset) = (false, false);
        let id = egui::Id::unique("ide-settings-reset");
        let title = if self.project { tl!("Reset the settings of the project") } else { tl!("Reset your settings") };
        let modal = egui::Modal::new(id).area(self.asking_place.area(ctx, id, title)).frame(dialog::frame(ctx));
        let modal = dialog::show(ctx, modal, |ui| {
            ui.set_width(dialog::room(ctx, QUESTION, SHARE).x);
            cancel = dialog::title(ui, title, &mut self.asking_place);
            dialog::gap(ui, dialog::GROUP);
            for line in question(&keys, stores, self.project) {
                ui.label(line);
            }
            dialog::gap(ui, dialog::FOOTER);
            dialog::end(ui, &[Last::Reset, Last::Cancel], |ui, last| match last {
                Last::Reset => {
                    let button = kit_shell::theme::primary_button(ui, tl!("Reset"));
                    dialog::ring(ui, &button);
                    reset = button.clicked();
                }
                // The keyboard is on what changes nothing.
                Last::Cancel => {
                    let button = ui.button(tl!("Cancel"));
                    self.asking_keyboard.enter(&button);
                    dialog::ring(ui, &button);
                    cancel |= button.clicked();
                }
            });
        });
        if reset {
            self.asking = false;
            // `Reset all…`, which had the keyboard, is greyed.
            self.asking_keyboard = dialog::Keyboard::default();
            self.to_close = true;
        } else if cancel || modal.should_close() {
            self.asking = false;
            self.asking_keyboard.close(ctx);
        }
        reset
    }
}

/// The keys that `Reset all…` takes out of the store shown: those it holds, whatever the search. What the user allowed the agents
/// stays: each has its `Remove`.
fn resets(stores: &Stores, project: bool) -> Vec<&'static Key> {
    let store = if project { &stores.project } else { &stores.user };
    let takes = |key: &Key| if project { key.project } else { !key.project_only() };
    let keys = KEYS.iter().filter(|key| store.contains_key(key.id) && takes(key) && is_listed(key.group()));
    keys.filter(|key| !matches!(key.kind, Kind::Clients(_))).collect()
}

/// What the question of `Reset all…` says, a line each: how many settings go and from where, then what goes or stays that the count
/// does not tell.
fn question(keys: &[&Key], stores: &Stores, project: bool) -> Vec<String> {
    let first = if project {
        tn!(
            keys.len(),
            "{n} setting of this project ({store}) will be reset: yours applies again, else its default.",
            "{n} settings of this project ({store}) will be reset: yours apply again, else their defaults.",
            store = tl!("Project"),
        )
    } else {
        tn!(
            keys.len(),
            "{n} setting of this computer ({store}) will be reset.",
            "{n} settings of this computer ({store}) will be reset.",
            store = tl!("User"),
        )
    };
    let mut lines = vec![first];
    if keys.iter().any(|key| key.kind == Kind::LibraryColors) {
        lines.push(tl!("The colors you picked for the libraries go too.").to_owned());
    }
    // What the user allowed the agents is then in force again.
    if keys.iter().any(|key| key.id == AI_ENABLED && shown(key, stores, project) == json!(false)) {
        lines.push(tl!("AI agents, which you turned off, are on again.").to_owned());
    }
    if !project && keeps_agents(stores) {
        lines.push(tl!("What you allowed the agents stays.").to_owned());
    }
    lines.push(tl!("This cannot be undone.").to_owned());
    lines
}

/// Whether the user allowed something to an agent: a policy or a project, which `Reset all…` leaves.
fn keeps_agents(stores: &Stores) -> bool {
    KEYS.iter().any(|key| matches!(key.kind, Kind::Clients(_)) && is_listed(key.group()) && stores.user.contains_key(key.id))
}

/// Whether the dialog lists `group`. The web serves no agent (ide.md 12) and checks for no newer version, since it always serves the
/// latest (ide.md 2): no group of AI or of the updates there.
fn is_listed(group: &str) -> bool {
    !matches!(group, "ai" | "updates") || !cfg!(target_arch = "wasm32")
}

/// The value that the store shown gives `key`: in `User`, that of the user's store, which a key of the project would
/// hide; in `Project`, the one in force.
fn shown(key: &Key, stores: &Stores, project: bool) -> Value {
    if project { stores.get(key).0 } else { stores.user.get(key.id).cloned().unwrap_or_else(|| stores.default_of(key)) }
}

/// The keys that `search` keeps, by group.
fn groups(stores: &Stores, project: bool, search: &str, functions: &[String]) -> Vec<Group> {
    GROUPS
        .iter()
        .filter(|(group, _)| is_listed(group))
        .map(|(group, title)| {
            let keys = KEYS.iter().filter(|key| key.group() == *group && matches(key, search));
            let (advanced, others): (Vec<&Key>, Vec<&Key>) = keys.partition(|key| ADVANCED.contains(&key.id));
            let first = others.len();
            let mut rows: Vec<Row> = others.into_iter().chain(advanced).map(|key| row(key, stores, project, functions)).collect();
            if let Some(row) = rows.get_mut(first) {
                row.heading = Some(tl!("Advanced").to_owned());
            }
            Group { title: kit_i18n::text(title).to_owned(), rows }
        })
        .collect()
}

fn row(key: &'static Key, stores: &Stores, project: bool, functions: &[String]) -> Row {
    let value = shown(key, stores, project);
    let in_project = stores.project.contains_key(key.id);
    let held = if project { in_project } else { stores.user.contains_key(key.id) };
    // In `User`, the project's value is in force over the user's.
    let hidden = !project && key.project && in_project;
    // The value that hides the user's, or where the value shown comes from when the store shown does not hold it.
    let note = if hidden {
        stores.project.get(key.id).map(|value| tf!("Project: {value}", value = said(key, value)))
    } else if stores.user.contains_key(key.id) {
        (project && key.project && !in_project).then(|| tl!("From your settings").to_owned())
    } else {
        stores.system.contains_key(key.id).then(|| tl!("From the system").to_owned())
    };
    let control = match key.kind {
        Kind::Bool(_) => Control::Toggle(value.as_bool().unwrap_or_default()),
        Kind::Choice(names, _) => Control::Choice {
            names: names.iter().map(|name| choice(name)).collect(),
            chosen: names.iter().position(|name| value.as_str() == Some(*name)),
        },
        // Listed under it; the version skipped is only said, and `Reset` takes it out.
        Kind::LibraryColors | Kind::Clients(_) | Kind::Colour | Kind::Version => Control::List,
        // None, then the functions of the project, by their names; a name that is no longer one is listed too.
        Kind::Function => {
            let named = value.as_str().unwrap_or_default();
            let names: Vec<String> = function_names(functions, named);
            // After `None`, so that a function named `None` is told apart from none.
            let chosen = if named.is_empty() { Some(0) } else { names.iter().skip(1).position(|name| name == named).map(|at| at + 1) };
            Control::Choice { chosen, names }
        }
    };
    let from = match (project, hidden) {
        (true, _) => tl!("From the project"),
        (false, false) => tl!("From the user"),
        (false, true) => tl!("From the user. The project hides it: its value is in force"),
    };
    Row {
        heading: None,
        key: key.id,
        title: kit_i18n::text(key.title).to_owned(),
        help: kit_i18n::text(key.help).to_owned(),
        control,
        held: held.then(|| from.to_owned()),
        // The colour of each library has its own.
        reset: held && key.kind != Kind::LibraryColors,
        note,
        locked: if project {
            (!key.project).then(|| tl!("User only").to_owned())
        } else {
            key.project_only().then(|| tl!("Project only").to_owned())
        },
    }
}

/// The names a key that names a function offers: `None` first, which takes it out, then the functions of the project, and the
/// name written when it is no longer one of them.
fn function_names(functions: &[String], named: &str) -> Vec<String> {
    let mut names = vec![kit_i18n::text(NONE).to_owned()];
    names.extend(functions.iter().cloned());
    if !named.is_empty() && !functions.iter().any(|function| function == named) {
        names.push(named.to_owned());
    }
    names
}

/// The first name a key that names a function offers, in English.
const NONE: &str = en!("None");

/// A value of a toggle or of a choice, as a note says it.
fn said(key: &Key, value: &Value) -> String {
    if key.kind == Kind::Function {
        return value.as_str().filter(|name| !name.is_empty()).unwrap_or_else(|| kit_i18n::text(NONE)).to_owned();
    }
    match value {
        Value::Bool(true) => tl!("On").to_owned(),
        Value::Bool(false) => tl!("Off").to_owned(),
        value => choice(value.as_str().unwrap_or_default()),
    }
}

/// A name of a choice, as the dialog writes it.
fn choice(name: &str) -> String {
    choice_name(name).map_or_else(|| crate::block::capital(&name.replace('_', " ")), str::to_owned)
}

/// The name of a choice of a setting; none for what no setting offers.
fn choice_name(id: &str) -> Option<&'static str> {
    Some(match id {
        "light" => tl!("Light"),
        "dark" => tl!("Dark"),
        "studio" => tl!("Studio"),
        "lab" => tl!("Lab"),
        "labcraft" => tl!("LabCraft"),
        "code" => tl!("Code"),
        "neutral" => tl!("Neutral"),
        "auto" => tl!("Auto"),
        // A language in itself, whatever the window speaks: everyone finds theirs.
        "en" => "English",
        "fr" => "Français",
        "always" => tl!("Always"),
        "route" => tl!("Route"),
        "branch" => tl!("Branch"),
        "move" => tl!("Move"),
        "stay" => tl!("Stay"),
        "list" => tl!("List"),
        "menu" => tl!("Menu"),
        "select_then_wire" => tl!("Select then wire"),
        "wire" => tl!("Wire"),
        "select" => tl!("Select"),
        _ => return None,
    })
}

/// What an answer of the view sets.
fn set(answer: Answer, project: bool, functions: &[String]) -> Option<Set> {
    let (id, value) = match answer {
        Answer::Toggle { key, on } => (key, json!(on)),
        Answer::Choice { key, chosen } => match find(key)?.kind {
            Kind::Choice(names, _) => (key, json!(names.get(chosen)?)),
            // `None` writes `""`; a name kept that is no longer a function is written as it was.
            Kind::Function if chosen == 0 => (key, json!("")),
            Kind::Function => (key, json!(functions.get(chosen - 1)?)),
            _ => return None,
        },
        Answer::Reset { key } => (key, Value::Null),
    };
    Some(Set { key: id, value, project })
}

/// The colour the user picked, or "From the theme" and the theme's in the picker (`appearance.channel_color`,
/// commands.md 9.10); its `Reset` is that of its row. Sent once the pointer lets go, as the colour of a library.
fn colour(ui: &mut egui::Ui, key: &'static Key, picking: &mut Option<(String, [u8; 3])>, value: &Value, asked: &mut Vec<Set>) {
    let written = value.as_str().and_then(rgb);
    // The theme's, which the style in force always names.
    let [_, red, green, blue] = labcraft_diagram::style::color("wire.channel", ui.visuals().dark_mode).unwrap_or_default().to_be_bytes();
    let theme = [red, green, blue];
    let pressed = ui.input(|input| input.pointer.any_down());
    ui.horizontal(|ui| {
        ui.add_space(12.0);
        let mut shown = match picking {
            Some((picking, colour)) if picking == key.id => *colour,
            _ => written.unwrap_or(theme),
        };
        if color_button(ui, &mut shown, kit_i18n::text(key.title).to_owned()).changed() {
            *picking = Some((key.id.to_owned(), shown));
        }
        if written.is_none() {
            ui.label(RichText::new(tl!("From the theme")).weak().small());
        }
    });
    if !pressed && let Some((_, colour)) = picking.take_if(|(name, _)| name == key.id) {
        asked.push(Set { key: key.id, value: json!(hex(colour)), project: false });
    }
}

/// One row per library: the colour the user picked, or "From the code" (commands.md 9.7).
fn library_colors(ui: &mut egui::Ui, picking: &mut Option<(String, [u8; 3])>, value: &Value, libraries: &[String], asked: &mut Vec<Set>) {
    let given = value.as_object().cloned().unwrap_or_default();
    let mut names: Vec<String> = libraries.to_vec();
    names.extend(given.keys().filter(|name| !libraries.contains(name)).cloned());
    if names.is_empty() {
        ui.label(RichText::new(tl!("No library to call yet")).weak());
        return;
    }
    let pressed = ui.input(|input| input.pointer.any_down());
    for name in &names {
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            named(ui, name);
            let written = given.get(name).and_then(Value::as_str).and_then(rgb);
            let mut colour = match picking {
                Some((picking, colour)) if picking == name => *colour,
                _ => written.unwrap_or([0x64, 0x74, 0x8B]),
            };
            let button = color_button(ui, &mut colour, tf!("{name}: color", name));
            if button.changed() {
                *picking = Some((name.clone(), colour));
            }
            match written {
                Some(_) => {
                    let reset = ui.small_button(tl!("Reset")).accessible_name(tf!("Reset: {name}", name));
                    dialog::ring(ui, &reset);
                    if reset.clicked() {
                        // `Reset` goes: the keyboard stays on its line.
                        if reset.has_focus() {
                            button.request_focus();
                        }
                        let mut libraries = given.clone();
                        libraries.remove(name);
                        asked.push(colours(libraries));
                    }
                }
                None => {
                    ui.label(RichText::new(tl!("From the code")).weak().small());
                }
            }
        });
    }
    // Only the colour of a library: the picker of another key keeps its own.
    if !pressed && let Some((name, colour)) = picking.take_if(|(name, _)| names.contains(name)) {
        let mut libraries = given;
        libraries.insert(name, json!(hex(colour)));
        asked.push(colours(libraries));
    }
}

/// One row per policy kept, or per project kept for a client started elsewhere, with what removes it (ide.md 8): the
/// next connection of that client to that project, or its next start in that folder, asks again.
fn kept(ui: &mut egui::Ui, key: &'static Key, leaf: Leaf, value: &Value, asked: &mut Vec<Set>) {
    let (rows, empty, again) = match leaf {
        Leaf::Policy => (
            kept_policies(value),
            tl!("None kept: the first connection of each client to a project asks"),
            tl!("Its next connection to this project asks again"),
        ),
        Leaf::Project => (
            kept_projects(value),
            tl!("None kept: a client started in a folder that no window shows asks each time"),
            tl!("Its next start in this folder asks again"),
        ),
    };
    if rows.is_empty() {
        ui.label(RichText::new(empty).weak());
        return;
    }
    for (client, folder, kept) in rows {
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            // An agent chooses its name, and a folder may be deep: both are cut before what is at the end of the line.
            let room = ui.available_width() - AFTER_NAME;
            let name = dialog::cut(ui, RichText::new(client).strong(), room * 0.4);
            let shown = match leaf {
                Leaf::Policy => crate::agents::shown_folder(folder).to_owned(),
                Leaf::Project => format!("{} → {}", crate::agents::shown_folder(folder), crate::agents::shown_folder(kept)),
            };
            dialog::cut(ui, RichText::new(shown).weak(), room - name);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let spoken = tf!("Remove: {client}, {folder}", client, folder);
                let remove = ui.small_button(tl!("Remove")).on_hover_text(again).accessible_name(spoken);
                dialog::ring(ui, &remove);
                if remove.clicked() {
                    let forgotten = match leaf {
                        Leaf::Policy => forget_policy(value, client, folder),
                        Leaf::Project => forget_project(value, client, folder),
                    };
                    asked.push(Set { key: key.id, value: forgotten, project: false });
                }
                if leaf == Leaf::Policy {
                    let policy = crate::agents::Policy::named(kept);
                    ui.label(policy.map_or_else(|| crate::block::capital(kept), |policy| kit_i18n::text(policy.label()).to_owned()));
                }
            });
        });
    }
}

/// A button of `colour`, which opens the picker; `name` says of what, to a screen reader.
fn color_button(ui: &mut egui::Ui, colour: &mut [u8; 3], name: String) -> egui::Response {
    let button = egui::color_picker::color_edit_button_srgb(ui, colour).accessible_name(name);
    dialog::ring(ui, &button);
    button
}

/// The name of a line of a list under a row, in a column of [`NAMES`]; cut where it would push what follows it out of the dialog.
fn named(ui: &mut egui::Ui, name: &str) {
    let most = ui.available_width() - AFTER_NAME;
    let taken = dialog::cut(ui, RichText::new(name), most);
    ui.add_space((NAMES - taken).max(0.0));
}

/// `appearance.library_colors` as `libraries` hold it: none left takes the key out.
fn colours(libraries: Map<String, Value>) -> Set {
    let value = if libraries.is_empty() { Value::Null } else { Value::Object(libraries) };
    Set { key: LIBRARY_COLORS, value, project: false }
}

/// Whether the name, the help or the id of `key` holds `search`, a text of [`kit_i18n::searched`]: in the language shown, and in English.
fn matches(key: &Key, search: &str) -> bool {
    let texts = || [kit_i18n::text(key.title), kit_i18n::text(key.help), key.id, key.title, key.help];
    search.is_empty() || texts().iter().any(|text| kit_i18n::searched(text).contains(search))
}

/// `#RRGGBB`, in either case, as the key holds it.
fn rgb(text: &str) -> Option<[u8; 3]> {
    labcraft_diagram::Rgb::parse(text).map(|colour| colour.0)
}

fn hex([red, green, blue]: [u8; 3]) -> String {
    format!("#{red:02X}{green:02X}{blue:02X}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_choice_of_a_setting_is_shown_with_an_underscore() {
        let shown = |name: &str| choice(name);
        assert_eq!(shown("select_then_wire"), "Select then wire");
        assert_eq!(shown("labcraft"), "LabCraft");
        for key in KEYS {
            if let Kind::Choice(names, _) = key.kind {
                for name in names {
                    assert!(!shown(name).contains('_'), "{}: `{name}` is shown as `{}`", key.id, shown(name));
                }
            }
        }
    }

    #[test]
    fn each_choice_of_each_setting_has_its_own_name() {
        for key in KEYS {
            if let Kind::Choice(names, _) = key.kind {
                for name in names {
                    let capital = match *name {
                        "labcraft" => "LabCraft".to_owned(),
                        "en" => "English".to_owned(),
                        "fr" => "Français".to_owned(),
                        name => crate::block::capital(&name.replace('_', " ")),
                    };
                    assert_eq!(choice_name(name), Some(capital.as_str()), "{}: `{name}`", key.id);
                }
            }
        }
    }

    /// The advanced keys of a group come last, under a heading over the first that the search keeps (ide.md 2).
    #[test]
    fn the_advanced_keys_of_a_group_come_last_under_their_heading() {
        let headings = |search: &str| -> Vec<(&'static str, Option<String>)> {
            let groups = groups(&Stores::default(), false, search, &[]);
            groups.into_iter().next().unwrap().rows.into_iter().map(|row| (row.key, row.heading)).collect()
        };
        let whole = (labcraft_engine::settings::WHOLE_PIXELS, Some("Advanced".to_owned()));
        let all = headings("");
        assert_eq!(all.last(), Some(&whole));
        assert_eq!(all.iter().filter(|(_, heading)| heading.is_some()).count(), 1);
        assert_eq!(headings("whole pixels"), [whole]);
        assert_eq!(headings("reduced motion"), [(labcraft_engine::settings::REDUCED_MOTION, None)]);
    }

    #[test]
    fn the_search_keeps_a_key_by_its_title_its_help_or_its_key() {
        let key = labcraft_engine::settings::find(labcraft_engine::settings::DRAG_PANS).unwrap();
        assert!(matches(key, ""));
        assert!(matches(key, "pans"));
        assert!(matches(key, "rectangle"));
        assert!(matches(key, "editor.drag"));
        assert!(!matches(key, "theme"));
    }

    #[test]
    fn a_row_shows_what_the_shown_store_holds() {
        let key = find(labcraft_engine::settings::DRAG_PANS).unwrap();
        let mut stores = Stores::of_user(&Map::new());
        let held = |stores: &Stores, project| {
            let row = row(key, stores, project, &[]);
            (row.held, row.reset, row.note)
        };
        assert_eq!(held(&stores, false), (None, false, None));
        stores.project.insert(key.id.to_owned(), json!(true));
        assert_eq!(held(&stores, false), (None, false, Some("Project: On".to_owned())));
        assert_eq!(held(&stores, true), (Some("From the project".to_owned()), true, None));
        stores.user.insert(key.id.to_owned(), json!(false));
        let hidden = "From the user. The project hides it: its value is in force".to_owned();
        assert_eq!(held(&stores, false), (Some(hidden), true, Some("Project: On".to_owned())));
        stores.project.clear();
        assert_eq!(held(&stores, true), (None, false, Some("From your settings".to_owned())));
        let wire = find(labcraft_engine::settings::DRAG_BETWEEN_FRAMES).unwrap();
        stores.project.insert(wire.id.to_owned(), json!("stay"));
        assert_eq!(row(wire, &stores, false, &[]).note.as_deref(), Some("Project: Stay"));
        let theme = find(labcraft_engine::settings::THEME).unwrap();
        assert_eq!(row(theme, &stores, true, &[]).locked.as_deref(), Some("User only"));
        let operator = find(labcraft_engine::settings::OPERATOR_WINDOW).unwrap();
        assert_eq!(row(operator, &stores, false, &[]).locked.as_deref(), Some("Project only"), "only a project holds it");
        assert_eq!(row(operator, &stores, true, &[]).locked, None);
        assert_eq!(row(theme, &stores, false, &[]).locked, None);
    }

    /// A key that the user did not set shows what the system asks for, with no marker and no `Reset`.
    #[test]
    fn a_row_shows_what_the_system_asks_for_until_the_user_sets_it() {
        let key = find(labcraft_engine::settings::REDUCED_MOTION).unwrap();
        let mut stores = Stores { system: Map::from_iter([(key.id.to_owned(), json!(true))]), ..Stores::default() };
        let shown = |stores: &Stores| {
            let row = row(key, stores, false, &[]);
            (row.control, row.reset, row.note)
        };
        assert_eq!(shown(&stores), (Control::Toggle(true), false, Some("From the system".to_owned())));
        stores.user.insert(key.id.to_owned(), json!(false));
        assert_eq!(shown(&stores), (Control::Toggle(false), true, None));
    }

    /// `text` with 30 % more letters, as another language may need.
    fn longer(text: &str) -> String {
        let more = (text.chars().count() * 3).div_ceil(10);
        text.chars().chain(text.chars().filter(char::is_ascii_lowercase).cycle().take(more)).collect()
    }

    /// The groups with every text longer, and every row held, with its `Reset` and a note.
    fn longer_groups(project: bool) -> Vec<Group> {
        let mut groups = groups(&Stores::of_user(&Map::new()), project, "", &["main".to_owned()]);
        for group in &mut groups {
            group.title = longer(&group.title);
            for row in &mut group.rows {
                row.title = longer(&row.title);
                row.help = longer(&row.help);
                row.held = Some(longer("From the project"));
                row.reset = true;
                row.note = Some(longer("From your settings"));
                if let Control::Choice { names, .. } = &mut row.control {
                    names.iter_mut().for_each(|name| *name = longer(name));
                }
            }
        }
        groups
    }

    /// With texts 30 % longer, the page keeps the width that the dialog gives it, and nothing goes past it.
    #[test]
    fn longer_texts_keep_the_width_of_the_dialog() {
        use egui::accesskit::Role;
        use egui_kittest::kittest::{NodeT as _, Queryable as _};
        for (size, scale) in [([1280.0, 720.0], 1.0), ([1280.0, 720.0], 2.0), ([640.0, 400.0], 1.0), ([640.0, 400.0], 2.0)] {
            for project in [false, true] {
                let groups = longer_groups(project);
                let long = "a-name-with-no-end".repeat(12);
                let mut view = View::default();
                let mut fonts = false;
                let harness = egui_kittest::Harness::builder().with_size(egui::Vec2::from(size)).with_pixels_per_point(scale);
                let mut harness = harness.build_ui_state(
                    |ui, widths: &mut (f32, f32)| {
                        // egui is built without its fonts: the text is drawn from the frame after they are given.
                        if !std::mem::replace(&mut fonts, true) {
                            let mut given = egui::FontDefinitions::empty();
                            given.font_data.insert("Inter".to_owned(), egui::FontData::from_static(INTER).into());
                            for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                                given.families.insert(family, vec!["Inter".to_owned()]);
                            }
                            ui.ctx().set_fonts(given);
                            return;
                        }
                        let ctx = ui.ctx().clone();
                        let room = dialog::room(&ctx, WIDTH, SHARE);
                        let modal = egui::Modal::new(egui::Id::unique("longer")).frame(dialog::frame(&ctx));
                        let shown = dialog::show(&ctx, modal, |ui| {
                            ui.set_width(room.x);
                            dialog::title(ui, &long, &mut dialog::Place::default());
                            view.show(ui, room.y, &groups, "", &mut |ui, id| match find(id).map(|key| (key, key.kind)) {
                                Some((_, Kind::LibraryColors)) => library_colors(ui, &mut None, &json!({ &long: "#2563EB" }), &[], &mut Vec::new()),
                                Some((key, Kind::Clients(leaf))) => kept(ui, key, leaf, &json!({ &long: { &long: "edits" } }), &mut Vec::new()),
                                _ => {}
                            });
                            ui.min_rect().width()
                        });
                        *widths = (room.x, shown.inner);
                    },
                    (0.0, 0.0),
                );
                harness.run_steps(6);
                assert!(harness.query_all_by_label_contains("Remove: a-name").next().is_some(), "CONTROL: the lists are drawn");
                let (given, taken) = *harness.state();
                assert!(given > 0.0 && (given - taken).abs() < 0.5, "{size:?}, {scale}: {taken} in {given}");
                let (left, right) = ((size[0] - given) / 2.0 - 0.5, (size[0] + given) / 2.0 + 0.5);
                for node in harness
                    // The cross is partly in the margin.
                    .query_all_by(|node| {
                        node.label().as_deref() != Some("Close (Esc)")
                            && matches!(node.role(), Role::Label | Role::Button | Role::CheckBox | Role::RadioButton | Role::ComboBox)
                    })
                {
                    let rect = node.rect();
                    assert!(
                        rect.left() >= left && rect.right() <= right,
                        "{size:?}: {:?} at {rect:?} in {left}..{right}",
                        node.accesskit_node().label()
                    );
                }
            }
        }
    }

    const INTER: &[u8] = include_bytes!("../../../assets/fonts/Inter-Regular.ttf");

    /// `panel.operator_window` (commands.md 9.9): `None`, then the functions of the project; the choice writes the name, and
    /// `None` writes `""`.
    #[test]
    fn the_operator_window_is_chosen_among_the_functions() {
        let key = find(labcraft_engine::settings::OPERATOR_WINDOW).unwrap();
        let functions = ["main".to_owned(), "soak".to_owned()];
        let mut stores = Stores::of_user(&Map::new());
        stores.project.insert(key.id.to_owned(), json!("soak"));
        let row = row(key, &stores, true, &functions);
        let Control::Choice { names, chosen } = row.control else { panic!("a choice") };
        assert_eq!((names, chosen), (vec!["None".to_owned(), "main".to_owned(), "soak".to_owned()], Some(2)));
        let chosen = |chosen| set(Answer::Choice { key: key.id, chosen }, true, &functions).map(|set| set.value);
        assert_eq!((chosen(1), chosen(0)), (Some(json!("main")), Some(json!(""))));
        assert_eq!(super::row(key, &stores, false, &functions).note.as_deref(), Some("Project: soak"));
    }

    /// What the question counts and says, for each store; what the user allowed the agents is no setting of the count.
    #[test]
    fn the_question_of_reset_all_says_how_many_go_and_what_stays() {
        let says = |stores: &Stores, project| question(&resets(stores, project), stores, project).join(" ");
        let mut stores = Stores::of_user(&Map::new());
        stores.user.insert("ai.policies".to_owned(), json!({ "claude": { "/p": "edits" } }));
        assert!(resets(&stores, false).is_empty(), "only what the agents were allowed");
        stores.user.insert(labcraft_engine::settings::THEME.to_owned(), json!("dark"));
        let one = "1 setting of this computer (User) will be reset. What you allowed the agents stays. This cannot be undone.";
        assert_eq!(says(&stores, false), one);
        stores.user.insert(AI_ENABLED.to_owned(), json!(false));
        let off = "2 settings of this computer (User) will be reset. AI agents, which you turned off, are on again. \
                   What you allowed the agents stays. This cannot be undone.";
        assert_eq!(says(&stores, false), off);
        stores.user.insert(AI_ENABLED.to_owned(), json!(true));
        assert!(!says(&stores, false).contains("on again"), "on already");
        stores.user.remove(AI_ENABLED);
        stores.user.remove("ai.policies");
        stores.user.insert(LIBRARY_COLORS.to_owned(), json!({ "core": "#2563EB", "io": "#2563EB" }));
        let two = "2 settings of this computer (User) will be reset. The colors you picked for the libraries go too. \
                   This cannot be undone.";
        assert_eq!(says(&stores, false), two);
        stores.project.insert(labcraft_engine::settings::DRAG_PANS.to_owned(), json!(true));
        let project = "1 setting of this project (Project) will be reset: yours applies again, else its default. This cannot be undone.";
        assert_eq!(says(&stores, true), project);
        // A key in the store that may not hold it is not one that the command takes out.
        stores.user.insert(labcraft_engine::settings::OPERATOR_WINDOW.to_owned(), json!("main"));
        assert_eq!(resets(&stores, false).len(), 2);
    }

    #[test]
    fn the_last_library_reset_takes_the_key_out() {
        assert_eq!(colours(Map::new()), Set { key: LIBRARY_COLORS, value: Value::Null, project: false });
        assert_eq!(hex([0x25, 0x63, 0xEB]), "#2563EB");
        assert_eq!(rgb("#2563eb"), Some([0x25, 0x63, 0xEB]));
    }
}

/// The buttons of the question of `Reset all…`.
#[derive(Clone, Copy)]
enum Last {
    Reset,
    Cancel,
}
