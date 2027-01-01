//! The view `Panel` edited (ide.md 3, 4): the `Palette` of the kinds of spec 10, the inspector of an element, and the
//! commands of the gestures of `labcraft_panel`, each a `panel.*` command of commands.md 9.9, or one batch of them.

use craft_keymap::{CommandRef, Keymap};
use egui::RichText;
use kit_i18n::{Said, en, says, text, tf, tl, tn};
use kit_shell::inspector::{self, Field, Page, Section};
use labcraft_editor::Entry;
use labcraft_engine::view::{Published, Shown};
use labcraft_panel::{Dragged, Element, Intent};
use labcraft_types::panel::{Kind, Shows, Takes, kinds};
use serde_json::{Value, json};

use crate::context::{DELETE_KEY, RENAME_KEY, entry, named};
use crate::grid;
use crate::inspect::{PLACEMENT, in_turn, position_field, position_of};
use crate::panels::Asked;
use crate::{keys, table};

/// `Palette` while the view `Panel` has the focus (ide.md 4; decisions of the owner, 2026-12-04 and 2026-12-05): the
/// kinds of spec 10 in two groups, Controls then Indicators, each drawn as it is on the panel at its least size, its name
/// under it, or a list of their names, as the menu … after its title chooses; each dragged onto the panel is an element added there.
pub fn palette(ui: &mut egui::Ui, theme: labcraft_panel::Theme, list: &mut bool) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(tl!("Elements of the panel")).weak());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| grid::views(ui, list));
    });
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        for (title, control) in [(en!("Controls"), true), (en!("Indicators"), false)] {
            egui::CollapsingHeader::new(text(title)).id_salt(title).default_open(true).show(ui, |ui| {
                let taken = kinds().filter(|kind| kind.takes_direction(control));
                if *list {
                    for kind in taken {
                        let response = ui.add(egui::Label::new(RichText::new(kind.name).monospace()).sense(egui::Sense::drag()));
                        dragged_from(ui, response, kind, control);
                    }
                } else {
                    ui.horizontal_wrapped(|ui| {
                        for kind in taken {
                            cell(ui, kind, control, theme);
                        }
                    });
                }
            });
        }
    });
}

/// A kind of the grid: drawn at its least size, its name under it.
fn cell(ui: &mut egui::Ui, kind: &'static Kind, control: bool, theme: labcraft_panel::Theme) {
    let least = kind.least;
    let sample = labcraft_panel::sample(kind.name, control, least);
    let drawing = egui::vec2(least.width as f32, least.height as f32);
    let response = grid::cell(ui, drawing, kind.name, egui::Sense::drag(), |painter, corner| labcraft_panel::draw(painter, corner, &sample, theme));
    dragged_from(ui, response, kind, control);
}

fn dragged_from(ui: &egui::Ui, response: egui::Response, kind: &'static Kind, control: bool) {
    response.dnd_set_drag_payload(Dragged { kind: kind.name, control });
    if response.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    } else if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
    }
    response.on_hover_ui(|ui| {
        ui.label(if control {
            tf!("{kind} as control: drag it onto the panel", kind = kind.name)
        } else {
            tf!("{kind} as indicator: drag it onto the panel", kind = kind.name)
        });
    });
}

/// The word of a direction, as the file and the commands write it.
pub fn direction_word(control: bool) -> &'static str {
    if control { "control" } else { "indicator" }
}

/// The inspector of the elements selected on the panel of `function`: one, its fields; several, how many.
pub fn of_selection(ui: &mut egui::Ui, page: &mut Page<'_>, published: &Published, shown: &Shown, function: &str) -> Vec<Asked> {
    let elements: &[Element] = shown.drawing.as_deref().and_then(|drawing| drawing.panel.as_deref()).unwrap_or_default();
    let selected = &shown.selection.elements;
    let file = published.functions.iter().find(|listed| listed.function == function).map(|listed| listed.file.as_str());
    match (selected.as_slice(), file) {
        ([one], Some(file)) => {
            let Some(element) = elements.iter().find(|element| element.name == *one) else { return Vec::new() };
            // A control that shows an input of the function: its starting value is the default of that input (spec 10), as
            // the session read it with the panel, from the file now, whether the function draws or not (ide.md 3, #611).
            let inputs = shown.drawing.as_deref().map(|drawing| drawing.panel_inputs.as_slice()).unwrap_or_default();
            let input_default = inputs
                .iter()
                .find(|input| input.name == element.name)
                .filter(|_| element.control)
                .map(|input| input.default.clone().unwrap_or_default());
            inspector(ui, page, (element, input_default), elements, file)
        }
        _ => {
            page.show(ui, (&tn!(selected.len(), "{n} element", "{n} elements"), tl!("selection")), &[]);
            Vec::new()
        }
    }
}

/// The inspector of one element (ide.md 3): its name, its kind among those that show its type, its direction, its label and the arguments of its
/// kind, each a field built from the table of the kinds, so that a kind added to the table needs no code here; its place
/// and its size, and whether `layout` fixes it. `input_default`: for a
/// control that shows an input, the default of that input, which its field `default` shows and changes
/// (`signature.set_default`): spec 10 refuses a `default:` there (`LC5012`).
pub fn inspector(
    ui: &mut egui::Ui,
    page: &mut Page<'_>,
    (element, input_default): (&Element, Option<String>),
    elements: &[Element],
    file: &str,
) -> Vec<Asked> {
    let mut fields = vec![Field::text(tl!("Name"), "name", &element.name, "")];
    // The kinds that show its type in its direction (ide.md 3), and its own, even one that does not (`LC5011`): the field
    // says what the file writes.
    let shows = |kind: &Kind| kind.takes_direction(element.control) && element.kinds.iter().any(|name| name == kind.name);
    let shown: Vec<&'static Kind> = kinds().filter(|kind| kind.name == element.kind || shows(kind)).collect();
    let chosen = shown.iter().position(|kind| kind.name == element.kind);
    let names: Vec<&str> = shown.iter().map(|kind| kind.name).collect();
    fields.push(Field::choice(tl!("Kind"), "kind", &names, chosen));
    let directions: Vec<bool> =
        [true, false].into_iter().filter(|control| element.kind().is_none_or(|kind| kind.takes_direction(*control))).collect();
    let words: Vec<&str> = directions.iter().map(|control| if *control { tl!("Control") } else { tl!("Indicator") }).collect();
    let chosen = directions.iter().position(|control| *control == element.control);
    fields.push(Field::choice(tl!("Direction"), "direction", &words, chosen));
    let mut arguments = Vec::new();
    for argument in element.kind().map(|kind| kind.arguments).unwrap_or_default() {
        let written = element.argument(argument.name);
        let key = format!("argument {}", argument.name);
        // An element with no `label:` shows its name (spec 10).
        let hint = if argument.name == "label" { element.name.as_str() } else { argument.default.unwrap_or_default() };
        let field = match (argument.takes, &input_default) {
            // A default cut by the drawing is shown, not edited: the field would write it cut.
            (_, Some(default)) if argument.name == "default" && labcraft_editor::default_is_cut(default) => Field::new(argument.name, default),
            (_, Some(default)) if argument.name == "default" => {
                Field::text(argument.name, "input default", default, tl!("required")).pasting(labcraft_editor::path_as_value)
            }
            (Takes::Word(words), _) => {
                let chosen = written.or(argument.default).and_then(|word| words.iter().position(|w| *w == word));
                Field::choice(argument.name, key, words, chosen)
            }
            (Takes::Integer { .. }, _) => match written.and_then(|written| written.parse::<i64>().ok()).or_else(|| hint.parse().ok()) {
                Some(value) => Field::integer(argument.name, key, value),
                None => Field::text(argument.name, key, written.unwrap_or_default(), hint),
            },
            (Takes::Value | Takes::Text | Takes::Format, _) => {
                let field = Field::text(argument.name, key, written.unwrap_or_default(), hint);
                let text = element.kind().is_some_and(|kind| shows_a_text(argument.takes, kind));
                if text { field.pasting(|text, _| labcraft_editor::path_between_quotes(text)) } else { field }
            }
        };
        arguments.push(field);
    }
    let place = element.place;
    let layout = vec![
        position_field(std::iter::once(element.fixed)),
        Field::integers(tl!("Place"), [("X", "x", place.x), ("Y", "y", place.y)]),
        Field::integers(tl!("Size"), [(tl!("W"), "width", place.size.width), (tl!("H"), "height", place.size.height)]),
    ];
    let mut sections = vec![Section::plain(fields)];
    if !arguments.is_empty() {
        sections.push(Section::titled(en!("Arguments"), arguments));
    }
    sections.push(Section::titled(PLACEMENT, layout));
    let what = if element.control { tl!("control of the panel") } else { tl!("indicator of the panel") };
    // The fields of each element keep their own typed text, as those of a node.
    let answers = ui.push_id(("element", &element.name), |ui| page.show(ui, (&element.name, what), &sections)).inner;
    let answers = in_turn(answers);
    answers.into_iter().filter_map(|answer| asked_of(answer, (element, elements), file, &names, &directions)).collect()
}

/// Whether the field of an argument that takes `takes` shows a text without its quotes: the `default:` of a `kind` that
/// shows a `string` too.
fn shows_a_text(takes: Takes, kind: &Kind) -> bool {
    matches!(takes, Takes::Text | Takes::Format) || (takes == Takes::Value && kind.shows == [Shows::String])
}

/// The command of a field of the inspector of an element.
fn asked_of(
    answer: inspector::Answer,
    (element, elements): (&Element, &[Element]),
    file: &str,
    kinds: &[&str],
    directions: &[bool],
) -> Option<Asked> {
    let command = |id: &str, params: Value| {
        let mut params = with_file(params, file);
        if let Some(object) = params.as_object_mut() {
            object.insert("element".to_owned(), json!(element.name));
        }
        Some(Asked::Command(id.to_owned(), params))
    };
    // A place or a size typed, as the gestures send them: the free elements fixed first, in the same step.
    let gesture = |intent: Intent| command_of(&intent, file, elements).map(|(id, params)| Asked::Command(id, params));
    // A kind, a direction, a place removed: they move the free elements under the element too, which are fixed first
    // (spec 11.5).
    let placing = |id: &str, params: Value, label: &str| {
        let (id, params) = fixing(id, params, label, file, elements);
        Some(Asked::Command(id, params))
    };
    let argument = |name: &str, value: Value| command("panel.set_argument", json!({ "argument": name, "value": value }));
    if let Some(fixed) = position_of(&answer) {
        // Fixed where it is, as a move by nothing fixes it.
        let fix = || gesture(Intent::Move { elements: vec![element.name.clone()], by: (0, 0) });
        if fixed {
            return fix();
        }
        let (id, params) = free(std::slice::from_ref(&element.name), file, elements);
        return Some(Asked::Command(id, params));
    }
    match answer {
        inspector::Answer::Text { key, value } if key == "name" => {
            let name = value.trim();
            (!name.is_empty() && name != element.name).then(|| command("panel.rename", json!({ "name": name }))).flatten()
        }
        // The default of the input that a control shows; an empty field makes the input required (spec 4).
        inspector::Answer::Text { key, value } if key == "input default" => {
            let default = if value.trim().is_empty() { Value::Null } else { json!(value.trim()) };
            let terminal = format!("input {}", element.name);
            Some(Asked::Command("signature.set_default".to_owned(), with_file(json!({ "terminal": terminal, "default": default }), file)))
        }
        inspector::Answer::Choice { key, chosen } if key == "kind" => {
            placing("panel.set_kind", json!({ "element": element.name, "kind": kinds.get(chosen)? }), en!("Change kind"))
        }
        inspector::Answer::Choice { key, chosen } if key == "direction" => {
            let direction = direction_word(*directions.get(chosen)?);
            placing("panel.set_kind", json!({ "element": element.name, "kind": element.kind, "direction": direction }), en!("Change kind"))
        }
        inspector::Answer::Text { key, value } => {
            let name = key.strip_prefix("argument ")?;
            let kind = element.kind()?;
            let takes = kind.argument(name)?.takes;
            let text = shows_a_text(takes, kind);
            let value = match takes {
                _ if value.trim().is_empty() => Value::Null,
                _ if text => json!(quoted(&value)),
                _ => json!(value.trim()),
            };
            argument(name, value)
        }
        inspector::Answer::Integer { key, value } => match key.as_str() {
            "x" => gesture(Intent::Move { elements: vec![element.name.clone()], by: (value.saturating_sub(element.place.x), 0) }),
            "y" => gesture(Intent::Move { elements: vec![element.name.clone()], by: (0, value.saturating_sub(element.place.y)) }),
            "width" => gesture(Intent::Resize { element: element.name.clone(), size: (value, element.place.size.height) }),
            "height" => gesture(Intent::Resize { element: element.name.clone(), size: (element.place.size.width, value) }),
            key => argument(key.strip_prefix("argument ")?, json!(value)),
        },
        inspector::Answer::Choice { key, chosen } => {
            let name = key.strip_prefix("argument ")?;
            let Takes::Word(words) = element.kind()?.argument(name)?.takes else { return None };
            argument(name, json!(words.get(chosen)?))
        }
        inspector::Answer::Pressed { .. } => None,
    }
}

/// A text as the file writes it: between quotes, with its escapes (spec 14.1).
pub fn quoted(text: &str) -> String {
    let mut written = String::with_capacity(text.len() + 2);
    written.push('"');
    for c in text.chars() {
        match c {
            '"' => written.push_str("\\\""),
            '\\' => written.push_str("\\\\"),
            '\n' => written.push_str("\\n"),
            '\t' => written.push_str("\\t"),
            '\r' => written.push_str("\\r"),
            c => written.push(c),
        }
    }
    written.push('"');
    written
}

/// What a gesture of the panel asks of the session: a command, or a batch of them that is one step. A drop, a move, a
/// resize and a delete first fix every free element at its place, on the grid, so that none jumps (spec 11.5; decision
/// of the owner, 2026-12-05). `None` for a selection, which is no edit.
pub fn command_of(intent: &Intent, file: &str, elements: &[Element]) -> Option<(String, Value)> {
    let (id, params, label) = match intent {
        Intent::Move { elements: moving, by } => ("panel.move", json!({ "elements": moving, "by": [by.0, by.1] }), en!("Move elements")),
        Intent::Resize { element, size } => ("panel.resize", json!({ "element": element, "size": [size.0, size.1] }), en!("Resize element")),
        Intent::Drop { kind, control, at } => {
            ("panel.add", json!({ "kind": kind, "direction": direction_word(*control), "at": [at.0, at.1] }), en!("Add element"))
        }
        // A name places nothing.
        Intent::Rename { element, name } => {
            return Some(("panel.rename".to_owned(), with_file(json!({ "element": element, "name": name }), file)));
        }
        Intent::Operate { .. } | Intent::Select(_) | Intent::Say(_) => return None,
    };
    Some(fixing(id, params, label, file, elements))
}

/// The parameters of a command with the file it edits.
fn with_file(mut params: Value, file: &str) -> Value {
    if let Some(object) = params.as_object_mut() {
        object.insert("file".to_owned(), json!(file));
    }
    params
}

/// `panel.delete` of the elements selected, after the free ones are fixed.
pub fn delete(selected: &[String], file: &str, elements: &[Element]) -> (String, Value) {
    fixing("panel.delete", json!({ "elements": selected }), "Delete elements", file, elements)
}

/// `panel.free` of `names`, which are then placed automatically, after the free ones are fixed.
pub fn free(names: &[String], file: &str, elements: &[Element]) -> (String, Value) {
    fixing("panel.free", json!({ "elements": names }), en!("Remove fixed position"), file, elements)
}

/// The terminal of the function that shows in `element` once it is made one, as the commands name it.
pub fn terminal_of(element: &Element) -> String {
    format!("{} {}", if element.control { "input" } else { "output" }, element.name)
}

/// What the status bar says of a terminal made from an element, `written` as the signature writes it.
pub fn said_made(control: bool, written: &str) -> Said {
    if control { says!("Made an input of the function: `{written}`", written) } else { says!("Made an output of the function: `{written}`", written) }
}

/// The `default:` that the item of `element` writes, as a signature takes it: a text between its quotes.
fn default_of(element: &Element) -> Option<String> {
    let written = element.argument("default")?;
    Some(if element.ty.as_deref() == Some("string") { quoted(written) } else { written.to_owned() })
}

/// "Make an input of the function", "Make an output of the function" of an element whose type is known (ide.md 3): one batch, one
/// step, and what the status bar says of it. The `default:` of a control goes to the signature; an output has none (spec 10).
pub fn make(element: &Element, file: &str) -> Option<(String, Value, Said)> {
    let ty = element.ty.as_deref()?;
    let default = default_of(element);
    let mut written = format!("{}: {ty}", element.name);
    let mut add = json!({ "terminal": terminal_of(element), "type": ty });
    let mut commands = Vec::new();
    if let Some(default) = default {
        let remove = json!({ "element": element.name, "argument": "default", "value": null });
        commands.push(json!({ "id": "panel.set_argument", "params": with_file(remove, file) }));
        if let Some(add) = add.as_object_mut().filter(|_| element.control) {
            written = format!("{written} = {default}");
            add.insert("default".to_owned(), json!(default));
        }
    }
    commands.push(json!({ "id": "signature.add", "params": with_file(add, file) }));
    let label = if element.control { en!("Make input") } else { en!("Make output") };
    Some(("commands.batch".to_owned(), json!({ "commands": commands, "label": label }), said_made(element.control, &written)))
}

/// Whether `element` can become a terminal of its function, or why not.
fn can_make(element: &Element) -> Result<(), String> {
    if element.shows {
        return Err(if element.control {
            tf!("The function has the input `{name}` already", name = element.name)
        } else {
            tf!("The function has the output `{name}` already", name = element.name)
        });
    }
    if element.heard {
        return Err(if element.control {
            tf!("An arm of an `events` waits on `{name}`: it cannot wait on an input of the function", name = element.name)
        } else {
            tf!("An arm of an `events` waits on `{name}`: it cannot wait on an output of the function", name = element.name)
        });
    }
    match element.argument("default") {
        Some(_) if element.ty.is_none() => Err(tl!("The type of its default is not known").to_owned()),
        Some(default) if labcraft_editor::default_is_cut(default) => {
            Err(tf!("Its default is too long to move here: move it in the view {view}", view = tl!("Text")))
        }
        _ => Ok(()),
    }
}

/// What an entry of the menu of an element does (ide.md 3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chosen {
    Rename,
    /// "Make an input of the function" of a control, "Make an output of the function" of an indicator.
    Make,
    Free,
    Delete,
    /// "Find every use" of the one element.
    Uses,
}

/// The menu of a right click on an element of the panel, which acts on `names`: the entry chosen.
pub fn menu(ui: &mut egui::Ui, names: &[String], elements: &[Element], keymap: &Keymap) -> Option<Chosen> {
    let mut chosen = None;
    let one = if names.len() == 1 { Ok(()) } else { Err(tl!("One element is renamed at a time").to_owned()) };
    if entry(ui, keys::RENAME, Some(RENAME_KEY), one) {
        chosen = Some(Chosen::Rename);
    }
    let made = elements.iter().find(|element| names.contains(&element.name));
    let make = if made.is_none_or(|element| element.control) { Entry::MakeInput } else { Entry::MakeOutput };
    let can = match made {
        Some(element) if names.len() == 1 => can_make(element),
        _ => Err(tl!("One element is made an input or an output at a time").to_owned()),
    };
    if named(ui, table::entry(make), None, can) {
        chosen = Some(Chosen::Make);
    }
    let fixed = elements.iter().any(|element| element.fixed && names.contains(&element.name));
    let fixed = if fixed { Ok(()) } else { Err(labcraft_editor::not_fixed().to_string()) };
    if named(ui, text(table::REMOVE_THE_POSITION), None, fixed) {
        chosen = Some(Chosen::Free);
    }
    ui.separator();
    if entry(ui, keys::DELETE, Some(DELETE_KEY), Ok(())) {
        chosen = Some(Chosen::Delete);
    }
    ui.separator();
    let one = if names.len() == 1 { Ok(()) } else { Err(tl!("The uses of one element are listed at a time").to_owned()) };
    if entry(ui, keys::USES, keys::key_of(keymap, &CommandRef::new(keys::USES)).as_deref(), one) {
        chosen = Some(Chosen::Uses);
    }
    chosen
}

/// `id` after a `panel.move` by nothing of every free element, which fixes them where they are (commands.md 9.9), in one
/// batch, one step; `id` alone when none is free.
fn fixing(id: &str, params: Value, label: &str, file: &str, elements: &[Element]) -> (String, Value) {
    let params = with_file(params, file);
    let free: Vec<&str> = elements.iter().filter(|element| !element.fixed).map(|element| element.name.as_str()).collect();
    if free.is_empty() {
        return (id.to_owned(), params);
    }
    // One `panel.move` fixes them all: the batch stays far under its 1,000 commands (commands.md 6.7).
    let fix = json!({ "id": "panel.move", "params": with_file(json!({ "elements": free, "by": [0, 0] }), file) });
    ("commands.batch".to_owned(), json!({ "commands": [fix, { "id": id, "params": params }], "label": label }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn element(name: &str, fixed: bool) -> Element {
        Element { name: name.to_owned(), fixed, ..labcraft_panel::sample("numeric", true, labcraft_types::panel::Size { width: 144, height: 48 }) }
    }

    /// A text is written between quotes with the escapes of spec 14.1: `\"`, `\\`, `\n`, `\t`, `\r`.
    #[test]
    fn a_text_is_quoted_with_its_escapes() {
        assert_eq!(quoted("Voltage"), "\"Voltage\"");
        assert_eq!(quoted("a \"b\" \\ c\nd\te\r"), "\"a \\\"b\\\" \\\\ c\\nd\\te\\r\"");
    }

    /// A move fixes the free elements first, in one batch, and a rename fixes nothing (spec 11.5, commands.md 9.9): worked
    /// out by hand from the decision of the owner of 2026-12-05.
    #[test]
    fn a_move_fixes_the_free_elements_in_the_same_step() {
        let elements = [element("a", false), element("b", true), element("c", false)];
        let moved = Intent::Move { elements: vec!["b".to_owned()], by: (8, 0) };
        let (id, params) = command_of(&moved, "m.lcf", &elements).unwrap_or_default();
        assert_eq!(id, "commands.batch");
        assert_eq!(
            params,
            json!({ "commands": [
                { "id": "panel.move", "params": { "file": "m.lcf", "elements": ["a", "c"], "by": [0, 0] } },
                { "id": "panel.move", "params": { "file": "m.lcf", "elements": ["b"], "by": [8, 0] } },
            ], "label": "Move elements" })
        );
        let renamed = Intent::Rename { element: "a".to_owned(), name: "volts".to_owned() };
        assert_eq!(
            command_of(&renamed, "m.lcf", &elements),
            Some(("panel.rename".to_owned(), json!({ "file": "m.lcf", "element": "a", "name": "volts" })))
        );
        let all_fixed = [element("b", true)];
        assert_eq!(command_of(&moved, "m.lcf", &all_fixed).map(|(id, _)| id), Some("panel.move".to_owned()));
    }

    /// The terminal made from an element, worked out by hand from spec 10 and commands.md 6.7: a text takes its quotes back, the
    /// `default:` of an indicator goes, since an output has none, and an element with no type gives nothing yet.
    #[test]
    fn an_element_becomes_the_terminal_that_it_shows() {
        let of = |control: bool, ty: Option<&str>, default: Option<&str>| {
            let arguments = default.map(|default| ("default".to_owned(), default.to_owned())).into_iter().collect();
            let made = make(&Element { control, ty: ty.map(Into::into), arguments, ..element("e", false) }, "m.lcf");
            made.map(|(id, params, said)| (id, params, said.english()))
        };
        let remove = json!({ "id": "panel.set_argument", "params": { "file": "m.lcf", "element": "e", "argument": "default", "value": null } });
        let batch = |commands: Value, label: &str, said: &str| {
            Some(("commands.batch".to_owned(), json!({ "commands": commands, "label": label }), said.to_owned()))
        };
        let add = |add: Value| json!({ "id": "signature.add", "params": add });
        let input = json!({ "file": "m.lcf", "terminal": "input e", "type": "string", "default": "\"a \\\"b\\\"\"" });
        let said = "Made an input of the function: `e: string = \"a \\\"b\\\"\"`";
        assert_eq!(of(true, Some("string"), Some("a \"b\"")), batch(json!([remove, add(input)]), "Make input", said));
        let required = json!({ "file": "m.lcf", "terminal": "input e", "type": "bool" });
        assert_eq!(of(true, Some("bool"), None), batch(json!([add(required)]), "Make input", "Made an input of the function: `e: bool`"));
        let output = json!({ "file": "m.lcf", "terminal": "output e", "type": "f64[V]" });
        assert_eq!(
            of(false, Some("f64[V]"), Some("0 V")),
            batch(json!([remove, add(output)]), "Make output", "Made an output of the function: `e: f64[V]`")
        );
        assert_eq!(of(true, None, None), None);
    }

    /// The field `default` of a control that shows an input changes the default of the input (spec 10, `LC5012`).
    #[test]
    fn the_default_of_a_control_of_an_input_is_that_of_the_input() {
        let elements = [element("gain", true)];
        let typed = inspector::Answer::Text { key: "input default".to_owned(), value: " 2 V ".to_owned() };
        let params = json!({ "file": "m.lcf", "terminal": "input gain", "default": "2 V" });
        assert_eq!(asked_of(typed, (&elements[0], &elements), "m.lcf", &[], &[]), Some(Asked::Command("signature.set_default".to_owned(), params)));
    }

    /// "Remove the fixed position" and a change of kind fix the other free elements first, in one batch (spec 11.5):
    /// worked out by hand.
    #[test]
    fn a_place_removed_or_a_kind_changed_fixes_the_free_elements_first() {
        let elements = [element("a", false), element("b", true)];
        let free = asked_of(inspector::Answer::Choice { key: "position".to_owned(), chosen: 0 }, (&elements[1], &elements), "m.lcf", &[], &[]);
        let fix = json!({ "id": "panel.move", "params": { "file": "m.lcf", "elements": ["a"], "by": [0, 0] } });
        assert_eq!(
            free,
            Some(Asked::Command(
                "commands.batch".to_owned(),
                json!({ "commands": [fix, { "id": "panel.free", "params": { "file": "m.lcf", "elements": ["b"] } }], "label": "Remove fixed position" })
            ))
        );
        let kind = asked_of(inspector::Answer::Choice { key: "kind".to_owned(), chosen: 0 }, (&elements[1], &elements), "m.lcf", &["text_box"], &[]);
        let set = json!({ "id": "panel.set_kind", "params": { "file": "m.lcf", "element": "b", "kind": "text_box" } });
        assert_eq!(kind, Some(Asked::Command("commands.batch".to_owned(), json!({ "commands": [fix, set], "label": "Change kind" }))));
    }
}
