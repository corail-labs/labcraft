//! The help under the `Inspector` (ide.md 4): it explains what is selected, and changes nothing. The panel itself, its line, its
//! header, its scroll and its keyboard, is `kit_shell::foot`; here is what it says of each subject.
//!
//! What it says of a function is what `functions.list` gives, and its block what `functions.block` draws: the window has the first
//! already, and never waits for the second (architecture 12.7).

use craft_keymap::{CommandRef, Keymap};
use egui::{Frame, RichText, Sense};
use kit_shell::theme::{RADIUS, Tokens};
use kit_shell::{key, prose};
use labcraft_diagram::{Drawing, Holds};
use labcraft_editor::NamedCall;
use labcraft_engine::view::window::tab_of;
use labcraft_engine::view::{Published, Shown, ViewKind};
use labcraft_types::listing::{Slot, SlotFit};

use crate::panels::{Asked, Callable, Callables, call_of};
use crate::{catalog, keys, table};

/// The name of the panel, in its header.
pub(crate) const TITLE: &str = "Help";

/// The panel of the window of the project, or of the detached one of a function.
pub(crate) fn panel_id(detached: Option<&str>) -> egui::Id {
    egui::Id::unique(("ide-help", detached))
}

/// What the help speaks of.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Subject<'a> {
    /// A node that calls this function, or gives a value of this type.
    Node(&'a Callable),
    /// A call to a function that nothing declares, by its name.
    Unknown(&'a str),
    /// A diagram with nothing selected; `edits`: whether the function is one that the user can change.
    Diagram { edits: bool },
    /// No function is shown.
    Nothing,
    /// What the help says nothing of its own about.
    Other,
}

impl<'a> Subject<'a> {
    /// What the window `shown` has selected.
    pub fn of(published: &Published, shown: &'a Shown, callables: &'a Callables) -> Subject<'a> {
        let Some(function) = shown.function.as_deref() else { return Subject::Nothing };
        let selection = &shown.selection;
        let of_function = selection.function == function;
        if !of_function || (selection.is_empty() && selection.elements.is_empty()) {
            let tab = tab_of(published, function);
            let drawn = tab.view == ViewKind::Diagram || tab.split == Some(ViewKind::Diagram);
            return if drawn { Subject::Diagram { edits: !published.is_shipped(function) } } else { Subject::Other };
        }
        let ([node], true, true) = (selection.nodes.as_slice(), selection.wires.is_empty(), selection.terminals.is_empty()) else {
            return Subject::Other;
        };
        let Some((_, placed, title)) = shown.drawing.as_deref().and_then(|drawing| crate::inspect::node_of(drawing, node)) else {
            return Subject::Other;
        };
        let shipped = published.is_shipped(function);
        // A variant is of its type: `Mode.Every` of `Mode`.
        let of_variant = || callables.called(placed, title.rsplit_once('.').filter(|_| !placed.calls)?.0, shipped);
        match callables.called(placed, title, shipped).or_else(of_variant) {
            Some(callable) => Subject::Node(callable),
            // The call names nothing, when the list has come and nothing is left out of it.
            None if placed.calls && callables.is_whole() => Subject::Unknown(title),
            None => Subject::Other,
        }
    }

    /// What it is, after the title of the panel.
    pub fn about(&self) -> String {
        match self {
            Subject::Node(callable) => call_of(callable),
            Subject::Unknown(name) => (*name).to_owned(),
            Subject::Diagram { .. } => "Diagram".to_owned(),
            Subject::Nothing | Subject::Other => String::new(),
        }
    }
}

/// What the help is drawn with.
pub(crate) struct Given<'a> {
    /// The drawing of the block of the function: none until it comes, and none in it when there is none to come.
    pub block: Option<Option<&'a Drawing>>,
    pub keymap: &'a Keymap,
    pub theme: labcraft_editor::Theme,
}

/// Draws what the help says of `subject`; the page to open, when its link was clicked.
pub(crate) fn show(ui: &mut egui::Ui, subject: &Subject<'_>, given: &Given<'_>) -> Option<Asked> {
    let tokens = Tokens::of(ui.ctx());
    ui.spacing_mut().item_spacing.y = 4.0;
    match subject {
        Subject::Node(callable) => return of_callable(ui, callable, given),
        Subject::Unknown(_) => {
            prose::show(
                ui,
                "No function of this name is found: it is gone, its library is not in the `use` lines of the file, or its own file does not read. `Problems` says which.",
                tokens.text,
            );
        }
        Subject::Diagram { edits } => {
            prose::show(ui, "Nothing is selected: the `Inspector` shows the function itself.", tokens.text);
            if *edits {
                let add = CommandRef::new(keys::QUICK_INSERT);
                ui.add_space(4.0);
                match keys::key_of(given.keymap, &add) {
                    Some(space) => key::show(ui, &space),
                    None => gesture(ui, table::name(keys::QUICK_INSERT)),
                }
                prose::show(ui, "Adds a node: type a few letters of its name.", tokens.text_weak);
                gesture(ui, "Drag from a terminal");
                prose::show(ui, "Draws a wire to another terminal.", tokens.text_weak);
            }
            gesture(ui, "Click a node, a wire or a terminal");
            prose::show(ui, "Its settings show above, its help here.", tokens.text_weak);
            let page = catalog::help_page(keys::HELP_PROGRAM)?;
            return link(ui, page.address(crate::VERSION));
        }
        Subject::Nothing => {
            prose::show(ui, "No function is shown: click one in `Project` to open it.", tokens.text);
        }
        Subject::Other => {
            prose::show(ui, "The `Inspector` shows what is selected, and changes it.", tokens.text);
        }
    }
    None
}

/// What the user does, before what it gives.
fn gesture(ui: &mut egui::Ui, what: &str) {
    ui.add_space(4.0);
    ui.label(RichText::new(what).strong());
}

/// The help of a function, or of a type that a node gives: its block, its documentation, its inputs and its outputs.
fn of_callable(ui: &mut egui::Ui, callable: &Callable, given: &Given<'_>) -> Option<Asked> {
    let tokens = Tokens::of(ui.ctx());
    let function = callable.kind == "function";
    let call = call_of(callable);
    let drawing = given.block;
    if function {
        block(ui, &call, drawing, given.theme);
    }
    match callable.doc.as_deref().filter(|doc| !doc.trim().is_empty()) {
        Some(doc) => {
            prose::show(ui, doc, tokens.text);
        }
        None if callable.doc_left_out => {
            prose::show(ui, "Its documentation is too long to show here: open its file.", tokens.text_weak);
        }
        // A primitive has none that `functions.list` gives, and nobody can write it here.
        None if callable.shipped() => {}
        None => {
            prose::show(ui, "It has no documentation yet.", tokens.text_weak);
        }
    }
    // The drawing has the default of each input; without one, the list says only that there is one.
    let default = |slot: &Slot| match drawing {
        Some(Some(drawing)) => {
            let port = drawing.ports.iter().find(|port| port.input && !port.order && port.caption == slot.name)?;
            match &port.holds {
                Holds::Default(default) => Some(format!(" = {default}")),
                _ => None,
            }
        }
        Some(None) if !slot.required && !slot.variadic => Some(", optional".to_owned()),
        _ => None,
    };
    let typed = &callable.typed;
    for (title, slots) in [("Inputs", &typed.inputs), ("Outputs", &typed.outputs), ("Fields", &typed.fields)] {
        if slots.is_empty() {
            continue;
        }
        part(ui, title);
        for slot in slots {
            terminal(ui, slot, if title == "Inputs" { default(slot) } else { None }, &tokens);
        }
    }
    if !typed.variants.is_empty() {
        part(ui, "Variants");
        for variant in &typed.variants {
            let values: Vec<&str> = variant.values.iter().map(|value| value.ty.as_str()).collect();
            let values = if values.is_empty() { String::new() } else { format!("({})", values.join(", ")) };
            ui.label(RichText::new(format!("{}{values}", variant.name)).monospace());
        }
    }
    if let Some(is) = &typed.is {
        part(ui, "Another name of");
        ui.label(RichText::new(&is.ty).monospace());
    }
    if typed.truncated {
        prose::show(ui, "The rest is left out: its file has them all.", tokens.text_weak);
    }
    link(ui, page_of(callable)?)
}

/// The title of a part of the help.
fn part(ui: &mut egui::Ui, title: &str) {
    ui.add_space(6.0);
    ui.label(RichText::new(title).strong());
}

/// An input, an output or a field: its name, its type and its default, then its description. The type of a variable of the signature has its
/// bound, `A: Number`, which only the signature says otherwise.
fn terminal(ui: &mut egui::Ui, slot: &Slot, default: Option<String>, tokens: &Tokens) {
    let mut ty = match &slot.fit {
        Some(SlotFit::Variable { bound: Some(bound), .. }) => format!("{}: {bound}", slot.ty),
        _ => slot.ty.clone(),
    };
    if slot.variadic {
        ty.push_str("...");
    }
    if let Some(default) = default {
        ty.push_str(&default);
    }
    ui.add_space(2.0);
    // A line as high as its text, so that the description is beside what it describes.
    ui.spacing_mut().interact_size.y = 0.0;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.label(RichText::new(&slot.name).monospace());
        ui.label(RichText::new(ty).monospace().color(tokens.text_weak));
    });
    if !slot.doc.is_empty() {
        prose::show(ui, &slot.doc, tokens.text_weak);
    }
}

/// The block of `call` with a wire and a name at each terminal, on the ground of the canvas; the room of a small one until its drawing
/// comes, and nothing for a call that gives no block.
fn block(ui: &mut egui::Ui, call: &str, drawing: Option<Option<&Drawing>>, theme: labcraft_editor::Theme) {
    if drawing == Some(None) {
        return;
    }
    let tokens = Tokens::of(ui.ctx());
    let stroke = egui::Stroke::new(1.0, tokens.border);
    Frame::new().fill(theme.color("canvas.fill")).stroke(stroke).corner_radius(RADIUS).inner_margin(egui::Margin::symmetric(4, 8)).show(ui, |ui| {
        let width = ui.available_width();
        let named = drawing.flatten().and_then(|drawing| NamedCall::new(ui.ctx(), theme, drawing, width));
        let size = named.as_ref().map_or(egui::vec2(width, 64.0), NamedCall::size);
        let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
        let what = if named.is_some() { format!("The block of {call}") } else { format!("The block of {call} is coming") };
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, &what));
        if let Some(named) = named.filter(|_| ui.is_rect_visible(rect)) {
            named.paint(ui.painter(), theme, rect.min);
        }
    });
    ui.add_space(2.0);
}

/// The link to the page on the same subject, at the end of a help.
fn link(ui: &mut egui::Ui, address: String) -> Option<Asked> {
    ui.add_space(6.0);
    prose::link(ui, "Read more on GitHub", &address).then_some(Asked::Link(address))
}

/// The pages of the shipped libraries: each its own, or the section of the spec that gives its signatures.
const PAGES: &[(&str, &str)] = &[
    ("core", "docs/language-spec-v0.md#a1-core"),
    ("array", "docs/language-spec-v0.md#a2-array-string-time-errors-ui-bytes"),
    ("string", "docs/language-spec-v0.md#a2-array-string-time-errors-ui-bytes"),
    ("time", "docs/language-spec-v0.md#a2-array-string-time-errors-ui-bytes"),
    ("errors", "docs/language-spec-v0.md#a2-array-string-time-errors-ui-bytes"),
    ("ui", "docs/language-spec-v0.md#a2-array-string-time-errors-ui-bytes"),
    ("bytes", "docs/language-spec-v0.md#a2-array-string-time-errors-ui-bytes"),
    ("scpi", "docs/language-spec-v0.md#a3-visa-and-scpi"),
    ("queue", "docs/language-spec-v0.md#a5-queue-and-notifier"),
    ("notifier", "docs/language-spec-v0.md#a5-queue-and-notifier"),
    ("console", "libs/console/README.md"),
    ("file", "libs/file/README.md"),
    ("net", "libs/net/README.md"),
    ("serial", "libs/serial/README.md"),
    ("visa", "libs/visa/README.md"),
];

/// The page on a function of a shipped library: none for one of the project.
fn page_of(callable: &Callable) -> Option<String> {
    let (_, page) = PAGES.iter().find(|(library, _)| *library == callable.library && callable.shipped())?;
    Some(catalog::page(crate::VERSION, page))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The anchor that GitHub gives a heading: its letters in lower case, its spaces as `-`, and no other sign.
    fn anchor(heading: &str) -> String {
        let kept = heading.trim_start_matches('#').trim().chars().filter(|c| c.is_alphanumeric() || " -_".contains(*c));
        kept.collect::<String>().to_lowercase().replace(' ', "-")
    }

    /// Each page is a file of the repository, and each anchor one of its headings, which names the library.
    #[test]
    fn each_shipped_library_has_a_page_that_exists() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for (library, page) in PAGES {
            let (file, wanted) = page.split_once('#').map_or((*page, None), |(file, anchor)| (file, Some(anchor)));
            let text = std::fs::read_to_string(root.join(file)).unwrap_or_else(|error| panic!("{file}: {error}"));
            if let Some(wanted) = wanted {
                let heading = text.lines().find(|line| line.starts_with('#') && anchor(line) == wanted);
                assert!(heading.is_some_and(|heading| heading.contains(&format!("`{library}`"))), "{library}: {page}");
            }
        }
        for entry in std::fs::read_dir(root.join("libs")).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if path.join("labcraft.toml").exists() {
                assert!(PAGES.iter().any(|(library, _)| *library == name), "`{name}` has no page in `PAGES`");
            }
        }
    }
}
