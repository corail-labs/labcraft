//! The context menus of the canvas (notation 2.6, "The context menus"): what a right click is on, which is what a click
//! would take, and the menu it opens, built as data from the drawing, then drawn. Every menu has the same order: the
//! entries of the thing, the common group, "Go to definition", "Find every use" and "Help". The names and the keys of the entries are the host's
//! ([`Words`]); why one is greyed is said here.

use std::collections::{BTreeSet, HashMap, HashSet};

use egui::{Pos2, Response, Ui};
use kit_i18n::{Said, says, text};
use labcraft_diagram::{Detail, Drawing, FieldOf, Holds, Placed, Port, StructureKind, TabKind};
use labcraft_types::WireName;

use crate::fields::FieldKind;
use crate::insertion::Wanted;
use crate::lit::Clicked;
use crate::open::OpenEnd;
use crate::parts::PartsMenu;
use crate::select::Hit;
use crate::{
    Canvas, Frame, Helped, Input, Intent, OfNode, Quick, Selection, Shown, Source, Wiring, fields, lifting, naming, open, paths, select, signature,
    values, wiring,
};

/// More branches than this on a trunk go in a submenu, "Remove a branch ▸".
const FLAT_BRANCHES: usize = 5;

fn only_nodes() -> Said {
    says!("Only nodes are cut, copied and duplicated")
}
fn nothing_selected() -> Said {
    says!("Nothing is selected")
}
pub fn not_fixed() -> Said {
    says!("Nothing here is fixed: the automatic placement already places it")
}
fn automatic_route() -> Said {
    says!("Its route is automatic already")
}
fn automatic_size() -> Said {
    says!("Its size is automatic already")
}
fn automatic_place() -> Said {
    says!("Its place is automatic already")
}
fn keeps_the_notch() -> Said {
    says!("Nothing inside reads it: its entry of `layout` is what keeps it")
}
fn no_default() -> Said {
    says!("It has no default: a call has to give it already")
}
fn no_types() -> Said {
    says!("It writes no type")
}
fn no_command_names_node() -> Said {
    says!("No command names this node: its line does not read")
}
fn one_frame_copied() -> Said {
    says!("The nodes cut, copied or duplicated are in one frame")
}
fn one_frame() -> Said {
    says!("The nodes of a function are in one frame")
}
fn one_frame_around() -> Said {
    says!("The nodes that a structure takes are in one frame")
}
fn no_type_known() -> Said {
    says!("Its type is not known")
}
fn on_the_panel() -> Said {
    says!("The front panel has an element of this name already")
}
fn no_control() -> Said {
    says!("No control of the front panel gives a value of this type")
}
fn nothing_takes() -> Said {
    says!("No node takes this value")
}
fn nothing_gives() -> Said {
    says!("No node gives this input its value")
}
/// Why "Insert a node…" is greyed, and what Space says on that wire.
pub fn nothing_goes_into() -> Said {
    says!("No node goes into this wire")
}
fn no_indicator() -> Said {
    says!("No indicator of the front panel shows a value of this type")
}
/// Why "Go to definition" does nothing on the canvas.
pub fn no_call() -> Said {
    says!("Go to definition: select one call on the diagram, or put the cursor on a name in the view {view}", view = says!("Text"))
}
/// Why "Find every use" does nothing on the canvas.
fn no_uses() -> Said {
    says!("Find every use: select one call on the diagram, or nothing for the function shown")
}
fn no_definition() -> Said {
    says!("No file that LabCraft can show defines it: a primitive of the language, or a function of a folder outside the project")
}

macro_rules! entries {
    ($($(#[$says:meta])* $name:ident,)*) => {
        /// An entry of a context menu of the canvas. The host gives its name and its key ([`Words`]).
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Entry {
            $($(#[$says])* $name,)*
        }

        impl Entry {
            /// Every entry, for the host to name each.
            pub const ALL: &'static [Entry] = &[$(Entry::$name,)*];
        }
    };
}

entries! {
    // A terminal of a node, its constant.
    Constant,
    Element,
    StartWire,
    RemoveConstant,
    RemoveValue,
    RemoveElement,
    DetachConstant,
    /// A submenu.
    TakeField,
    /// A field of a struct, in "Take a field": its name is the value.
    Field,
    MakeInput,
    MakeOutput,
    /// The submenu of the node of a terminal, the value what the node is.
    OfNode,
    // A wire.
    InsertNode,
    BranchToNode,
    ArrangeWire,
    RemoveThisBranch,
    /// The value is its reader.
    RemoveBranchTo,
    /// A submenu.
    RemoveABranch,
    /// A branch in "Remove a branch": the value is its reader.
    BranchTo,
    // A node.
    Rename,
    Label,
    Unit,
    /// Of a call, of a carry, of a terminal of the frame.
    Type,
    RemoveTypes,
    Attach,
    Unfold,
    Fold,
    Arrange,
    RemoveSize,
    ResetBlock,
    /// A submenu.
    SurroundWith,
    Match,
    Handle,
    For,
    Loop,
    Events,
    Extract,
    // A structure and its parts. The value of those that name an arm or a part is its patterns or its name.
    AddArm,
    EditPatterns,
    WithItsValue,
    RemoveArm,
    AddCarry,
    AddClause,
    AddUntil,
    RemoveUntil,
    MakeNotch,
    MakeCarry,
    MakeCollect,
    MakeLast,
    RemoveCarry,
    RemoveClause,
    RemoveCollect,
    RemoveLast,
    ContinueOnError,
    Parallel,
    // The frame of the function and its terminals.
    Default,
    MakeRequired,
    OnPanel,
    RemovePlace,
    AddInput,
    AddOutput,
    /// On the empty canvas, and on a terminal.
    AddNode,
    SelectAll,
    Fit,
    // The common group.
    Cut,
    Copy,
    Paste,
    Duplicate,
    Delete,
    // What leads elsewhere.
    Definition,
    Uses,
    Help,
}

/// What the host calls an entry: its name, `{}` where a value goes, and the key of its action, as the platform writes it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Word {
    pub name: String,
    pub key: Option<String>,
}

/// The words of the host, by entry.
pub type Words = HashMap<Entry, Word>;

/// What an entry does.
#[derive(Clone, Debug)]
pub(crate) enum Does {
    Intent(Intent),
    /// The view changes, not the file: the key of a construction, and whether it is unfolded.
    Unfold(String, bool),
    /// The field of the constant of a terminal, or the list of its values.
    Constant(usize),
    /// The list of the elements, on an input of [`Drawing::element_inputs`].
    Name(usize),
    StartWire(usize),
    TakeField(usize, FieldOf),
    Rename(usize),
    Label(usize),
    AddArm(usize),
    /// The field of a part of a structure, with its text.
    Part(usize, FieldKind, String),
    RenameTerminal(usize),
    DefaultOf(usize),
    AddTerminal {
        input: bool,
    },
    AddNode,
    /// Quick insertion from a terminal or a wire, where the menu was opened.
    Quick(Box<Quick>),
    SelectAll,
    Fit,
    /// The clipboard, where the menu was opened.
    Paste,
}

impl Does {
    /// Whether it edits nothing: it acts on a function that is only read too.
    fn only_reads(&self) -> bool {
        match self {
            Does::Intent(intent) => intent.only_reads(),
            does => matches!(does, Does::Unfold(..) | Does::SelectAll | Does::Fit),
        }
    }
}

/// The key that an entry shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Keyed {
    /// Its own.
    Own,
    /// That of another, which does the same here.
    Of(Entry),
    Nothing,
}

#[derive(Clone, Debug)]
enum What {
    Does(Box<Does>),
    Submenu(Vec<Vec<Item>>),
}

/// An entry as a menu shows it.
#[derive(Clone, Debug)]
pub(crate) struct Item {
    pub entry: Entry,
    /// What stands at the `{}` of its name.
    pub value: String,
    key: Keyed,
    /// Why it cannot act now: greyed, and the reason on hover.
    pub why: Option<Said>,
    /// What it does besides, on hover.
    warning: Option<&'static str>,
    checked: Option<bool>,
    what: What,
}

impl Item {
    fn made(entry: Entry, what: What) -> Item {
        Item { entry, value: String::new(), key: Keyed::Own, why: None, warning: None, checked: None, what }
    }

    pub fn new(entry: Entry, does: Does) -> Item {
        Item::made(entry, What::Does(Box::new(does)))
    }

    fn intent(entry: Entry, intent: Intent) -> Item {
        Item::new(entry, Does::Intent(intent))
    }

    fn submenu(entry: Entry, groups: Vec<Vec<Item>>) -> Item {
        Item::made(entry, What::Submenu(groups))
    }

    pub fn of(mut self, value: impl Into<String>) -> Item {
        self.value = value.into();
        self
    }

    pub fn checked(mut self, on: bool) -> Item {
        self.checked = Some(on);
        self
    }

    pub fn greyed(mut self, why: Option<Said>) -> Item {
        self.why = why;
        self
    }

    pub fn warns(mut self, warning: Option<&'static str>) -> Item {
        self.warning = warning;
        self
    }

    fn keyed(mut self, key: Keyed) -> Item {
        self.key = key;
        self
    }

    /// What it does; a submenu does nothing itself.
    pub fn does(self) -> Option<Does> {
        if let What::Does(does) = self.what { Some(*does) } else { None }
    }

    /// Greys what edits, on a function that is only read.
    fn lock(&mut self, why: &Said) {
        match &mut self.what {
            What::Submenu(groups) if self.entry == Entry::OfNode => groups.iter_mut().flatten().for_each(|item| item.lock(why)),
            What::Does(does) if does.only_reads() => {}
            _ => self.why = Some(why.clone()),
        }
    }

    fn name(&self, words: &Words) -> String {
        match words.get(&self.entry) {
            Some(word) => kit_i18n::fill(&word.name, &[("name", &self.value)]),
            // A host that names nothing: a test of the canvas.
            None if self.value.is_empty() => format!("{:?}", self.entry),
            None => format!("{:?} {}", self.entry, self.value),
        }
    }

    /// Shows it; what it does, once chosen.
    fn ui(&self, ui: &mut Ui, words: &Words) -> Option<Does> {
        let name = self.name(words);
        let enabled = self.why.is_none();
        let (response, chosen) = match &self.what {
            What::Submenu(groups) => {
                let shown = ui.add_enabled_ui(enabled, |ui| ui.menu_button(name, |ui| show(ui, groups, words)));
                (shown.inner.response, shown.inner.inner.flatten())
            }
            What::Does(does) => {
                let response = match self.checked {
                    Some(mut on) => ui.add_enabled(enabled, egui::Checkbox::new(&mut on, name)),
                    None => {
                        let key = match self.key {
                            Keyed::Own => words.get(&self.entry),
                            Keyed::Of(entry) => words.get(&entry),
                            Keyed::Nothing => None,
                        };
                        let button = egui::Button::new(name);
                        // Never an empty one, which would widen the menu and end the name that a screen reader says.
                        let button = match key.and_then(|word| word.key.as_deref()) {
                            Some(key) => button.shortcut_text(key),
                            None => button,
                        };
                        ui.add_enabled(enabled, button)
                    }
                };
                let chosen = response.clicked().then(|| Does::clone(does));
                (response, chosen)
            }
        };
        if let Some(why) = &self.why {
            response.on_disabled_hover_text(why.to_string());
        } else if let Some(warning) = self.warning {
            response.on_hover_text(text(warning));
        }
        chosen
    }
}

/// Shows the groups of a menu, a line between them; what the entry chosen does.
fn show(ui: &mut Ui, groups: &[Vec<Item>], words: &Words) -> Option<Does> {
    let mut chosen = None;
    for (rank, group) in groups.iter().filter(|group| !group.is_empty()).enumerate() {
        if rank > 0 {
            ui.separator();
        }
        for item in group {
            chosen = item.ui(ui, words).or(chosen);
        }
    }
    if chosen.is_some() {
        ui.close();
    }
    chosen
}

/// What a right click was on.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Target {
    Empty,
    /// The edge of the frame of the function.
    Edge,
    OpenWire(OpenEnd),
    /// The group of the wire, and whether the whole wire is selected, not one branch of it, which `Delete` takes away.
    Wire {
        group: usize,
        whole: bool,
    },
    /// A terminal of the frame of the function, by its index in [`Drawing::ports`].
    Terminal(usize),
    /// A terminal of a node or of a structure, its constant, a notch, likewise.
    Port(usize),
    /// A square on the edge of a structure, by the terminal that stands for it ([`wiring::square_at`]).
    Square(usize),
    /// A node or a structure, and the arm whose tab it was on.
    Node {
        placed: usize,
        arm: Option<usize>,
    },
    /// Several nodes selected, one of which it was on.
    Nodes,
}

/// What a menu is on, by its name, which tells it on another drawing: a terminal, a wire or a node. Any other menu ends with its drawing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum On {
    /// Its name, its arm, and whether it is an input.
    Terminal(String, String, bool),
    /// The square of a structure, by its key: the part, the name and the side of the terminal that stands for it.
    Square(String, String, String, bool),
    /// The value it carries.
    Wire(String),
    Node(String),
}

impl On {
    fn of(drawing: &Drawing, target: &Target) -> Option<On> {
        let on = match target {
            Target::Port(port) | Target::Terminal(port) => {
                let port = drawing.ports.get(*port)?;
                // A `collect` or a `last` that its line names is known by its part: another one can have that line since.
                let name = if port.name.starts_with('@') && !port.part.is_empty() { &port.part } else { &port.name };
                On::Terminal(name.clone(), port.arm.clone(), port.input)
            }
            Target::Square(port) => {
                let port = drawing.ports.get(*port)?;
                On::Square(drawing.placed.get(port.placed?)?.key.clone(), port.part.clone(), port.caption.clone(), port.input)
            }
            Target::Wire { group, .. } => On::Wire(drawing.groups.get(*group)?.wire.as_ref()?.value.clone()),
            Target::Node { placed, arm: None } => On::Node(drawing.placed.get(*placed)?.name.clone()),
            _ => return None,
        };
        let (On::Terminal(name, ..) | On::Square(name, ..) | On::Wire(name) | On::Node(name)) = &on;
        (!name.is_empty()).then_some(on)
    }

    /// The same thing on `drawing`, wherever it is now: none when it is gone, or when two have its name, in two arms.
    fn again(&self, drawing: &Drawing) -> Option<Target> {
        let target = |port: usize| {
            let framed = drawing.ports.get(port).and_then(signature::frame_terminal).is_some();
            if framed { Target::Terminal(port) } else { Target::Port(port) }
        };
        let count = match self {
            On::Terminal(..) | On::Square(..) => drawing.ports.len(),
            On::Wire(_) => drawing.groups.len(),
            On::Node(_) => drawing.placed.len(),
        };
        let mut same = (0..count)
            .map(|at| match self {
                On::Terminal(..) => target(at),
                On::Square(..) => Target::Square(at),
                On::Wire(_) => Target::Wire { group: at, whole: false },
                On::Node(_) => Target::Node { placed: at, arm: None },
            })
            .filter(|target| On::of(drawing, target).as_ref() == Some(self));
        same.next().filter(|_| same.next().is_none())
    }
}

/// The menu that a right click opened, until it closes, or another drawing comes without what it is [`On`].
#[derive(Debug)]
pub(crate) struct Menu {
    pub on: Option<On>,
    #[cfg(test)]
    pub target: Target,
    /// What it acts on, lit while it is open (notation 2.5); none for several nodes, which the selection shows.
    pub lit: Option<Clicked>,
    /// Where the click was, in units: where a field of the menu opens and where "Paste" puts the clipboard.
    pub at: Pos2,
    /// Built once: the window shows them on each frame.
    groups: Vec<Vec<Item>>,
}

/// What the building of a menu reads.
struct Around<'a> {
    drawing: &'a Drawing,
    at: Pos2,
    arms: &'a [bool],
    zoom: f32,
}

/// What the entry `Delete` of the common group does.
enum Deletes {
    Selection,
    Intent(Box<Intent>, Keyed),
}

/// The name of a node for a command, none when its line does not read.
pub(crate) fn named(node: &Placed) -> Vec<String> {
    if node.name.is_empty() { Vec::new() } else { vec![node.name.clone()] }
}

/// The function that the call `placed` calls, by the name that the IDE lists, or why nothing shows it; none for a node that
/// is no call.
fn definition(drawing: &Drawing, placed: usize) -> Option<Result<&str, Said>> {
    let node = drawing.placed.get(placed).filter(|node| node.calls)?;
    Some(if node.opens.is_empty() { Err(no_definition()) } else { Ok(&node.opens) })
}

/// The function that the call `placed` calls: by the name that the IDE lists, else as the text writes it (a primitive); none for a
/// node that is no call.
fn called(drawing: &Drawing, placed: usize) -> Option<&str> {
    let node = drawing.placed.get(placed).filter(|node| node.calls)?;
    Some(if node.opens.is_empty() { &node.what } else { &node.opens })
}

impl Around<'_> {
    /// `Cut`, `Copy`, `Paste`, `Duplicate`, `Delete`, always in that order, on `selection`.
    fn common(&self, selection: &Selection, deletes: Deletes) -> Vec<Item> {
        let several = || self.placed_of(&selection.nodes).map(|node| node.body).collect::<BTreeSet<usize>>().len() > 1;
        let no_node = if selection.nodes.is_empty() { Some(only_nodes()) } else { several().then(one_frame_copied) };
        let delete = match deletes {
            Deletes::Selection => {
                let nothing = (selection.nodes.is_empty() && selection.wires.is_empty()).then(nothing_selected);
                Item::intent(Entry::Delete, Intent::Delete(selection.clone())).greyed(nothing)
            }
            Deletes::Intent(intent, key) => Item::intent(Entry::Delete, *intent).keyed(key),
        };
        vec![
            Item::intent(Entry::Cut, Intent::Cut(selection.clone())).greyed(no_node.clone()),
            Item::intent(Entry::Copy, Intent::Copy(selection.clone())).greyed(no_node.clone()),
            Item::new(Entry::Paste, Does::Paste),
            Item::intent(Entry::Duplicate, Intent::Duplicate(selection.clone())).greyed(no_node.clone()),
            delete,
        ]
    }

    /// The common group on the node `placed`, which `selection` holds: a node that no command names says so.
    fn common_of_a_node(&self, placed: usize, selection: &Selection) -> Vec<Item> {
        let mut items = self.common(selection, Deletes::Selection);
        if self.drawing.placed.get(placed).is_some_and(|node| node.name.is_empty()) {
            items.iter_mut().filter_map(|item| item.why.as_mut()).for_each(|why| *why = no_command_names_node());
        }
        items
    }

    /// The nodes that a command names so.
    fn placed_of<'n>(&'n self, nodes: &'n [String]) -> impl Iterator<Item = &'n Placed> {
        let nodes: HashSet<&str> = nodes.iter().map(String::as_str).collect();
        self.drawing.placed.iter().filter(move |node| !node.name.is_empty() && nodes.contains(node.name.as_str()))
    }

    /// "Go to definition" of a call, greyed on one that no file shown defines, and "Find every use"; neither on another node.
    fn definition(&self, placed: usize) -> Vec<Item> {
        let Some(found) = definition(self.drawing, placed) else { return Vec::new() };
        let open = Intent::Open { function: found.as_ref().map_or("", |name| name).to_owned() };
        let uses = called(self.drawing, placed).map(|function| Item::intent(Entry::Uses, Intent::Uses { function: function.to_owned() }));
        std::iter::once(Item::intent(Entry::Definition, open).greyed(found.err())).chain(uses).collect()
    }

    /// "Take a field ▸" on the value of the terminal `port`, when it is a struct (notation 2.7).
    fn fields(&self, port: usize) -> Option<Item> {
        let fields = paths::of_value(self.drawing, port);
        let item = |field: &FieldOf| Item::new(Entry::Field, Does::TakeField(port, field.clone())).of(paths::shown(field, self.drawing));
        (!fields.is_empty()).then(|| Item::submenu(Entry::TakeField, vec![fields.iter().map(item).collect()]))
    }

    /// "Arrange", "Surround with ▸" and "Make a function…" on `nodes`; the last two after `between`.
    fn on_nodes(&self, nodes: &[String], between: Vec<Item>) -> Vec<Item> {
        let found: Vec<&Placed> = self.placed_of(nodes).collect();
        let frames: BTreeSet<usize> = found.iter().map(|node| node.body).collect();
        let unnamed = nodes.is_empty().then(no_command_names_node);
        let fixed = found.iter().any(|node| node.at.is_some() || node.size.is_some()) || self.routed(&found);
        let selection = Selection { nodes: nodes.to_vec(), ..Selection::default() };
        let mut items = vec![Item::intent(Entry::Arrange, Intent::Arrange(selection)).greyed(unnamed.clone().or((!fixed).then(not_fixed)))];
        items.extend(between);
        let kinds = StructureKind::ALL.map(|kind| {
            let entry = match kind {
                StructureKind::Match => Entry::Match,
                StructureKind::Handle => Entry::Handle,
                StructureKind::For => Entry::For,
                StructureKind::Loop => Entry::Loop,
                StructureKind::Events => Entry::Events,
            };
            Item::intent(entry, Intent::Surround { kind: kind.keyword(), nodes: nodes.to_vec() })
        });
        let several = |why: Said| unnamed.clone().or((frames.len() > 1).then_some(why));
        items.push(Item::submenu(Entry::SurroundWith, vec![kinds.into()]).greyed(several(one_frame_around())));
        items.push(Item::intent(Entry::Extract, Intent::Extract { nodes: nodes.to_vec() }).greyed(several(one_frame())));
        items
    }

    /// Whether the file routes a wire that `layout.arrange` of these nodes makes automatic (commands.md 9.1): one between two
    /// of them, or an open wire of one.
    fn routed(&self, nodes: &[&Placed]) -> bool {
        let keys: BTreeSet<&str> = nodes.iter().map(|node| node.key.as_str()).collect();
        // Each reader has its own route: `x -> b.a` ends at `b`.
        let names: HashSet<&str> = nodes.iter().map(|node| node.name.as_str()).collect();
        let ends = |entry: &str| entry.split_once(" -> ").is_some_and(|(_, to)| names.contains(to.split_once('.').map_or(to, |(node, _)| node)));
        let between = self.drawing.groups.iter().filter_map(|group| group.wire.as_ref()).any(|wire| {
            wire.from_node.as_deref().is_some_and(|from| keys.contains(from))
                && wire.entries.iter().zip(&wire.vias).any(|(entry, via)| *via && entry.as_deref().is_some_and(ends))
        });
        let mut bent = (0..self.drawing.groups.len()).filter_map(|group| open::of_group(self.drawing, group)).filter(|open| !open.via.is_empty());
        let of_these = |source: usize| self.drawing.ports.get(source)?.placed.and_then(|placed| self.drawing.placed.get(placed));
        between || bent.any(|open| open::source(self.drawing, &open).and_then(of_these).is_some_and(|node| keys.contains(node.key.as_str())))
    }

    /// The entries of the node `placed`, of the structure that it is first; `arm`, the arm whose tab was right-clicked.
    fn of_a_node(&self, placed: usize, arm: Option<usize>) -> Vec<Item> {
        let Some(node) = self.drawing.placed.get(placed) else { return Vec::new() };
        let named = !node.name.is_empty();
        let mut items = Vec::new();
        // A `ui.get` or a `ui.set` names its element under its block (#525); the keys work on a terminal, not on it.
        let element = self.drawing.element_inputs.iter().position(|found| found.placed == placed && found.port.is_none());
        if let Some(element) = element {
            items.extend(self.of_an_element(element, false));
        }
        if let Some(parts) = PartsMenu::of(self.drawing, placed, arm, None, &|arm| self.arms.get(arm).copied().unwrap_or(false)) {
            items.extend(parts.of_the_structure(placed));
        }
        let has_name = fields::values_of(self.drawing, placed).next().is_some();
        if has_name {
            items.push(Item::new(Entry::Rename, Does::Rename(placed)));
        }
        let key = if has_name { Keyed::Nothing } else { Keyed::Of(Entry::Rename) };
        items.push(Item::new(Entry::Label, Does::Label(placed)).keyed(key));
        // "Unit…" in place of "Type…" on a `core.with_unit` or a `core.unitless`, whose unit is what one chooses.
        if named && node.unit_glyph {
            items.push(Item::intent(Entry::Unit, Intent::PickUnit { node: node.name.clone() }));
        } else if named && !node.generics.is_empty() {
            items.push(Item::intent(Entry::Type, Intent::PickTypes { node: node.name.clone(), variables: node.generics.clone() }));
        }
        if named && (!node.generics.is_empty() || !node.types.is_empty()) {
            let why = node.types.is_empty().then(no_types);
            items.push(Item::intent(Entry::RemoveTypes, Intent::SetTypes { node: node.name.clone(), types: Vec::new() }).greyed(why));
        }
        match lifting::attached(self.drawing, placed) {
            Some(Ok(intent)) => items.push(Item::intent(Entry::Attach, intent)),
            // It says why, and does nothing.
            Some(Err(why)) => items.push(Item::intent(Entry::Attach, Intent::Say(why.clone())).greyed(Some(why))),
            None => {}
        }
        if let Some(folded) = node.folded {
            let entry = if folded { Entry::Unfold } else { Entry::Fold };
            items.push(Item::new(entry, Does::Unfold(node.key.clone(), folded)));
        }
        let mut between = Vec::new();
        if named && !node.holds.is_empty() {
            let why = node.size.is_none().then(automatic_size);
            between.push(Item::intent(Entry::RemoveSize, Intent::Resize { structure: Some(node.name.clone()), size: None }).greyed(why));
        }
        if !node.callee.is_empty() {
            between.push(Item::intent(Entry::ResetBlock, Intent::ResetBlock { file: node.callee.clone() }));
        }
        items.extend(self.on_nodes(&self::named(node), between));
        items
    }

    /// "Element…" and "Remove the element" on an input of [`Drawing::element_inputs`]; `keyed`, on a terminal.
    fn of_an_element(&self, input: usize, keyed: bool) -> Vec<Item> {
        let Some(found) = self.drawing.element_inputs.get(input) else { return Vec::new() };
        let mut items = vec![Item::new(Entry::Element, Does::Name(input)).keyed(if keyed { Keyed::Own } else { Keyed::Nothing })];
        if naming::clearable(self.drawing, found) {
            let clear = Intent::SetElement { to: found.to.clone(), element: None };
            items.push(Item::intent(Entry::RemoveElement, clear).keyed(if keyed { Keyed::Of(Entry::Delete) } else { Keyed::Nothing }));
        }
        items
    }

    /// The entries of the terminal `port` of a node or of a structure, those of the part of a structure that it stands for
    /// last.
    fn of_a_port(&self, at: usize, port: &Port, placed: usize) -> Vec<Item> {
        let mut items = Vec::new();
        let mut removes = Vec::new();
        if let Some(input) = naming::of_port(self.drawing, at) {
            let mut element = self.of_an_element(input, true).into_iter();
            items.extend(element.next());
            removes.extend(element);
        }
        let mut detach = None;
        if fields::takes_constant(self.drawing, port) {
            if fields::opens_field(self.drawing, port) {
                // Enter on a wired input goes to its wire.
                let key = if port.holds == Holds::Wire { Keyed::Nothing } else { Keyed::Own };
                items.push(Item::new(Entry::Constant, Does::Constant(at)).keyed(key));
            }
            detach = lifting::detached(self.drawing, at).map(|intent| Item::intent(Entry::DetachConstant, intent));
        }
        if fields::gives_its_constant(self.drawing, port) {
            // On a value of a variadic parameter or an element of an array, Delete removes the value itself.
            let key = if port.removable { Keyed::Nothing } else { Keyed::Of(Entry::Delete) };
            let clear = Intent::ClearConstant { to: port.name.clone(), arm: fields::arm_of(port) };
            removes.push(Item::intent(Entry::RemoveConstant, clear).keyed(key));
        }
        // What an `after:` names that `check` does not know (notation 3.4): no wire to select.
        if port.order && port.constant.is_some() {
            removes.push(
                Item::intent(Entry::RemoveConstant, Intent::ClearConstant { to: port.name.clone(), arm: None }).keyed(Keyed::Of(Entry::Delete)),
            );
        }
        // No wire goes to the template of a `string.format`, nor to an element.
        let of_a_notch = self.notch_of_a_value(at);
        if (!port.name.is_empty() && port.never.is_empty()) || of_a_notch {
            items.push(Item::new(Entry::StartWire, Does::StartWire(at)));
        }
        if let Some((name, label)) = values::remove_one(self.drawing, at) {
            let remove = Intent::Values { to: String::new(), add: 0, remove: vec![name], label: label.english() };
            items.push(Item::intent(Entry::RemoveValue, remove).keyed(Keyed::Of(Entry::Delete)));
        }
        items.extend(removes);
        items.extend(detach);
        items.extend(self.fields(at));
        // A terminal of the node that holds nothing (notation 2.4), an input of a structure that takes a constant (2.6).
        if let Some((input, ty)) = signature::in_the_menu(self.drawing, at) {
            let entry = if input { Entry::MakeInput } else { Entry::MakeOutput };
            let why = if signature::cut_constant(self.drawing, at) {
                Some(fields::cut_constant_why())
            } else {
                ty.is_none().then(|| says!("Its type is not known: add the terminal from the edge of the frame"))
            };
            let make = signature::make(self.drawing, at).unwrap_or_else(|| Intent::Say(why.clone().unwrap_or_else(no_type_known)));
            items.push(Item::intent(entry, make).greyed(why));
        }
        if let Some(parts) = PartsMenu::of(self.drawing, placed, None, Some(at), &|_| true) {
            items.extend(parts.of_the_part());
        }
        items
    }

    /// Whether `at` is a notch that shows a value, from which a wire starts.
    fn notch_of_a_value(&self, at: usize) -> bool {
        let notch = self.drawing.ports.get(at).filter(|port| wiring::is_notch(self.drawing, port));
        notch.is_some_and(|notch| wiring::notch_near(self.drawing, wiring::centre(notch), 1.0, &|_| true).is_some())
    }

    /// The node of the terminal `at`, alone.
    fn node_of(&self, at: usize) -> Selection {
        let node = self.drawing.ports.get(at).and_then(|port| self.drawing.placed.get(port.placed?));
        Selection { nodes: node.map(named).unwrap_or_default(), ..Selection::default() }
    }

    /// The menu of the terminal `at` of a node: its entries, then its node in a submenu, in place of the common group, which
    /// would act on the node while the key Delete acts on the terminal.
    fn port_menu(&self, at: usize) -> Vec<Vec<Item>> {
        let Some((port, placed)) = self.drawing.ports.get(at).and_then(|port| Some((port, port.placed?))) else { return Vec::new() };
        self.with_its_node(at, placed, self.of_a_port(at, port, placed))
    }

    /// The menu of the square that the terminal `at` stands for: what its part can become, "Remove …", which Delete does, then its
    /// structure, as the menu of a terminal.
    fn square_menu(&self, at: usize) -> Vec<Vec<Item>> {
        let Some(placed) = self.drawing.ports.get(at).and_then(|port| port.placed) else { return Vec::new() };
        let mut own = PartsMenu::of(self.drawing, placed, None, Some(at), &|_| true).map(|parts| parts.of_the_part()).unwrap_or_default();
        let removes = [Entry::RemoveCarry, Entry::RemoveClause, Entry::RemoveCollect, Entry::RemoveLast];
        own.iter_mut().filter(|item| removes.contains(&item.entry)).for_each(|item| item.key = Keyed::Of(Entry::Delete));
        let outside = crate::parts::output_outside(self.drawing, at).unwrap_or(at);
        if let (Ok(square), Some(port)) = (crate::edge::square_named(self.drawing, at), self.drawing.ports.get(outside)) {
            let why = if port.unread { keeps_the_notch() } else { automatic_place() };
            let free = Intent::Arrange(Selection { terminals: vec![square], ..Selection::default() });
            let item = Item::intent(Entry::RemovePlace, free).greyed((port.unread || !port.fixed).then_some(why));
            // What Delete does stays the last.
            let last = own.iter().position(|item| removes.contains(&item.entry)).unwrap_or(own.len());
            own.insert(last, item);
        }
        self.with_its_node(at, placed, own)
    }

    /// The groups of a menu on a part of the node `placed`, where its terminal `at` is: `own`, then the node in a submenu.
    fn with_its_node(&self, at: usize, placed: usize, own: Vec<Item>) -> Vec<Vec<Item>> {
        let Some(node) = self.drawing.placed.get(placed) else { return Vec::new() };
        let mut groups = vec![self.of_a_node(placed, None), self.common_of_a_node(placed, &self.node_of(at))];
        // The keys act on the terminal, which has the focus, or on the whole function; F2 alone acts on its node.
        let other = groups.iter_mut().flatten().filter(|item| !matches!(item.entry, Entry::Rename | Entry::Label));
        other.for_each(|item| item.key = Keyed::Nothing);
        let of_node = Item::submenu(Entry::OfNode, groups);
        vec![own, vec![of_node.of(node.what.clone())], self.definition(placed)]
    }

    /// The entries of the wire of `group`; `whole`, the whole wire is selected: a branch under the pointer can go alone
    /// (#758). With a branch selected alone, `Delete` takes it away.
    fn of_a_wire(&self, group: usize, whole: bool) -> Vec<Item> {
        let routed: Vec<WireName> = crate::routed(self.drawing, group).into_iter().map(WireName::new).collect();
        let why = routed.is_empty().then(automatic_route);
        let mut items = vec![Item::intent(Entry::ArrangeWire, Intent::Arrange(Selection { wires: routed, ..Selection::default() })).greyed(why)];
        items.extend(wiring::source_of_group(self.drawing, group).and_then(|source| self.fields(source)));
        let reach = wiring::hundredths_of(crate::wire_reach(self.zoom));
        let wire = self.drawing.groups.get(group).and_then(|group| group.wire.as_ref());
        let branches = wire.map(|wire| wire.branches_at(wiring::hundredths(self.at), reach)).unwrap_or_default();
        let remove = |entry: Entry, branch: &labcraft_diagram::BranchOf| {
            Item::intent(entry, Intent::Disconnect(branch.wire.clone())).of(branch.reader.clone())
        };
        match branches.as_slice() {
            [branch] if whole => items.push(remove(Entry::RemoveThisBranch, branch)),
            [] | [_] => {}
            branches if branches.len() <= FLAT_BRANCHES => items.extend(branches.iter().map(|branch| remove(Entry::RemoveBranchTo, branch))),
            branches => {
                let branches = branches.iter().map(|branch| remove(Entry::BranchTo, branch)).collect();
                items.push(Item::submenu(Entry::RemoveABranch, vec![branches]));
            }
        }
        items
    }

    /// The entries of the terminal `at` of the frame of the function (notation 2.4).
    fn of_a_terminal(&self, at: usize) -> Vec<Item> {
        let Some((port, terminal)) = self.drawing.ports.get(at).and_then(|port| Some((port, signature::frame_terminal(port)?))) else {
            return Vec::new();
        };
        let is_input = !port.input;
        // An element parameter is no value: it has no default, and no element of the panel (spec 10.1).
        let is_value = port.never.is_empty();
        let mut items =
            vec![Item::new(Entry::Rename, Does::RenameTerminal(at)), Item::intent(Entry::Type, Intent::PickType { terminal: terminal.clone() })];
        if is_input && is_value {
            items.push(Item::new(Entry::Default, Does::DefaultOf(at)));
            // Whatever the type of its default, a text too, which its field emptied makes `""` (#778, #792).
            let required = Intent::Write { kind: FieldKind::TerminalDefault { terminal: terminal.clone() }, text: String::new() };
            let why = signature::default_at(self.drawing, at).is_empty().then(no_default);
            items.push(Item::intent(Entry::MakeRequired, required).greyed(why));
        }
        if is_value {
            let there = self.drawing.nameable.iter().any(|found| found.name == port.caption && !found.kind.is_empty());
            let why = match (there, port.on_panel.is_empty(), port.ty) {
                (true, ..) => Some(on_the_panel()),
                (false, false, _) => None,
                (false, true, None) => Some(no_type_known()),
                (false, true, Some(_)) => Some(if is_input { no_control() } else { no_indicator() }),
            };
            let add = Intent::AddToPanel { name: port.caption.clone(), kind: port.on_panel.clone(), control: is_input };
            items.push(Item::intent(Entry::OnPanel, add).greyed(why));
        }
        items.extend(self.fields(at));
        let free = Intent::Arrange(Selection { terminals: vec![terminal], ..Selection::default() });
        items.push(Item::intent(Entry::RemovePlace, free).greyed((!port.fixed).then(automatic_place)));
        items.extend(Around::add_terminals());
        items
    }

    fn add_terminals() -> [Item; 2] {
        [(Entry::AddInput, true), (Entry::AddOutput, false)].map(|(entry, input)| Item::new(entry, Does::AddTerminal { input }))
    }

    /// The groups of the menu of `target`, in the order of notation 2.6; `selection`, what the common group acts on: what is
    /// selected once the click has selected its target.
    fn groups(&self, target: &Target, selection: &Selection) -> Vec<Vec<Item>> {
        let common = || self.common(selection, Deletes::Selection);
        let mut groups = match target {
            Target::Empty => {
                let arrange = Item::intent(Entry::Arrange, Intent::Arrange(Selection::default()));
                let own = vec![
                    Item::new(Entry::AddNode, Does::AddNode),
                    Item::new(Entry::SelectAll, Does::SelectAll),
                    arrange,
                    Item::new(Entry::Fit, Does::Fit),
                ];
                vec![own, common()]
            }
            Target::Edge => {
                let sized = self.drawing.bodies.first().is_some_and(|body| body.size.is_some());
                let mut own: Vec<Item> = Around::add_terminals().into();
                let unsize = Intent::Resize { structure: None, size: None };
                own.push(Item::intent(Entry::RemoveSize, unsize).greyed((!sized).then(automatic_size)));
                vec![own, common()]
            }
            Target::OpenWire(end) => vec![self.common(selection, Deletes::Intent(Box::new(Intent::RemoveOpen(end.clone())), Keyed::Own))],
            Target::Wire { group, whole } => vec![self.of_a_wire(*group, *whole), common()],
            Target::Terminal(at) => {
                let terminal = self.drawing.ports.get(*at).and_then(signature::frame_terminal).unwrap_or_default();
                // The key Delete leaves the signature as it is: the entry shows none.
                let remove = Deletes::Intent(Box::new(Intent::RemoveTerminal { terminal }), Keyed::Nothing);
                vec![self.of_a_terminal(*at), self.common(&Selection::default(), remove)]
            }
            Target::Port(at) => self.port_menu(*at),
            Target::Square(at) => self.square_menu(*at),
            Target::Node { placed, arm } => vec![self.of_a_node(*placed, *arm), self.common_of_a_node(*placed, selection), self.definition(*placed)],
            Target::Nodes => vec![self.on_nodes(&selection.nodes, Vec::new()), common()],
        };
        let about = match target {
            Target::OpenWire(_) => Helped::OpenWire,
            // The click selects no node: the help is that of the node all the same, its terminal marked.
            Target::Port(at) | Target::Square(at) => {
                OfNode::of(self.drawing, *at).map_or_else(|| Helped::Selection(self.node_of(*at)), Helped::Terminal)
            }
            _ => Helped::Selection(selection.clone()),
        };
        let help = Item::intent(Entry::Help, Intent::Help(about));
        match groups.last_mut() {
            // Last in the group of what leads elsewhere.
            Some(last) if matches!(target, Target::Port(_) | Target::Square(_) | Target::Node { .. }) => last.push(help),
            _ => groups.push(vec![help]),
        }
        groups
    }
}

impl Canvas {
    /// The function that the one call of `selection` calls, or with nothing selected that of the terminal in focus, by the name
    /// that the IDE lists, for F12 (notation 2.6); else why there is none.
    pub fn definition_of(&self, selection: &Selection) -> Result<String, Said> {
        let Some(drawing) = &self.drawing else { return Err(no_call()) };
        let placed = self.one_node(drawing, selection).ok_or_else(no_call)?;
        definition(drawing, placed).unwrap_or_else(|| Err(no_call())).map(str::to_owned)
    }

    /// The one node of `selection`, or with nothing selected that of the terminal in focus.
    fn one_node(&self, drawing: &Drawing, selection: &Selection) -> Option<usize> {
        let found = self.index.find(drawing, selection);
        match (found.nodes.first(), found.nodes.len()) {
            (Some(&placed), 1) => Some(placed),
            (None, _) if selection.is_empty() => self.port_focus.and_then(|port| drawing.ports.get(port)).and_then(|port| port.placed),
            _ => None,
        }
    }

    /// The function whose uses Shift+F12 lists: that of the one call of `selection`, or of the terminal in focus, as
    /// [`Canvas::definition_of`]; none with nothing selected, for the function shown; else why there is none.
    pub fn called_by(&self, selection: &Selection) -> Result<Option<String>, Said> {
        let Some(drawing) = &self.drawing else { return Ok(None) };
        let called = self.one_node(drawing, selection).and_then(|placed| called(drawing, placed));
        if called.is_none() && !selection.is_empty() { Err(no_uses()) } else { Ok(called.map(str::to_owned)) }
    }

    /// A right click selects what it is on, unless that is selected already, and opens its menu (notation 2.6); on the empty
    /// canvas, the list of quick insertion, or a menu first by the setting (2.7).
    pub(crate) fn context_menu(&mut self, response: &Response, frame: &Frame, shown: &Shown, input: &mut Input) {
        if response.secondary_clicked() {
            // A wire by clicks: the list of nodes, filtered, the bends kept (notation 2.7).
            if self.wiring_by_clicks() {
                let pointer = response.interact_pointer_pos();
                if let Some(quick) = self.quick_insert(shown, false, pointer) {
                    input.intents.push(Intent::QuickInsert(Box::new(quick)));
                }
                return;
            }
            self.menu_again = None;
            if let Some(at) = frame.ctx.input(|input| input.pointer.interact_pos()) {
                let at = self.unit_at(at);
                self.open_menu(response, frame, shown, (at, self.under_a_right_click(frame, at)), input);
            }
        } else if let Some((on, at)) = self.menu_again.take()
            && let Some(target) = on.again(&frame.drawing)
        {
            self.open_menu(response, frame, shown, (at, target), input);
        }
        let Some(menu) = self.menu.take() else { return };
        let mut chosen = None;
        let open = response.context_menu(|ui| chosen = show(ui, &menu.groups, &shown.words)).is_some();
        match chosen {
            Some(chosen) => self.menu_chose(frame, shown, menu.at, chosen, input),
            None if open || response.secondary_clicked() => self.menu = Some(menu),
            // Closed with nothing chosen.
            None => {}
        }
    }

    /// Opens the menu of `target`, for a click at `at`, in units.
    fn open_menu(&mut self, response: &Response, frame: &Frame, shown: &Shown, (at, target): (Pos2, Target), input: &mut Input) {
        self.menu = None;
        response.request_focus();
        let drawing = &frame.drawing;
        // While nodes glide, or wait at the place of a drop, they are drawn away from their place: what looks empty may not be.
        if target == Target::Empty && frame.offsets.is_some() {
            return;
        }
        // As for a click, the focus that the last one was to give is forgotten.
        self.focus_after = None;
        let base = self.asked_found.clone().unwrap_or_else(|| self.found.clone());
        // What a click there selects, unless it is selected already.
        let (target, found) = match target {
            Target::Empty | Target::Edge => {
                self.forget_focus();
                self.unselect(input);
                (target, None)
            }
            Target::OpenWire(end) => {
                if let Some((found, _)) = self.open_under(frame, at) {
                    self.forget_focus();
                    self.focus_open(found, input);
                }
                (Target::OpenWire(end), None)
            }
            Target::Square(port) => {
                self.focus_square(port, input);
                (Target::Square(port), None)
            }
            Target::Port(port) => {
                self.forget_focus();
                if drawing.ports.get(port).is_some_and(|found| wiring::is_notch(drawing, found)) {
                    self.notch_focus = Some(port);
                    self.unselect(input);
                } else {
                    self.focus_terminal(port, input);
                }
                (Target::Port(port), None)
            }
            Target::Terminal(port) => {
                // Alone, others selected with it or not: its menu acts on one terminal.
                let hit = drawing.ports.get(port).and_then(signature::frame_terminal).and_then(|name| self.index.terminal(&name));
                (Target::Terminal(port), Some(hit.map(select::Found::one).unwrap_or_default()))
            }
            Target::Wire { group, .. } => {
                let branch = crate::branch_at(drawing, group, at, crate::wire_reach(self.viewport.zoom));
                let selected = base.branches.get(&group);
                let whole = select::holds(&base, Hit::Wire(group)) && selected.is_none();
                let already = whole || selected.zip(branch.as_ref()).is_some_and(|(selected, branch)| branch.is_subset(selected));
                let found = if already { base } else { select::click(drawing, &select::Found::default(), Some(Hit::Wire(group)), branch, false) };
                let whole = found.groups.contains(&group) && !found.branches.contains_key(&group);
                (Target::Wire { group, whole }, Some(found))
            }
            Target::Node { placed, arm } => {
                let already = select::holds(&base, Hit::Node(placed));
                let several = already && base.nodes.len() > 1;
                let target = if several { Target::Nodes } else { Target::Node { placed, arm } };
                (target, Some(if already { base } else { select::Found::one(Hit::Node(placed)) }))
            }
            Target::Nodes => (Target::Nodes, Some(base)),
        };
        let selection = match found {
            Some(found) => {
                self.forget_focus();
                let selection = self.index.name(drawing, &found);
                if self.asked_found.as_ref().unwrap_or(&self.found) != &found {
                    self.pinned = None;
                    input.intents.push(Intent::Select(selection.clone()));
                    self.ask(found);
                }
                selection
            }
            None => Selection::default(),
        };
        // Nothing there: the list of quick insertion, or a menu first by the setting (notation 2.7). A function that is only
        // read takes no node: its menu.
        if target == Target::Empty && !shown.right_click_menu && shown.read_only.is_none() {
            let visible = |within: Option<usize>| frame.visible(within);
            input.intents.push(Intent::QuickInsert(Box::new(self.quick_at(drawing, &visible, at, true))));
            return;
        }
        let mut groups = Around { drawing, at, arms: &frame.arms, zoom: self.viewport.zoom }.groups(&target, &selection);
        if let Some(own) = groups.first_mut() {
            own.splice(0..0, self.adding(frame, shown, at, &target));
        }
        if let Some(why) = &shown.read_only {
            groups.iter_mut().flatten().for_each(|item| item.lock(why));
        }
        let lit = self.lit_by_a_menu(frame, at, &target);
        self.menu = Some(Menu {
            on: On::of(drawing, &target),
            #[cfg(test)]
            target,
            lit,
            at,
            groups,
        });
    }

    /// "Add a node…" on a terminal, "Insert a node…" and "Branch to a new node…" on a wire, right-clicked at `at` (notation
    /// 2.6): each opens the list of quick insertion, and is greyed when that list would be empty; none where no wire starts.
    fn adding(&self, frame: &Frame, shown: &Shown, at: Pos2, target: &Target) -> Vec<Item> {
        let drawing = &frame.drawing;
        let visible = |within: Option<usize>| frame.visible(within);
        let item = |entry: Entry, quick: Option<Quick>, nothing: Said| {
            let quick = quick.filter(|quick| shown.catalog.offers(&quick.source));
            match quick {
                Some(quick) => Item::new(entry, Does::Quick(Box::new(quick))),
                None => Item::intent(entry, Intent::Say(nothing.clone())).greyed(Some(nothing)),
            }
        };
        match target {
            Target::Port(port) | Target::Terminal(port) => {
                let Some(quick) = self.quick_from(drawing, &visible, *port) else { return Vec::new() };
                let gives = matches!(&quick.source, Source::Terminal { wanted, .. } if !wanted.from_output);
                // Space there opens the same list, but on a terminal of the frame, which never has the focus.
                let key = if self.port_focus.or(self.notch_focus) == Some(*port) { Keyed::Own } else { Keyed::Nothing };
                vec![item(Entry::AddNode, Some(quick), if gives { nothing_gives() } else { nothing_takes() }).keyed(key)]
            }
            // An order wire carries no value.
            Target::Wire { group, .. } if Wanted::of_wire(drawing, *group).is_some() => {
                let selected = self.asked_found.as_ref().unwrap_or(&self.found);
                let into = self.quick_into(drawing, selected, *group, at);
                let branch = self.quick_branch(drawing, &visible, *group, at);
                // Space goes into the wire selected alone.
                let alone = selected.nodes.is_empty() && selected.groups.len() == 1;
                let key = if alone { Keyed::Of(Entry::AddNode) } else { Keyed::Nothing };
                vec![item(Entry::InsertNode, into, nothing_goes_into()).keyed(key), item(Entry::BranchToNode, branch, nothing_takes())]
            }
            _ => Vec::new(),
        }
    }

    /// What a menu opened at `at` on `target`, which the selection asked holds, keeps lit.
    fn lit_by_a_menu(&self, frame: &Frame, at: Pos2, target: &Target) -> Option<Clicked> {
        match target {
            Target::Empty | Target::Edge | Target::Nodes => None,
            Target::OpenWire(_) => self.open_under(frame, at).map(|(open, end)| Clicked::Open(open, end)),
            Target::Square(port) => Some(Clicked::Square(*port)),
            // As a click there would take it: by the box of its constant, or by its dot.
            Target::Terminal(port) | Target::Port(port) => match self.click_takes(frame, at, false) {
                Some(taken @ (Clicked::Constant(found, _) | Clicked::Square(found) | Clicked::Name(found))) if found == *port => Some(taken),
                _ => Some(Clicked::Terminal(*port)),
            },
            Target::Wire { group, .. } => {
                let selected = self.asked_found.as_ref().unwrap_or(&self.found);
                Some(Clicked::Selects(Hit::Wire(*group), selected.branches.get(group).cloned()))
            }
            Target::Node { placed, .. } => Some(Clicked::Selects(Hit::Node(*placed), None)),
        }
    }

    /// What a right click at `at`, in units, is on: what a click there takes (notation 2.6), in the order of a click.
    fn under_a_right_click(&self, frame: &Frame, at: Pos2) -> Target {
        let (drawing, zoom) = (&frame.drawing, self.viewport.zoom);
        let visible = |within: Option<usize>| frame.visible(within);
        // The tab of an arm.
        let tab = drawing.tabs.iter().find(|tab| tab.kind == TabKind::Tab && frame.tab_shown(tab) && frame.tab_area(tab).contains(at));
        if let Some(tab) = tab {
            return Target::Node { placed: tab.structure, arm: drawing.arms.get(tab.arm).map(|arm| arm.arm) };
        }
        // While nodes glide, their terminals and their constants are drawn away from their place. A plain rectangle
        // draws neither.
        if frame.offsets.is_none() && !self.on_a_plain_rectangle(frame, at) {
            // The box of a constant, or of a hole; just around it, the terminal goes first. That of the default of an input of
            // the function is its terminal.
            let boxed = fields::box_under(drawing, at, &visible).or_else(|| fields::constant_under(drawing, at, &visible));
            let inside = boxed.filter(|(_, capsule)| capsule.contains(at));
            if inside.is_none()
                && let Some(square) = wiring::square_at(drawing, at, &visible)
            {
                let of_the_function = drawing.ports.get(square).is_some_and(signature::of_the_function);
                return if of_the_function { Target::Terminal(square) } else { Target::Square(square) };
            }
            let near = || crate::terminal_pressed(drawing, &self.index, at, zoom, &visible).map(|(port, _)| port);
            let default = || signature::terminal_by_label(drawing, at);
            let around = boxed.filter(|_| Detail::Name.shown_at(zoom) || !crate::in_a_node(drawing, &self.index, at, &visible));
            if let Some(port) = inside.map(|(port, _)| port).or_else(near).or_else(default).or(around.map(|(port, _)| port)) {
                let found = drawing.ports.get(port);
                if found.and_then(signature::frame_terminal).is_some() {
                    return Target::Terminal(port);
                }
                if found.is_some_and(|found| found.placed.is_some()) {
                    return Target::Port(port);
                }
            }
            if let Some((open, _)) = self.open_under(frame, at) {
                return Target::OpenWire(open.end);
            }
            if let Some((_, notch)) = self.notch_under(frame, at) {
                return Target::Port(notch);
            }
        }
        match select::hit(drawing, &self.index, &frame.groups, at, crate::wire_reach(zoom), &visible) {
            Some(Hit::Node(placed)) => return Target::Node { placed, arm: None },
            Some(Hit::Wire(group)) => return Target::Wire { group, whole: false },
            Some(Hit::Terminal(hint)) => {
                let name = drawing.hints.get(hint).and_then(|hint| hint.selects.as_deref());
                let named = |port: &Port| name.is_some() && signature::frame_terminal(port).as_deref() == name;
                if let Some(port) = drawing.ports.iter().position(named) {
                    return Target::Terminal(port);
                }
            }
            None => {}
        }
        // The edge of the frame of the function: its resize grip, or its left or right edge (notation 2.4).
        let on_edge = matches!(frame.grip, Some((None, _))) || signature::function_edge(drawing, at, (6.0 / zoom).max(4.0)).is_some();
        if on_edge { Target::Edge } else { Target::Empty }
    }

    /// What the entry chosen of a menu opened at `at` does.
    fn menu_chose(&mut self, frame: &Frame, shown: &Shown, at: Pos2, chosen: Does, input: &mut Input) {
        let drawing = &frame.drawing;
        match chosen {
            Does::Intent(intent) => input.intents.push(intent),
            Does::Unfold(key, unfolded) => input.unfold = Some((key, unfolded)),
            Does::Constant(port) => {
                self.edit_input(frame, port, &mut input.intents);
            }
            Does::Name(found) => self.open_naming(drawing, found, None),
            Does::StartWire(port) => {
                if let Some(notch) = drawing.ports.get(port).filter(|port| wiring::is_notch(drawing, port)) {
                    self.wiring = self.wire_from_a_notch(frame, wiring::centre(notch), wiring::State::Clicks);
                } else {
                    self.port_focus = Some(port);
                    self.start_wire(shown);
                }
            }
            // A wire by clicks from the field, where the menu was opened (notation 2.7, "A field of a struct").
            Does::TakeField(port, field) => self.wiring = Wiring::field(drawing, port, field, at),
            Does::Rename(placed) => {
                self.edit_node_name(placed);
            }
            Does::Label(placed) => {
                self.edit_label(placed);
            }
            Does::AddArm(placed) => input.intents.extend(self.add_arm(drawing, placed, &|tab| frame.tab_shown(tab))),
            Does::Part(placed, kind, text) => {
                self.edit_part(placed, kind, text);
            }
            Does::RenameTerminal(port) => {
                if let Some((terminal, caption)) =
                    drawing.ports.get(port).and_then(|port| Some((signature::frame_terminal(port)?, port.caption.clone())))
                {
                    self.edit_terminal(FieldKind::TerminalName { terminal }, caption, signature::field_by(drawing, port));
                }
            }
            Does::DefaultOf(port) => {
                let default = signature::default_at(drawing, port);
                if signature::default_is_cut(&default) {
                    input.intents.push(Intent::Say(signature::cut_default_why()));
                } else if let Some(terminal) = drawing.ports.get(port).and_then(signature::frame_terminal) {
                    // Over the box of the default, a hole too; without one, by the terminal.
                    let boxed = drawing.ports.get(port).and_then(|port| port.constant).map(|area| fields::units(area).left_top());
                    let at = boxed.unwrap_or_else(|| signature::field_by(drawing, port));
                    self.edit_default(drawing, port, FieldKind::TerminalDefault { terminal }, default, at);
                }
            }
            // The field of a new terminal, on its edge, where the menu was opened.
            Does::AddTerminal { input } => {
                let at = signature::edge_field_at(drawing, input, at.y);
                self.edit_terminal(FieldKind::AddTerminal { input }, String::new(), at);
            }
            Does::AddNode => {
                let visible = |within: Option<usize>| frame.visible(within);
                input.intents.push(Intent::QuickInsert(Box::new(self.quick_at(drawing, &visible, at, false))));
            }
            // Where the menu was opened, asked again: the view may have moved while it was open.
            Does::Quick(quick) => input.intents.push(Intent::QuickInsert(Box::new(Quick { screen: self.screen_of(at), ..*quick }))),
            Does::SelectAll => input.intents.extend(self.step_selection(select::Step::All, shown).map(Intent::Select)),
            Does::Fit => self.fit(),
            Does::Paste => input.intents.push(Intent::Paste(self.screen_of(at))),
        }
    }

    /// The groups of the menu that is open, as the tests read them.
    #[cfg(test)]
    pub(crate) fn menu_shown(&self) -> Vec<Vec<Line>> {
        fn lines(groups: &[Vec<Item>]) -> Vec<Vec<Line>> {
            groups.iter().map(|group| group.iter().map(line).collect()).collect()
        }
        fn line(item: &Item) -> Line {
            let inside = if let What::Submenu(groups) = &item.what { lines(groups) } else { Vec::new() };
            let key = match item.key {
                Keyed::Own => Some(item.entry),
                Keyed::Of(entry) => Some(entry),
                Keyed::Nothing => None,
            };
            Line { entry: item.entry, value: item.value.clone(), key, why: item.why.as_ref().map(Said::to_string), inside }
        }
        self.menu.as_ref().map(|menu| lines(&menu.groups)).unwrap_or_default()
    }
}

/// An entry of a menu, as the tests read it.
#[cfg(test)]
#[derive(Clone, Debug)]
pub(crate) struct Line {
    pub entry: Entry,
    pub value: String,
    /// The entry whose key it shows, when that one has a key.
    pub key: Option<Entry>,
    pub why: Option<String>,
    /// The groups of its submenu.
    pub inside: Vec<Vec<Line>>,
}
