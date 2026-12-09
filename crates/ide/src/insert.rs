//! Quick insertion (notation 2.6): the list opened where the work is, one catalog with the panel `Palette`, and the
//! commands that a choice makes, one step of undo. The node and its wire come in one `commands.batch`, the wire naming
//! the node by `$0` (commands.md 6.7; decision of the owner, 2026-11-17).

use egui::RichText;
use labcraft_editor::insertion::{Catalog, Entry, EntryKind, Row};
use labcraft_editor::{Quick, STRUCTURES, Seen, Source};
use serde_json::{Map, Value, json};

/// The list of quick insertion, open on a function.
pub struct QuickList {
    pub function: String,
    pub file: String,
    pub quick: Quick,
    pub query: String,
    /// The row chosen with the arrows.
    pub chosen: usize,
    /// The canvas that had the keyboard, which gets it back when the list closes.
    pub canvas: Option<egui::Id>,
    /// The values that the frame under the list sees, for a structure that needs one (notation 2.6).
    pub seen: Vec<Seen>,
    focused: bool,
}

/// What a row inserts.
#[derive(Clone, Debug, PartialEq)]
pub enum Picked {
    /// A constant: typed text that reads as one, or a variant without values (`constant.add`).
    Constant(String),
    Entry(Entry),
    /// An empty structure (`structure.surround` with no nodes): `match`, `handle`, `for`, `loop` or `events`.
    Structure(&'static str),
}

/// What the list says after a frame.
pub enum Closed {
    Open,
    Cancelled,
    Picked(Picked),
}

/// The rows the list shows at most *(proposed)*: the search narrows them.
const SHOWN: usize = 200;

impl QuickList {
    pub fn new(function: String, file: String, quick: Quick, canvas: Option<egui::Id>, seen: Vec<Seen>) -> QuickList {
        QuickList { function, file, quick, query: String::new(), chosen: 0, canvas, seen, focused: false }
    }

    /// The structures that the search names, after the other rows: on the empty canvas only (notation 2.6).
    fn structures(&self) -> Vec<&'static str> {
        let query = self.query.trim();
        match self.quick.source {
            Source::Nothing => STRUCTURES.into_iter().filter(|kind| kind.starts_with(query)).collect(),
            _ => Vec::new(),
        }
    }

    /// The rows for the search, in their order: for a wire to go into, only what goes into it.
    pub fn rows(&self, catalog: &Catalog, recent: &[String]) -> Vec<Row> {
        match &self.quick.source {
            Source::Nothing => catalog.rows(&self.query, None, recent),
            Source::Terminal { wanted, .. } | Source::Node { wanted, .. } => catalog.rows(&self.query, Some(wanted), recent),
            Source::Wire { wanted, .. } => catalog
                .rows(&self.query, None, recent)
                .into_iter()
                .filter(|row| match row {
                    Row::Entry(index) => catalog.entries.get(*index).is_some_and(|entry| catalog.goes_into(entry, wanted)),
                    Row::Typed(_) => false,
                })
                .collect(),
        }
    }

    /// Draws the list where quick insertion opened: a search field, then the rows, each with its signature and its
    /// library. The arrows move in the list, Enter inserts, Escape or a click elsewhere closes it.
    pub fn show(&mut self, ctx: &egui::Context, catalog: &Catalog, recent: &[String]) -> Closed {
        let mut rows = self.rows(catalog, recent);
        rows.truncate(SHOWN);
        let structures = self.structures();
        let (down, up, enter, escape) = ctx.input_mut(|input| {
            (
                input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                input.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
                input.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
            )
        });
        if escape {
            return Closed::Cancelled;
        }
        let count = rows.len() + structures.len();
        if down && count > 0 {
            self.chosen = (self.chosen + 1) % count;
        }
        if up && count > 0 {
            self.chosen = self.chosen.checked_sub(1).unwrap_or(count - 1);
        }
        self.chosen = self.chosen.min(count.saturating_sub(1));
        let mut clicked = None;
        let area = egui::Area::new(egui::Id::unique("labcraft-quick-insertion")).order(egui::Order::Foreground).fixed_pos(self.quick.screen).show(
            ctx,
            |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(380.0);
                    let before = self.query.clone();
                    let field = ui.add(egui::TextEdit::singleline(&mut self.query).hint_text(hint(&self.quick.source)).desired_width(f32::INFINITY));
                    if !self.focused {
                        field.request_focus();
                        self.focused = true;
                    }
                    if self.query != before {
                        self.chosen = 0;
                    }
                    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                        if rows.is_empty() && structures.is_empty() {
                            ui.label(RichText::new(nothing(&self.quick.source)).weak());
                        }
                        for (at, row) in rows.iter().take(SHOWN).enumerate() {
                            let (title, detail) = match row {
                                Row::Typed(text) => (format!("constant {text}"), String::new()),
                                Row::Entry(index) => match catalog.entries.get(*index) {
                                    Some(entry) => (entry.call.clone(), entry.signature.clone()),
                                    None => continue,
                                },
                            };
                            let response = ui.selectable_label(at == self.chosen, RichText::new(title).monospace());
                            let response = if detail.is_empty() { response } else { response.on_hover_text(&detail) };
                            if at == self.chosen && (down || up) {
                                response.scroll_to_me(None);
                            }
                            if response.clicked() {
                                clicked = Some(at);
                            }
                        }
                        for (rank, kind) in structures.iter().enumerate() {
                            let at = rows.len() + rank;
                            let response = ui.selectable_label(at == self.chosen, RichText::new(*kind).monospace());
                            let response = response.on_hover_text(format!("an empty `{kind}`"));
                            if at == self.chosen && (down || up) {
                                response.scroll_to_me(None);
                            }
                            if response.clicked() {
                                clicked = Some(at);
                            }
                        }
                    });
                });
            },
        );
        let picked = clicked.or(enter.then_some(self.chosen));
        if let Some(kind) = picked.and_then(|at| at.checked_sub(rows.len())).and_then(|rank| structures.get(rank)) {
            return Closed::Picked(Picked::Structure(kind));
        }
        if let Some(row) = picked.and_then(|at| rows.get(at)) {
            return match row {
                Row::Typed(text) => Closed::Picked(Picked::Constant(text.clone())),
                Row::Entry(index) => match catalog.entries.get(*index) {
                    Some(entry) if entry.kind == EntryKind::Constant => Closed::Picked(Picked::Constant(entry.call.clone())),
                    Some(entry) => Closed::Picked(Picked::Entry(entry.clone())),
                    None => Closed::Cancelled,
                },
            };
        }
        let clicked_elsewhere = ctx.input(|input| input.pointer.any_click().then(|| input.pointer.interact_pos()).flatten());
        if clicked_elsewhere.is_some_and(|at| !area.response.rect.contains(at)) {
            return Closed::Cancelled;
        }
        Closed::Open
    }
}

/// What the list says when nothing is in it.
fn nothing(source: &Source) -> &'static str {
    match source {
        Source::Nothing => "Nothing matches",
        Source::Terminal { wanted, .. } if !wanted.from_output => "Nothing here gives this input its value",
        Source::Terminal { .. } | Source::Node { .. } => "Nothing here takes this value",
        Source::Wire { .. } => "Nothing here goes into this wire",
    }
}

/// What the search field says while it is empty.
fn hint(source: &Source) -> &'static str {
    match source {
        Source::Nothing => "A function, a type or a value: 240 V",
        Source::Terminal { wanted, .. } if !wanted.from_output => "What gives this input its value",
        Source::Terminal { .. } | Source::Node { .. } => "What takes this value",
        Source::Wire { .. } => "What goes into this wire",
    }
}

/// The command that a choice makes, `(id, params)`: one `node.add` or `constant.add`, or a `commands.batch` of it and
/// its wire, one step (notation 2.6).
pub fn command(file: &str, quick: &Quick, picked: &Picked, catalog: &Catalog) -> (String, Value) {
    let mut add = Map::new();
    add.insert("file".to_owned(), json!(file));
    let (id, entry) = match picked {
        Picked::Structure(kind) => {
            let around = crate::values::Around::Empty { at: quick.at.unwrap_or_default(), within: quick.within.clone() };
            return ("structure.surround".to_owned(), crate::values::command(file, kind, &around, None));
        }
        Picked::Constant(value) => {
            add.insert("value".to_owned(), json!(value));
            ("constant.add", None)
        }
        Picked::Entry(entry) => {
            add.insert("call".to_owned(), json!(entry.call));
            ("node.add", Some(entry))
        }
    };
    if let Some((x, y)) = quick.at {
        add.insert("at".to_owned(), json!([x, y]));
    }
    // In the frame under the point: an arm or a loop body (commands.md 6.7). A node into a wire goes in the frame of the
    // wire.
    if !matches!(quick.source, Source::Wire { .. })
        && let Some(inside) = &quick.within.inside
    {
        add.insert("inside".to_owned(), json!(inside));
        if let Some(arm) = &quick.within.arm {
            add.insert("arm".to_owned(), json!(arm));
        }
    }
    let wire = match (&quick.source, entry) {
        (Source::Wire { name, .. }, Some(_)) => {
            add.insert("into".to_owned(), json!(name));
            None
        }
        (Source::Terminal { name, wanted, .. } | Source::Node { name, wanted }, Some(entry)) if wanted.from_output => {
            catalog.fits(entry, wanted).map(|at| json!({ "file": file, "from": name, "to": input_of(entry, at) }))
        }
        (Source::Terminal { name, arm, wanted, replace }, Some(entry)) => catalog
            .fits(entry, wanted)
            .map(|at| with_arm(json!({ "file": file, "from": output_of(entry, at), "to": name, "replace": replace }), arm.as_deref())),
        // A constant drawn back from an input.
        (Source::Terminal { name, arm, wanted, replace }, None) if !wanted.from_output => {
            Some(with_arm(json!({ "file": file, "from": "$0", "to": name, "replace": replace }), arm.as_deref()))
        }
        _ => None,
    };
    match wire {
        None => (id.to_owned(), Value::Object(add)),
        Some(wire) => {
            let commands = json!([{ "id": id, "params": Value::Object(add) }, { "id": "wire.connect", "params": wire }]);
            ("commands.batch".to_owned(), json!({ "commands": commands, "label": "Insert Node" }))
        }
    }
}

/// The calls whose type quick insertion and a drop from the `Palette` ask for next, in the list of types of "Type…"
/// (notation 2.6, 0.7.0): a queue and a notifier have no value to take it from.
pub const TYPED_AT_DROP: [&str; 2] = ["queue.new", "notifier.new"];

/// An insertion that waits for the type of its call (notation 2.6): the command it sends, with the call as it is, which
/// [`Untyped::typed`] gives its types.
pub struct Untyped {
    pub function: String,
    pub id: String,
    pub params: Value,
    pub call: String,
}

impl Untyped {
    /// The command with the call given `types` (`queue.new<f64[A]>`); none leaves it as it is, which `check` reports
    /// (`LC3019`) until "Type…" gives one. The call is that of `node.add`, alone or first in its `commands.batch`.
    pub fn typed(mut self, types: &[String]) -> (String, Value) {
        if !types.is_empty() {
            let call = format!("{}<{}>", self.call, types.join(", "));
            let add = match self.params.get_mut("commands") {
                Some(commands) => commands.get_mut(0).and_then(|first| first.get_mut("params")),
                None => Some(&mut self.params),
            };
            if let Some(object) = add.and_then(Value::as_object_mut) {
                object.insert("call".to_owned(), json!(call));
            }
        }
        (self.id, self.params)
    }
}

/// The parameters with `arm`, the arm of a `yield`, when there is one: a parameter is never `null`.
pub(crate) fn with_arm(mut params: Value, arm: Option<&str>) -> Value {
    if let (Some(arm), Some(object)) = (arm, params.as_object_mut()) {
        object.insert("arm".to_owned(), json!(arm));
    }
    params
}

/// The parameters with `inside` and `arm`, the frame of `within`, for what goes into a structure.
pub(crate) fn within(mut params: Value, within: &labcraft_editor::InFrame) -> Value {
    if let (Some(inside), Some(object)) = (&within.inside, params.as_object_mut()) {
        object.insert("inside".to_owned(), json!(inside));
        if let Some(arm) = &within.arm {
            object.insert("arm".to_owned(), json!(arm));
        }
    }
    params
}

/// The input `at` of the new node, as `wire.connect` names it through `$0`: `$0.a`, or for a value of a variant, which
/// has no name, `$0` when it is alone and `$0.1` otherwise.
fn input_of(entry: &Entry, at: usize) -> String {
    match entry.inputs.get(at) {
        Some(input) if !input.name.is_empty() => format!("$0.{}", input.name),
        _ if entry.inputs.iter().filter(|input| input.name.is_empty()).count() == 1 => "$0".to_owned(),
        _ => format!("$0.{at}"),
    }
}

/// The output `at` of the new node: its first output is the node itself, the others `$0.err`.
fn output_of(entry: &Entry, at: usize) -> String {
    match entry.outputs.get(at) {
        Some(output) if at > 0 => format!("$0.{}", output.name),
        _ => "$0".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::Untyped;

    /// By hand, from notation 2.6 and commands.md 6.7: the type chosen goes into the call of `node.add`, alone or first in
    /// its `commands.batch`, as the text writes it (`queue.new<f64[A]>`); none leaves the call as it was.
    #[test]
    fn the_type_chosen_goes_into_the_call() {
        let alone = Untyped {
            function: "main".to_owned(),
            id: "node.add".to_owned(),
            params: json!({ "file": "main.lcf", "call": "queue.new", "at": [16, 24] }),
            call: "queue.new".to_owned(),
        };
        assert_eq!(
            alone.typed(&["f64[A]".to_owned()]),
            ("node.add".to_owned(), json!({ "file": "main.lcf", "call": "queue.new<f64[A]>", "at": [16, 24] }))
        );
        let wired = json!({ "commands": [
            { "id": "node.add", "params": { "file": "main.lcf", "call": "notifier.new" } },
            { "id": "wire.connect", "params": { "file": "main.lcf", "from": "stop", "to": "$0.initial" } },
        ], "label": "Insert Node" });
        let batch = Untyped { function: "main".to_owned(), id: "commands.batch".to_owned(), params: wired.clone(), call: "notifier.new".to_owned() };
        let (id, params) = batch.typed(&["bool".to_owned()]);
        assert_eq!(id, "commands.batch");
        assert_eq!(params.pointer("/commands/0/params/call"), Some(&json!("notifier.new<bool>")));
        assert_eq!(params.pointer("/commands/1"), wired.pointer("/commands/1"));
        let none = Untyped { function: "main".to_owned(), id: "commands.batch".to_owned(), params: wired.clone(), call: "notifier.new".to_owned() };
        assert_eq!(none.typed(&[]), ("commands.batch".to_owned(), wired));
    }
}
