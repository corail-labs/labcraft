//! The list of types of a terminal of the function (notation 2.4; decision of the owner, 2026-11-19): after the name of a
//! new terminal, or from "Type…", the types to choose from, searched as quick insertion searches, so that nobody types a
//! type. What is typed and is no type of the list is its last row, told from the types (`[f64[V]]`); the command judges it. The same list
//! gives the type arguments of a call (0.7.0, notation 2.6): "Type…" of its block, one list per type variable, and the
//! type of `queue.new` or `notifier.new` inserted. The units alone give the unit of a `core.with_unit` or a
//! `core.unitless` (0.8.0, notation 2.7), searched the same way.

use std::sync::Arc;

use egui::RichText;
use kit_i18n::{Said, en, tf, tl};
use labcraft_edit::DefaultReading;
use labcraft_editor::NoType;
use labcraft_editor::insertion::Catalog;
use labcraft_editor::sources::{clicked_elsewhere, take_key};
use labcraft_types::panel::Kind;
use serde_json::{Value, json};

/// The types of the language first (spec 3.1), the frequent ones at the top, then numbers with the units of an
/// instrument.
const BUILT_IN: &[&str] = &[
    "f64",
    "bool",
    "string",
    "i64",
    "error",
    "duration",
    "timestamp",
    "f64[V]",
    "f64[A]",
    "f64[s]",
    "f64[Hz]",
    "f64[Ω]",
    "f64[W]",
    "i32",
    "u8",
    "u16",
    "u32",
    "u64",
    "i8",
    "i16",
    "f32",
    "bytes",
    "c64",
    "c128",
];

/// At most this many units found by their name show (decision of the owner, 2026-11-19).
const UNITS_SHOWN: usize = 12;

/// What is typed as a unit is spelt: `ohm` is `Ω`, `deg` is `°`, and a `u` before a unit is `µ`, so that a keyboard
/// without them finds them.
fn spelt(query: &str) -> String {
    let mut text = query.replace("ohm", "Ω").replace("Ohm", "Ω").replace("deg", "°");
    if let Some(rest) = text.strip_prefix('u')
        && !rest.is_empty()
    {
        text = format!("µ{rest}");
    }
    text
}

/// The units that what is typed names (decision of the owner, 2026-11-19): the one it spells first, then those that start
/// with it, as typed, then whatever its case; at most [`UNITS_SHOWN`].
fn units_for(query: &str) -> Vec<String> {
    let query = spelt(query.trim());
    if query.is_empty() || query.contains(['[', ']', ' ']) {
        return Vec::new();
    }
    let units = labcraft_types::unit_names(true);
    let lower = query.to_lowercase();
    let mut found: Vec<String> = units.iter().filter(|unit| **unit == query).cloned().collect();
    found.extend(units.iter().filter(|unit| unit.starts_with(&query) && **unit != query).cloned());
    found.extend(units.iter().filter(|unit| !unit.starts_with(&query) && unit.to_lowercase().starts_with(&lower)).cloned());
    found.dedup();
    found.truncate(UNITS_SHOWN);
    found
}

/// Whether `typed` names `ty`, a type of the list, whatever its case, by its whole name or by its last part. Two units can differ by
/// their case alone: `f64[S]`, in siemens, is not `f64[s]`.
fn names(typed: &str, ty: &str) -> bool {
    let typed_lower = typed.to_lowercase();
    let same = ty.to_lowercase() == typed_lower || ty.rsplit('.').next().is_some_and(|last| last.to_lowercase() == typed_lower);
    let another_unit = typed != ty
        && typed.strip_suffix(']').and_then(|typed| typed.split_once('[')).is_some_and(|(kind, unit)| {
            ty.split_once('[').is_some_and(|(of, _)| of == kind) && labcraft_types::unit_names(true).iter().any(|known| known == unit)
        });
    same && !another_unit
}

/// At most this many rows show.
const SHOWN: usize = 40;

/// The id of the area of the list.
const AREA: &str = "labcraft-type-list";

/// What the type chosen is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Purpose {
    /// `signature.add` of `terminal`, with its default for an input.
    Add { default: Option<String> },
    /// `signature.set_type` of `terminal`.
    Set,
    /// `type.create` of the `.lct` of `file`: an alias of the type chosen (decision of the owner, 2026-11-19).
    Define,
    /// `node.set_types` of `node`: one type for each of its `variables`, in order, `chosen` holding those already
    /// chosen; Escape on any of them writes nothing (decision of the owner, 2026-12-09).
    Types { node: String, variables: Vec<String>, chosen: Vec<String> },
    /// The type of `call` inserted (`queue.new`), which waits for it: Escape inserts it without one (notation 2.6).
    Insert { call: String },
    /// `node.set_unit` of `node`, a `core.with_unit` or a `core.unitless`: a unit, not a type, from the list of the units;
    /// Escape leaves the node as it is, without one when it was just inserted (notation 2.7).
    Unit { node: String },
    /// The view `Type` of the `.lct` of `file` (ide.md 3): `type.set_member` of the field `member`, which keeps its `unit`
    /// when the type chosen has a number without one.
    Member { member: String, unit: Option<String> },
    /// The same, its unit, from the list of the units, [`NO_UNIT`] first: its type `ty` with the unit chosen, or without.
    MemberUnit { member: String, ty: String },
    /// `type.add_member` of the field `name`, which waits for its type.
    AddField { name: String },
    /// `type.set_member` of the variant `member`, which holds `values`: the type chosen in place of the one `at`, or
    /// added after them.
    Values { member: String, values: Vec<String>, at: Option<usize> },
    /// `type.set_alias` of the alias `name`.
    Alias { name: String },
    /// `structure.set_carry_type` of the carry `carry` of the loop `structure` (notation 2.6, #829); [`NO_TYPE`] first
    /// unless `no_type` is absent, which removes the type that the carry writes, greyed when it is refused.
    CarryType { structure: String, carry: String, no_type: NoType },
}

impl TypeList {
    /// Something asked waits for the type to choose: a new terminal, a node to insert, a new field, the types of a node.
    /// The others change the type of what is written already.
    pub fn holds(&self) -> bool {
        matches!(self.purpose, Purpose::Add { .. } | Purpose::Insert { .. } | Purpose::AddField { .. } | Purpose::Types { .. })
    }
}

/// The element of the front panel that a new terminal shows (ide.md 3): the list has only the types that its kind shows.
pub(crate) struct OfElement {
    /// None for a kind that the table does not hold, which takes any type.
    pub kind: Option<&'static Kind>,
    pub catalog: Arc<Catalog>,
    /// The library of the file, which the types are written for.
    pub library: String,
    /// The panel, which takes the keyboard back.
    pub panel: Option<egui::Id>,
}

/// The list open, over the window.
pub(crate) struct TypeList {
    pub function: String,
    pub file: String,
    /// `input x` or `output x`.
    terminal: String,
    purpose: Purpose,
    /// For [`Purpose::Set`]: the terminal is an element parameter, which the type chosen keeps (`element T`, spec 10.1).
    pub element: bool,
    /// The types of the project and of its libraries (`Verdict`, `visa.Session`), after those of the language.
    project: Vec<String>,
    at: egui::Pos2,
    query: String,
    chosen: usize,
    focused: bool,
    /// The revision of `file` that the command is made against: `expected_revision` (commands.md 9.1).
    revision: Option<String>,
    /// The type that the list opens on, chosen, before anything is typed: that of the default of a new input
    /// (notation 2.6, #827).
    pub offered: Option<String>,
    /// For [`Purpose::Add`]: the element that the terminal is made from.
    pub of_element: Option<OfElement>,
}

/// The first row of the units of a field: its type without a unit.
pub(crate) const NO_UNIT: &str = en!("no unit");

/// The first row of the types of a carry that writes one: none, the carry then having the type of its initial value
/// (spec 6.2, #829).
pub(crate) const NO_TYPE: &str = en!("No type");

/// How the list closed.
pub(crate) enum Closed {
    Open,
    Cancelled,
    /// The command to send, and its parameters.
    Picked(&'static str, Value),
    /// For [`Purpose::Insert`], the type arguments that the call takes: none after Escape.
    Typed(Vec<String>),
    /// What was chosen gives no command, and why: a unit that is not one.
    Refused(Said),
}

impl TypeList {
    pub fn new(function: String, file: String, terminal: String, purpose: Purpose, project: Vec<String>, at: egui::Pos2) -> TypeList {
        TypeList {
            function,
            file,
            terminal,
            purpose,
            element: false,
            project,
            at,
            query: String::new(),
            chosen: 0,
            focused: false,
            revision: None,
            offered: None,
            of_element: None,
        }
    }

    /// What the type chosen is for.
    pub fn purpose(&self) -> &Purpose {
        &self.purpose
    }

    /// It gives an input of the function another type: that is in the file, whatever a drawing kept shows (ide.md 3).
    pub fn sets_an_input(&self) -> bool {
        self.purpose == Purpose::Set && self.terminal.starts_with("input ")
    }

    /// What the status bar says once the terminal made from an element has the type `ty`.
    pub fn said_made(&self, ty: &str) -> Option<Said> {
        let (side, name) = self.terminal.split_once(' ')?;
        Some(crate::panel_edit::said_made(side == "input", &format!("{name}: {ty}")))
    }

    /// Why "No type" is greyed in the list of a carry, when it is (#829).
    fn refusal(&self) -> Option<&str> {
        match &self.purpose {
            Purpose::CarryType { no_type: NoType::Refused(why), .. } => Some(why),
            _ => None,
        }
    }

    /// The list opens on `ty`, chosen, before anything is typed: the type a carry has (#829), below "No type".
    pub fn open_on(&mut self, ty: Option<String>) {
        self.offered = ty;
        self.chosen = self.rows().iter().position(|row| Some(row) == self.offered.as_ref()).unwrap_or(0);
    }

    /// The command chosen is made against this `revision` of the file: a file changed since is `file.stale`.
    pub fn against(&mut self, revision: Option<String>) {
        self.revision = revision;
    }

    /// The rows for the query: the types that hold it, those of the language first; what is typed, when it names none of them.
    fn rows(&self) -> Vec<String> {
        if let Purpose::Unit { .. } | Purpose::MemberUnit { .. } = self.purpose {
            return self.unit_rows();
        }
        let query = self.query.trim().to_lowercase();
        let units: Vec<String> = units_for(&self.query).into_iter().map(|unit| format!("f64[{unit}]")).collect();
        // A unit spelt exactly comes first: `mV` gives `f64[mV]`.
        let spelt_exactly = format!("f64[{}]", spelt(self.query.trim()));
        let mut rows: Vec<String> = units.iter().filter(|ty| **ty == spelt_exactly).cloned().collect();
        for ty in BUILT_IN.iter().map(|ty| (*ty).to_owned()).chain(self.project.iter().cloned()).chain(units.iter().cloned()) {
            if (query.is_empty() || ty.to_lowercase().contains(&query) || units.contains(&ty)) && !rows.contains(&ty) {
                rows.push(ty);
            }
        }
        let typed = self.query.trim();
        if !typed.is_empty() && !rows.iter().any(|row| names(typed, row)) {
            rows.push(typed.to_owned());
        }
        if let Some((of, kind)) = self.of_element.as_ref().and_then(|of| Some((of, of.kind?))) {
            rows.retain(|ty| of.catalog.shown_by(kind, ty, &of.library));
        }
        if typed.is_empty()
            && let Some(offered) = &self.offered
        {
            rows.retain(|row| row != offered);
            rows.insert(0, offered.clone());
        }
        if let Purpose::CarryType { no_type: NoType::Offered | NoType::Refused(_), .. } = self.purpose
            && typed.is_empty()
        {
            rows.insert(0, NO_TYPE.to_owned());
        }
        rows
    }

    /// `row` as the list shows it: the rows that are no type and no unit are texts of the window.
    fn shown<'a>(&self, row: &'a str) -> &'a str {
        match self.purpose {
            Purpose::MemberUnit { .. } if row == NO_UNIT => kit_i18n::text(row),
            Purpose::CarryType { .. } if row == NO_TYPE => kit_i18n::text(row),
            _ => row,
        }
    }

    /// Whether `row` is what is typed, and no type of the list. A unit typed is a row as the others.
    fn is_as_typed(&self, row: &str) -> bool {
        let of_units = matches!(self.purpose, Purpose::Unit { .. } | Purpose::MemberUnit { .. });
        !of_units && row == self.query.trim() && !BUILT_IN.contains(&row) && !self.project.iter().any(|ty| ty == row)
    }

    /// The rows of the list of the units for the query: with nothing typed, the names of the table, then their prefixed
    /// forms; otherwise the units that it names, as for a type, then what is typed (`V/s`), when no row is it.
    fn unit_rows(&self) -> Vec<String> {
        let typed = self.query.trim();
        if typed.is_empty() {
            let mut rows = labcraft_types::unit_names(false);
            if let Purpose::MemberUnit { .. } = self.purpose {
                rows.insert(0, NO_UNIT.to_owned());
            }
            let prefixed: Vec<String> = labcraft_types::unit_names(true).into_iter().filter(|unit| !rows.contains(unit)).collect();
            rows.extend(prefixed);
            return rows;
        }
        let mut rows = units_for(typed);
        if !rows.iter().any(|row| row == typed) {
            rows.push(typed.to_owned());
        }
        rows
    }

    /// The command that the type `ty` asks for.
    fn command(&self, ty: &str) -> (&'static str, Value) {
        match &self.purpose {
            Purpose::Add { default } => {
                let mut params = json!({ "file": self.file, "terminal": self.terminal, "type": ty });
                if let (Some(default), Some(object)) = (default, params.as_object_mut()) {
                    object.insert("default".to_owned(), json!(default));
                }
                ("signature.add", params)
            }
            Purpose::Set => {
                // `element T` typed in full is kept as it is.
                let ty = if self.element && !ty.starts_with("element ") { format!("element {ty}") } else { ty.to_owned() };
                ("signature.set_type", json!({ "file": self.file, "terminal": self.terminal, "type": ty }))
            }
            Purpose::Define => ("type.create", json!({ "path": self.file, "definition": ty })),
            Purpose::Types { node, chosen, .. } => {
                let types: Vec<&str> = chosen.iter().map(String::as_str).chain([ty]).collect();
                ("node.set_types", json!({ "file": self.file, "node": node, "types": types }))
            }
            Purpose::Unit { node } => ("node.set_unit", json!({ "file": self.file, "node": node, "unit": ty })),
            Purpose::Member { member, unit } => {
                let ty = labcraft_edit::keep_unit(ty, unit.as_deref(), &labcraft_types::Limits::default());
                ("type.set_member", json!({ "file": self.file, "member": member, "type": ty }))
            }
            // Never asked: [`TypeList::chosen`] gives the type with its unit.
            Purpose::MemberUnit { member, .. } => ("type.set_member", json!({ "file": self.file, "member": member })),
            Purpose::AddField { name } => ("type.add_member", json!({ "file": self.file, "name": name, "type": ty })),
            Purpose::Values { member, values, at } => {
                let mut values = values.clone();
                match at.and_then(|at| values.get_mut(at)) {
                    Some(value) => ty.clone_into(value),
                    None => values.push(ty.to_owned()),
                }
                ("type.set_member", json!({ "file": self.file, "member": member, "values": values }))
            }
            Purpose::Alias { .. } => ("type.set_alias", json!({ "file": self.file, "type": ty })),
            Purpose::CarryType { structure, carry, no_type } => {
                let mut params = json!({ "file": self.file, "structure": structure, "carry": carry });
                if (ty != NO_TYPE || *no_type == NoType::Absent)
                    && let Some(object) = params.as_object_mut()
                {
                    object.insert("type".to_owned(), json!(ty));
                }
                ("structure.set_carry_type", params)
            }
            // Never asked: the insertion takes the type, which [`TypeList::chosen`] gives it.
            Purpose::Insert { .. } => ("node.add", json!({ "file": self.file, "call": ty })),
        }
    }

    /// How the list closes without a type: an insertion that waits for one is made without it, as Escape makes it
    /// (notation 2.6); anything else writes nothing.
    fn dismissed(&self) -> Closed {
        match self.purpose {
            Purpose::Insert { .. } => Closed::Typed(Vec::new()),
            _ => Closed::Cancelled,
        }
    }

    /// The type `ty` chosen: the list goes on to the next variable of a call while one is left, or it closes, with the
    /// command made against the revision of its file when it has one.
    fn chosen(&mut self, ty: &str) -> Closed {
        match (self.pick(ty), &self.revision) {
            (Closed::Picked(id, mut params), Some(revision)) => {
                if let Some(object) = params.as_object_mut() {
                    object.insert("expected_revision".to_owned(), json!({ (self.file.clone()): revision }));
                }
                Closed::Picked(id, params)
            }
            (closed, _) => closed,
        }
    }

    fn pick(&mut self, ty: &str) -> Closed {
        // "No type" greyed: Enter on it says why, as its tooltip does (#829).
        if let Some(why) = self.refusal()
            && ty == NO_TYPE
        {
            return Closed::Refused(Said::message(why.to_owned()));
        }
        if let Purpose::Insert { .. } = self.purpose {
            return Closed::Typed(vec![ty.to_owned()]);
        }
        // The unit of a field: its type with that unit, which `edit` writes.
        if let Purpose::MemberUnit { member, ty: of } = &self.purpose {
            let unit = Some(ty).filter(|unit| *unit != NO_UNIT);
            return match labcraft_edit::with_unit(of, unit, &labcraft_types::Limits::default()) {
                Ok(typed) => Closed::Picked("type.set_member", json!({ "file": self.file, "member": member, "type": typed })),
                Err(error) => Closed::Refused(Said::as_it_is(error.message)),
            };
        }
        if let Purpose::Types { variables, chosen, .. } = &mut self.purpose
            && chosen.len() + 1 < variables.len()
        {
            chosen.push(ty.to_owned());
            self.query.clear();
            self.chosen = 0;
            // The search takes the keyboard back for the next variable, after a click on a row took it.
            self.focused = false;
            return Closed::Open;
        }
        let (id, params) = self.command(ty);
        Closed::Picked(id, params)
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Closed {
        let rows = self.rows();
        let key = |key: egui::Key| take_key(ctx, AREA, key);
        let (down, up, enter, escape) = (key(egui::Key::ArrowDown), key(egui::Key::ArrowUp), key(egui::Key::Enter), key(egui::Key::Escape));
        if escape {
            return self.dismissed();
        }
        if down && !rows.is_empty() {
            self.chosen = (self.chosen + 1) % rows.len().min(SHOWN);
        }
        if up && !rows.is_empty() {
            self.chosen = self.chosen.checked_sub(1).unwrap_or(rows.len().min(SHOWN) - 1);
        }
        self.chosen = self.chosen.min(rows.len().saturating_sub(1));
        let mut clicked = None;
        // The frame where the list opens still sees the click that opened it, on a row of quick insertion (#328): that
        // click does not close it. Nor does the Enter that wrote the name of a new terminal or of an alias choose a row: the list of a terminal opens on
        // the type of its default, which another Enter takes (#827).
        let first = !self.focused;
        let title = match &self.purpose {
            Purpose::Add { .. } => tf!("The type of {name}", name = self.terminal),
            Purpose::Set => tf!("A new type for {name}", name = self.terminal),
            Purpose::Define => tf!("The type that {file} stands for", file = self.file),
            Purpose::Types { node, variables, chosen } => match variables.get(chosen.len()) {
                Some(variable) if variables.len() > 1 => {
                    tf!("The type {variable} of {node}, {index} of {count}", variable, node, index = chosen.len() + 1, count = variables.len())
                }
                Some(variable) => tf!("The type {variable} of {node}", variable, node),
                None => tf!("The types of {node}", node),
            },
            Purpose::Insert { call } => tf!("The type of {call} (Escape: none yet)", call),
            Purpose::Unit { node } => tf!("The unit of {name}", name = node),
            Purpose::Member { member, .. } => tf!("A new type for {name}", name = member),
            Purpose::MemberUnit { member, .. } => tf!("The unit of {name}", name = member),
            Purpose::AddField { name } => tf!("The type of {name}", name),
            Purpose::Values { member, at: Some(_), .. } => tf!("A new type for a value of {member}", member),
            Purpose::Values { member, at: None, .. } => tf!("The type of a new value of {member}", member),
            Purpose::Alias { name } => tf!("The type that {name} names", name),
            Purpose::CarryType { carry, .. } => tf!("A new type for the carry {carry}", carry),
        };
        let hint = if let Purpose::Unit { .. } | Purpose::MemberUnit { .. } = self.purpose { tl!("Search a unit") } else { tl!("Search a type") };
        let area = egui::Area::new(egui::Id::unique(AREA)).order(egui::Order::Foreground).fixed_pos(self.at).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_width(260.0);
                ui.label(RichText::new(title).small().weak());
                let before = self.query.clone();
                let field = ui.add(egui::TextEdit::singleline(&mut self.query).hint_text(hint).desired_width(f32::INFINITY));
                if !self.focused {
                    ui.memory_mut(|memory| memory.request_focus_with_filter(field.id, labcraft_editor::sources::ARROWS));
                    self.focused = true;
                }
                if self.query != before {
                    self.chosen = 0;
                }
                crate::list::choices(ui).show(ui, |ui| {
                    let refused = self.refusal().map(kit_i18n::message);
                    for (at, row) in rows.iter().take(SHOWN).enumerate() {
                        let as_typed = self.is_as_typed(row);
                        if as_typed && at > 0 {
                            ui.separator();
                        }
                        let text = if as_typed {
                            RichText::new(tf!("Write `{row}` as typed", row)).weak()
                        } else {
                            RichText::new(self.shown(row)).monospace()
                        };
                        let label = egui::Button::selectable(at == self.chosen, text);
                        let response = match &refused {
                            Some(why) if row == NO_TYPE => ui.add_enabled(false, label).on_disabled_hover_text(why),
                            _ => ui.add(label),
                        };
                        if at == self.chosen && (down || up) {
                            response.scroll_to_me(None);
                        }
                        if response.clicked() {
                            clicked = Some(at);
                        }
                    }
                });
            });
        });
        let opening_enter = first && matches!(self.purpose, Purpose::Add { .. } | Purpose::Define);
        let picked = clicked.or((enter && !opening_enter).then_some(self.chosen)).and_then(|at| rows.get(at));
        if let Some(ty) = picked {
            return self.chosen(ty);
        }
        if !first && clicked_elsewhere(ctx, &area.response) {
            return self.dismissed();
        }
        Closed::Open
    }
}

/// Whether the text of a new terminal gives its type: `name: type`, before any `=`.
pub(crate) fn has_type(text: &str) -> bool {
    text.split('=').next().is_some_and(|head| head.contains(':'))
}

/// `name` or `name = default` as a field gives it, with no type: the name, and the default.
pub(crate) fn name_and_default(text: &str) -> (String, Option<String>) {
    match text.split_once('=') {
        Some((name, default)) => (name.trim().to_owned(), Some(default.trim().to_owned()).filter(|default| !default.is_empty())),
        None => (text.trim().to_owned(), None),
    }
}

/// The default of a new input, typed in a file of `library`, as `signature.add` takes it, and the type the list opens on
/// (notation 2.6, #827): a literal as typed, of its type (`0.5 A`, `f64[A]`); a variant of an enumeration that the
/// project knows as typed, of that enumeration (`Mode.Fast`, `Mode`); a function, or a number mistyped, as typed, of no
/// type (`0,5 A`, which `signature.add` refuses); and a text, what reads as no constant or as a name of no value, between
/// quotes (`soak.log`, `"soak.log"`), of the text type.
pub(crate) fn read_default(default: &str, catalog: &Catalog, library: &str) -> (String, Option<String>) {
    let as_typed = |ty: Option<String>| (default.to_owned(), ty);
    let text = || (labcraft_editor::quoted(default), Some("string".to_owned()));
    match labcraft_edit::default_reading(default, &labcraft_types::Limits::default()) {
        DefaultReading::Literal(ty) => as_typed(ty),
        DefaultReading::Path(path) if catalog.names_a_function(&path, library) => as_typed(None),
        DefaultReading::Path(path) => match path.rsplit_once('.') {
            Some((ty, variant))
                if catalog.enumeration(ty, library).is_some_and(|found| !found.whole || found.variants.iter().any(|known| known.name == variant)) =>
            {
                as_typed(Some(ty.to_owned()))
            }
            _ => text(),
        },
        DefaultReading::Construction(ty) => {
            let listed = catalog.lists_type(&ty, library);
            as_typed(listed.then_some(ty))
        }
        DefaultReading::Mistyped => as_typed(None),
        DefaultReading::Nothing => text(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{NO_TYPE, NoType, Purpose, TypeList, name_and_default};

    fn list(purpose: Purpose) -> TypeList {
        TypeList::new("main".to_owned(), "main.lcf".to_owned(), "input gain".to_owned(), purpose, vec!["Verdict".to_owned()], egui::Pos2::ZERO)
    }

    /// ArrowDown on the very next frame must leave the focus in the search field (#667).
    fn arrow_after_opening(mut show: impl FnMut(&egui::Context)) {
        let ctx = egui::Context::default();
        ctx.run_pass(Default::default(), &mut show).drop_without_applying_deltas();
        let field = ctx.memory(|memory| memory.focused()).unwrap();
        let down = egui::Event::Key { key: egui::Key::ArrowDown, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
        ctx.run_pass(egui::RawInput { events: vec![down], ..Default::default() }, show).drop_without_applying_deltas();
        assert!(ctx.memory(|memory| memory.has_focus(field)));
    }

    #[test]
    fn arrow_down_chooses_the_second_type_and_keeps_focus() {
        let mut types = list(Purpose::Set);
        arrow_after_opening(|ctx| assert!(matches!(types.show(ctx), super::Closed::Open)));
        assert_eq!(types.chosen, 1);
    }

    #[test]
    fn arrow_down_chooses_the_second_value_and_keeps_focus() {
        use crate::values::{Around, Chosen, ValueList};
        let values = ["a", "b"].map(|name| labcraft_editor::Seen { name: name.to_owned(), ty: "bool".to_owned() });
        let mut list = ValueList::new("main".into(), "main.lcf".into(), "match", Around::Nodes(vec![]), egui::Pos2::ZERO, values.into(), None);
        arrow_after_opening(|ctx| assert!(matches!(list.show(ctx), Chosen::Open)));
        assert_eq!(list.chosen, 1);
    }

    /// The rows, written by hand: the types that hold what is typed, those of the language first, then what is typed.
    #[test]
    fn the_rows_hold_what_is_typed() {
        let mut types = list(Purpose::Set);
        types.query = "verd".to_owned();
        assert_eq!(types.rows(), ["Verdict", "verd"]);
        types.query = "f64[V]".to_owned();
        assert_eq!(types.rows(), ["f64[V]"]);
        types.query = "f64[mV]".to_owned();
        assert_eq!(types.rows(), ["f64[mV]"]);
        types.query = String::new();
        assert_eq!(types.rows().first().map(String::as_str), Some("f64"));
        // A unit by its name (spec 3.3; decision of the owner, 2026-11-19).
        types.query = "mV".to_owned();
        assert_eq!(types.rows().first().map(String::as_str), Some("f64[mV]"));
        types.query = "kohm".to_owned();
        assert_eq!(types.rows().first().map(String::as_str), Some("f64[kΩ]"));
        types.query = "uA".to_owned();
        assert_eq!(types.rows().first().map(String::as_str), Some("f64[µA]"));
        types.query = "degC".to_owned();
        assert_eq!(types.rows().first().map(String::as_str), Some("f64[°C]"));
        types.query = "kg".to_owned();
        assert_eq!(types.rows().first().map(String::as_str), Some("f64[kg]"));
        types.query = String::new();
        assert_eq!(types.rows().last().map(String::as_str), Some("Verdict"));
    }

    /// #1420, by hand from the issue: what is typed is a row of its own, last, unless it is the name of a type of the list in another
    /// case, whole or its last part. A unit in another case is another unit, or none.
    #[test]
    fn what_is_typed_is_no_row_when_only_its_case_differs() {
        let rows = |project: &[&str], query: &str| {
            let mut types = list(Purpose::Set);
            types.project = project.iter().map(|ty| (*ty).to_owned()).collect();
            types.query = query.to_owned();
            types.rows()
        };
        for ty in ["Mode", "meas.raw.Mode"] {
            for query in ["mode", "MODE", "Mode", " mode "] {
                assert_eq!(rows(&[ty], query), [ty], "{query}");
            }
            assert_eq!(rows(&[ty], "mod"), [ty, "mod"]);
        }
        assert_eq!(rows(&["meas.raw.Mode"], "MEAS.raw.mode"), ["meas.raw.Mode"]);
        assert_eq!(rows(&["meas.raw.Mode"], "raw.Mode"), ["meas.raw.Mode", "raw.Mode"], "no file writes it so");
        assert_eq!(rows(&["Mode"], "[mode]"), ["[mode]"]);
        assert_eq!(rows(&["Mode"], "[f64[V]]"), ["[f64[V]]"]);
        assert_eq!(rows(&["Mode"], "Nothing"), ["Nothing"]);
        assert_eq!(rows(&[], "Bool"), ["bool"]);
        // Siemens and seconds (spec 3.3); nothing is measured in `v`.
        assert_eq!(rows(&[], "f64[S]"), ["f64[s]", "f64[S]"]);
        assert_eq!(rows(&[], "f64[v]"), ["f64[V]"]);
    }

    /// The list of the units of a `core.with_unit` (notation 2.7, #378), written by hand from spec 3.3: with nothing typed,
    /// the 25 names of its table first, then the prefixed ones; a name typed, searched as for a type; a compound unit, as
    /// typed. No type is offered, and the unit chosen is `node.set_unit` of the node; Escape writes nothing.
    #[test]
    fn the_list_of_the_units_offers_units_and_writes_set_unit() {
        let mut units = list(Purpose::Unit { node: "v".to_owned() });
        let rows = units.rows();
        let mut first: Vec<&str> = rows.iter().take(25).map(String::as_str).collect();
        first.sort_unstable();
        let mut spec: Vec<&str> = "m kg s A K mol cd g Hz N Pa J W C V F Ω S Wb T H min h °C °F".split(' ').collect();
        spec.sort_unstable();
        assert_eq!(first, spec);
        assert!(rows.iter().skip(25).any(|row| row == "mV") && rows.iter().skip(25).all(|row| !spec.contains(&row.as_str())));
        assert!(!rows.iter().any(|row| row.starts_with("f64") || row == "Verdict"), "units, not types");
        units.query = "mV".to_owned();
        assert_eq!(units.rows().first().map(String::as_str), Some("mV"));
        units.query = "kohm".to_owned();
        assert_eq!(units.rows().first().map(String::as_str), Some("kΩ"));
        units.query = "kg/(m*s)".to_owned();
        assert_eq!(units.rows(), ["kg/(m*s)"]);
        assert_eq!(units.command("mV"), ("node.set_unit", json!({ "file": "main.lcf", "node": "v", "unit": "mV" })));
        assert!(matches!(units.dismissed(), super::Closed::Cancelled));
    }

    #[test]
    fn a_type_chosen_sends_its_command() {
        let define = TypeList::new(String::new(), "Volts.lct".to_owned(), String::new(), Purpose::Define, Vec::new(), egui::Pos2::ZERO);
        assert_eq!(define.command("f64[V]"), ("type.create", json!({ "path": "Volts.lct", "definition": "f64[V]" })));
        let add = list(Purpose::Add { default: Some("2".to_owned()) });
        assert_eq!(add.command("f64"), ("signature.add", json!({ "file": "main.lcf", "terminal": "input gain", "type": "f64", "default": "2" })));
        assert_eq!(
            list(Purpose::Set).command("bool"),
            ("signature.set_type", json!({ "file": "main.lcf", "terminal": "input gain", "type": "bool" }))
        );
        // An element parameter keeps `element` (spec 10.1, #525).
        let mut element = list(Purpose::Set);
        element.element = true;
        assert_eq!(element.command("bool"), ("signature.set_type", json!({ "file": "main.lcf", "terminal": "input gain", "type": "element bool" })));
        assert_eq!(
            element.command("element i32"),
            ("signature.set_type", json!({ "file": "main.lcf", "terminal": "input gain", "type": "element i32" }))
        );
        // The type arguments of a call, one list per variable in order (commands.md 9.10; decision of the owner,
        // 2026-12-09): the first chosen keeps the list open on the second, the second writes both.
        let mut pair = list(Purpose::Types { node: "z".to_owned(), variables: vec!["A".to_owned(), "B".to_owned()], chosen: Vec::new() });
        pair.query = "bool".to_owned();
        assert!(matches!(pair.chosen("f64"), super::Closed::Open));
        assert!(pair.query.is_empty());
        assert!(matches!(pair.chosen("bool"), super::Closed::Picked("node.set_types", params)
            if params == json!({ "file": "main.lcf", "node": "z", "types": ["f64", "bool"] })));
        let mut one = list(Purpose::Types { node: "q".to_owned(), variables: vec!["T".to_owned()], chosen: Vec::new() });
        assert!(matches!(one.chosen("f64[A]"), super::Closed::Picked("node.set_types", params)
            if params == json!({ "file": "main.lcf", "node": "q", "types": ["f64[A]"] })));
        // A queue inserted takes the type chosen, and no command of its own.
        let mut insert = list(Purpose::Insert { call: "queue.new".to_owned() });
        assert!(matches!(insert.chosen("f64[A]"), super::Closed::Typed(types) if types == ["f64[A]"]));
        // The type of a carry (#829): "No type" first when it writes one, which removes it; a type chosen is written.
        let carry = |offered: bool| {
            let no_type = if offered { NoType::Offered } else { NoType::Absent };
            list(Purpose::CarryType { structure: "acc".to_owned(), carry: "k".to_owned(), no_type })
        };
        let set = |ty: &str| ("structure.set_carry_type", json!({ "file": "main.lcf", "structure": "acc", "carry": "k", "type": ty }));
        assert_eq!(carry(true).rows().first().map(String::as_str), Some(NO_TYPE));
        assert_eq!(carry(true).command(NO_TYPE), ("structure.set_carry_type", json!({ "file": "main.lcf", "structure": "acc", "carry": "k" })));
        assert_eq!(carry(true).command("f64[V]"), set("f64[V]"));
        assert!(!carry(false).rows().iter().any(|row| row == NO_TYPE));
        assert_eq!(carry(false).command("i32"), set("i32"));
        let mut searched = carry(true);
        searched.query = "f64".to_owned();
        assert!(!searched.rows().iter().any(|row| row == NO_TYPE));
        // Refused (decision of the owner, 2026-12-22): still first, greyed; chosen, it sends nothing and says why.
        let why = "Its initial value has the type `i32`: without its written type the carry `k` would have it, not `f64`".to_owned();
        let mut refused = list(Purpose::CarryType { structure: "acc".to_owned(), carry: "k".to_owned(), no_type: NoType::Refused(why.clone()) });
        assert_eq!(refused.rows().first().map(String::as_str), Some(NO_TYPE));
        assert!(matches!(refused.chosen(NO_TYPE), super::Closed::Refused(said) if said.english() == why));
        assert!(matches!(refused.chosen("i64"), super::Closed::Picked("structure.set_carry_type", _)));
        // It opens on the type the carry has, chosen, after "No type": Enter keeps it.
        let mut now = carry(true);
        now.open_on(Some("f64[V]".to_owned()));
        assert_eq!(now.rows().get(..2), Some(&[NO_TYPE.to_owned(), "f64[V]".to_owned()][..]));
        assert_eq!(now.chosen, 1);
        assert_eq!(name_and_default("gain = 2"), ("gain".to_owned(), Some("2".to_owned())));
        assert_eq!(name_and_default(" gain "), ("gain".to_owned(), None));
        assert!(super::has_type("gain: f64 = 2") && !super::has_type("gain = \"a:b\"") && !super::has_type("gain"));
    }

    /// `Mode`, an enumeration of the project, `sub.Gear` of a sub-library, and two functions, as `functions.list` gives them.
    fn catalog() -> labcraft_editor::insertion::Catalog {
        let listed = |library: &str, name: &str, kind: &str, typed: serde_json::Value| labcraft_editor::insertion::Listed {
            name: name.to_owned(),
            library: library.to_owned(),
            kind: kind.to_owned(),
            signature: String::new(),
            file: None,
            typed: serde_json::from_value(typed).unwrap(),
        };
        labcraft_editor::insertion::Catalog::new(&[
            listed("", "Mode", "type", json!({ "variants": [{ "name": "Fast" }, { "name": "Slow" }] })),
            listed("", "Limits", "type", json!({ "fields": [{ "name": "low", "type": "f64[V]" }] })),
            listed("sub", "sub.Gear", "type", json!({ "variants": [{ "name": "Low" }] })),
            listed("sub", "sub.shift", "function", json!({})),
            listed("core", "core.lt", "function", json!({})),
        ])
    }

    /// Notation 2.6 and #827, each line worked out by hand from the issue: the type of a literal where nothing is expected
    /// (spec 3.4), a time a `duration`; a variant of a known enumeration of that enumeration, as the file writes it; a
    /// function as typed, of no type; a text, a default that reads as no constant or as a name of no value, between
    /// quotes, of the text type; a default in quotes as typed.
    #[test]
    fn the_default_of_a_new_input_gives_its_type_and_a_text_its_quotes() {
        let catalog = catalog();
        let read = |default: &str, library: &str| super::read_default(default, &catalog, library);
        let typed = |default: &str, ty: &str| (default.to_owned(), Some(ty.to_owned()));
        assert_eq!(read("0.5 A", ""), typed("0.5 A", "f64[A]"));
        assert_eq!(read("200 ms", ""), typed("200 ms", "duration"));
        assert_eq!(read("3", ""), typed("3", "i32"));
        assert_eq!(read("true", ""), typed("true", "bool"));
        assert_eq!(read("Mode.Fast", ""), typed("Mode.Fast", "Mode"));
        assert_eq!(read("Gear.Low", "sub"), typed("Gear.Low", "Gear"));
        assert_eq!(read("sub.Gear.Low", ""), typed("sub.Gear.Low", "sub.Gear"));
        assert_eq!(read("Limits { low: 1 V }", ""), typed("Limits { low: 1 V }", "Limits"));
        assert_eq!(read("core.lt", ""), ("core.lt".to_owned(), None));
        // A number keeps what is typed, for `check` to name what is wrong (`LC2008`, `LC3017`).
        assert_eq!(read("0.5 ohm", ""), ("0.5 ohm".to_owned(), None));
        assert_eq!(read("[1, 2.5]", ""), ("[1, 2.5]".to_owned(), None));
        // A number mistyped too, for `signature.add` to refuse: never a text (decision of the owner, 2026-12-22).
        for mistyped in ["0,5 A", "1.", "192.168.1.5"] {
            assert_eq!(read(mistyped, ""), (mistyped.to_owned(), None));
        }
        assert_eq!(read("shift", "sub"), ("shift".to_owned(), None));
        assert_eq!(read("soak.log", ""), typed("\"soak.log\"", "string"));
        assert_eq!(read("soak_bench.log", ""), typed("\"soak_bench.log\"", "string"));
        assert_eq!(read("ASRL3::INSTR", ""), typed("\"ASRL3::INSTR\"", "string"));
        assert_eq!(read("shift", ""), typed("\"shift\"", "string"));
        assert_eq!(read("Gear.Low", ""), typed("\"Gear.Low\"", "string"));
        assert_eq!(read("Mode.Fsat", ""), typed("\"Mode.Fsat\"", "string"));
        assert_eq!(read("say \"hi\"", ""), typed("\"say \\\"hi\\\"\"", "string"));
        assert_eq!(read("\"soak.log\"", ""), typed("\"soak.log\"", "string"));
    }

    /// The list opens on the type offered, chosen, first; Enter takes it, another row can still be chosen, and a search
    /// lists the rows as before (notation 2.6, #827).
    #[test]
    fn the_list_opens_on_the_type_of_the_default() {
        let mut add = list(Purpose::Add { default: Some("Verdict.Pass".to_owned()) });
        add.offered = Some("Verdict".to_owned());
        let rows = add.rows();
        assert_eq!(rows.first().map(String::as_str), Some("Verdict"));
        assert_eq!(rows.iter().filter(|row| *row == "Verdict").count(), 1);
        assert_eq!(add.chosen, 0);
        add.offered = Some("f64[mA]".to_owned());
        assert_eq!(add.rows()[..2], ["f64[mA]", "f64"]);
        // The Enter that wrote the field, seen by the frame where the list opens, chooses nothing; the next one does.
        let ctx = egui::Context::default();
        let enter = || egui::RawInput {
            events: vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        let mut closed = None;
        ctx.run_pass(enter(), |ctx| closed = Some(add.show(ctx))).drop_without_applying_deltas();
        assert!(matches!(closed, Some(super::Closed::Open)));
        ctx.run_pass(enter(), |ctx| closed = Some(add.show(ctx))).drop_without_applying_deltas();
        assert!(matches!(closed, Some(super::Closed::Picked("signature.add", ref params)) if params["type"] == "f64[mA]"));
        add.query = "bool".to_owned();
        assert_eq!(add.rows(), ["bool"]);
        assert!(matches!(add.chosen("bool"), super::Closed::Picked("signature.add", params)
            if params == json!({ "file": "main.lcf", "terminal": "input gain", "type": "bool", "default": "Verdict.Pass" })));
    }
}
