//! The sources of an `events` (spec 6.5, notation 2.6). What an arm can name, for the list of "Add arm…" and of the `+`
//! after its tabs, which the host shows ([`Offer`], notation 2.7); and the list under the field where a source is typed,
//! when the structure is made ("Surround with ▸ `events`"), when the source of an arm changes (a double-click on its tab)
//! and after "Type it…". That one holds the controls of the panel of the function and its element parameters, in their
//! order, then the notifiers that the frame sees, each only while no arm names it; a `timeout` is typed. The arrows choose
//! a row, and Enter on it or a click writes its name, bare, the field staying open for `(x)`; Enter with no row chosen
//! sends what the field holds (decisions of the owner, 2026-12-09).

use std::collections::BTreeSet;

use egui::RichText;
use kit_i18n::tl;
use labcraft_diagram::{Drawing, FIRST_EVENT};

use crate::frames::Seen;
use crate::select::Index;

/// The keys that the field of a source keeps while it has the focus: the arrows, as a text edit does, from the frame it
/// takes the focus, so that the arrows that choose a row never move the focus onto the rows.
pub const ARROWS: egui::EventFilter = egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, tab: false, escape: false };

/// Whether no dialog, nor the command palette, is in front of `layer` (ide.md 2, "Dialogs"), which egui tells from the frame
/// after the dialog comes.
pub fn in_front(ctx: &egui::Context, layer: egui::LayerId) -> bool {
    ctx.memory(|memory| memory.allows_interaction(layer))
}

/// Takes a press of `key` without Ctrl or Command, whatever Shift and Alt are, out of the input, for the list drawn in the
/// foreground area of the id `area`. False, and the press left in the input, while a dialog or the command palette is in
/// front of that area.
pub fn take_key(ctx: &egui::Context, area: &str, key: egui::Key) -> bool {
    let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::unique(area));
    in_front(ctx, layer) && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, key))
}

/// Whether a click ended outside `area`, the response of the area of a list open over the window: it closes the list. False
/// while a dialog or the command palette is in front of that area: the click is then the dialog's, or the palette's.
pub fn clicked_elsewhere(ctx: &egui::Context, area: &egui::Response) -> bool {
    let clicked = ctx.input(|input| input.pointer.any_click().then(|| input.pointer.interact_pos()).flatten());
    in_front(ctx, area.layer_id) && clicked.is_some_and(|at| !area.rect.contains(at))
}

/// The rows shown at most *(proposed)*, as the other lists: what is typed narrows them.
const SHOWN: usize = 200;

/// The source that an arm names, bare, as a command names the arm (commands.md 9.2): `voltage` for `voltage(x)`,
/// `timeout` for `timeout 1 s`.
pub fn bare(source: &str) -> &str {
    let source = source.trim();
    if source == "timeout" || is_timeout(source) {
        return "timeout";
    }
    source.split('(').next().unwrap_or(source).trim_end()
}

/// Whether an arm is the `timeout D` of its structure: `timeout` alone, or `timeout(x)`, names an element or a notifier.
fn is_timeout(arm: &str) -> bool {
    arm.trim().starts_with("timeout ")
}

/// The arm of `source` with its value, under the name `x`, numbered when `taken` holds it (N-14): `gain(x)`.
pub fn with_value(source: &str, taken: &BTreeSet<String>) -> String {
    bound(source, VALUE, taken)
}

/// The name of the value of an arm of an `events`, before its number (N-14).
const VALUE: &str = "x";

/// The arm of `source` with its value, under the name `base`, numbered when `taken` holds it (N-14).
fn bound(source: &str, base: &str, taken: &BTreeSet<String>) -> String {
    format!("{source}({})", crate::fresh(base, taken))
}

/// "With its value" of an arm of an `events` (notation 2.7): whether it has it, and the arm once that changes. None for a
/// `timeout`, which has no value.
pub(crate) fn toggled(drawing: &Drawing, arm: &str) -> Option<(bool, String)> {
    (!is_timeout(arm)).then(|| toggle(drawing, arm, VALUE))
}

/// "With its value" of the arm `_` of a `handle` (notation 2.6, #828): whether it binds the error, and the arm once
/// that changes, its error under `other`, numbered when taken (N-14). None for another arm.
pub(crate) fn toggled_other(drawing: &Drawing, arm: &str) -> Option<(bool, String)> {
    (bare(arm) == "_").then(|| toggle(drawing, arm, labcraft_diagram::OTHER))
}

/// Whether the arm `arm` binds a value, and the arm once that changes: bare, or with its value under `base`, numbered
/// when taken (N-14).
fn toggle(drawing: &Drawing, arm: &str, base: &str) -> (bool, String) {
    let source = bare(arm);
    if arm.contains('(') { (true, source.to_owned()) } else { (false, bound(source, base, &crate::signature::names_taken(drawing))) }
}

/// What an arm of an `events` can wait on, in the order of their list (notation 2.7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Control,
    Parameter,
    Notifier,
    Timeout,
}

/// An arm that an `events` can take, as its list offers it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    /// The arm, as `structure.add_arm` takes it: `gain(x)`, `stop`, `timeout 1 s`.
    pub arm: String,
    pub group: Group,
    /// The kind of a control, else the type; empty for the `timeout`.
    pub of: String,
}

/// The arms that the `events` `placed` can take (notation 2.7): what has none yet, each with its value but for a button
/// that is not `held`, then `timeout 1 s` when it has no `timeout`. None for another structure.
pub(crate) fn arms_offered(drawing: &Drawing, index: &Index, placed: usize) -> Option<Vec<Offer>> {
    let taken = crate::signature::names_taken(drawing);
    let mut offers: Vec<Offer> = unarmed(drawing, index, placed, None)?
        .into_iter()
        .map(|found| Offer { arm: if found.press { found.name } else { with_value(&found.name, &taken) }, group: found.group, of: found.of })
        .collect();
    let mut arms = drawing.placed.get(placed)?.holds.iter().filter_map(|&body| drawing.bodies.get(body));
    if !arms.any(|body| is_timeout(&body.arm)) {
        offers.push(Offer { arm: FIRST_EVENT.to_owned(), group: Group::Timeout, of: String::new() });
    }
    Some(offers)
}

/// The sources that the `events` `placed` has no arm for, `but` the one of the arm whose source changes. None for another
/// structure.
pub(crate) fn unarmed(drawing: &Drawing, index: &Index, placed: usize, but: Option<&str>) -> Option<Vec<Found>> {
    let node = drawing.placed.get(placed)?;
    drawing.bodies.get(*node.holds.first()?).filter(|body| body.events)?;
    let mut armed = armed(drawing, placed);
    if let Some(arm) = but {
        armed.retain(|source| source != bare(arm));
    }
    // Not what depends on the structure, or on one that holds it: it would wait on its own output.
    let mut around = BTreeSet::from([placed]);
    let mut body = node.body;
    while let Some(owner) = drawing.bodies.get(body).and_then(|found| found.owner)
        && let Some(node) = drawing.placed.get(owner)
        && around.insert(owner)
    {
        body = node.body;
    }
    let seen = crate::frames::seen_but(drawing, node.body, &BTreeSet::from([placed]), &index.depend_on(around));
    Some(offered(drawing, &seen, &armed))
}

/// The sources of the arms of the structure `placed` that name one, bare: an arm `timeout D` names none, so that a
/// source named `timeout` keeps its place in the list.
fn armed(drawing: &Drawing, placed: usize) -> Vec<String> {
    let Some(node) = drawing.placed.get(placed) else { return Vec::new() };
    node.holds
        .iter()
        .filter_map(|&body| drawing.bodies.get(body))
        .filter(|body| !is_timeout(&body.arm))
        .map(|body| bare(&body.arm).to_owned())
        .collect()
}

/// A source that no arm names.
pub(crate) struct Found {
    pub name: String,
    group: Group,
    of: String,
    press: bool,
}

/// The sources that the list offers: the controls of the panel and the element parameters of the function, then the
/// notifiers among `seen`, the values that the frame sees; none that `armed` names.
pub(crate) fn offered(drawing: &Drawing, seen: &[Seen], armed: &[String]) -> Vec<Found> {
    let elements = drawing.nameable.iter().filter(|element| element.is_source()).map(|element| {
        let (group, of) = if element.control { (Group::Control, &element.kind) } else { (Group::Parameter, &element.ty) };
        Found { name: element.name.clone(), group, of: of.clone(), press: element.press }
    });
    let notifiers = seen.iter().filter(|value| value.ty.starts_with("notifier<")).map(|value| Found {
        name: value.name.clone(),
        group: Group::Notifier,
        of: value.ty.clone(),
        press: false,
    });
    // A set, so that a hostile panel of many controls stays linear.
    let mut met: BTreeSet<String> = armed.iter().cloned().collect();
    elements.chain(notifiers).filter(|found| met.insert(found.name.clone())).collect()
}

/// The names of these sources, as the field offers them.
pub(crate) fn names(found: Vec<Found>) -> Vec<String> {
    found.into_iter().map(|found| found.name).collect()
}

/// The list of sources under a field, and the row chosen with the arrows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Offers {
    pub names: Vec<String>,
    /// The names in lower case, once, which `rows` compares with what is typed.
    lower: Vec<String>,
    chosen: Option<usize>,
    /// The text of the field when the list last saw it: a change chooses no row, so that Enter sends what is typed.
    seen: String,
    /// The text the field opened with (the patterns of the arm whose source changes): until it changes, every row shows.
    opened: String,
}

impl Offers {
    pub fn new(names: Vec<String>) -> Offers {
        let lower = names.iter().map(|name| name.to_lowercase()).collect();
        Offers { names, lower, chosen: None, seen: String::new(), opened: String::new() }
    }

    /// The list of a field that opens with `text`, which shows every row until something else is typed.
    pub fn opened_on(mut self, text: &str) -> Offers {
        text.clone_into(&mut self.opened);
        text.clone_into(&mut self.seen);
        self
    }

    /// What the field holds now: typed since, it leaves no row chosen.
    fn follow(&mut self, text: &str) {
        if self.seen != text {
            self.chosen = None;
            text.clone_into(&mut self.seen);
        }
    }

    /// The rows for what the field holds: the names that start with its source, bare, whatever its case.
    pub fn rows(&self, text: &str) -> Vec<String> {
        let typed = if text == self.opened { String::new() } else { bare(text).to_lowercase() };
        self.names.iter().zip(&self.lower).filter(|(_, lower)| lower.starts_with(&typed)).map(|(name, _)| name.clone()).take(SHOWN).collect()
    }

    /// The keys, before the field takes them, for the list in the area `area` ([`take_key`]): the arrows choose a row, and
    /// Enter on a row chosen writes its name in `text`, Enter then not reaching the field. True when it wrote one.
    pub fn keys(&mut self, ctx: &egui::Context, area: &str, text: &mut String) -> bool {
        let key = |key: egui::Key| take_key(ctx, area, key);
        self.follow(text);
        let rows = self.rows(text);
        let (down, up) = (key(egui::Key::ArrowDown), key(egui::Key::ArrowUp));
        let count = rows.len();
        self.chosen = match (self.chosen.filter(|&at| at < count), down, up) {
            _ if count == 0 => None,
            (None, true, _) => Some(0),
            (None, _, true) => Some(count - 1),
            (Some(at), true, _) => Some((at + 1) % count),
            (Some(at), _, true) => Some(at.checked_sub(1).unwrap_or(count - 1)),
            (chosen, ..) => chosen,
        };
        let Some(name) = self.chosen.and_then(|at| rows.get(at)) else { return false };
        if !key(egui::Key::Enter) {
            return false;
        }
        name.clone_into(text);
        self.follow(text);
        true
    }

    /// The rows under the field; a click on one writes its name in `text`. True when it wrote one. With nothing to offer,
    /// a line says what to type.
    pub fn show(&mut self, ui: &mut egui::Ui, text: &mut String) -> bool {
        self.follow(text);
        let rows = self.rows(text);
        if self.names.is_empty() {
            ui.label(RichText::new(tl!("No control or notifier without an arm: type a source, or timeout 1 s")).weak().small());
            return false;
        }
        let mut written = false;
        egui::ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
            for (at, name) in rows.iter().enumerate() {
                let response = ui.selectable_label(self.chosen == Some(at), RichText::new(name).monospace());
                if self.chosen == Some(at) {
                    response.scroll_to_me(None);
                }
                if response.clicked() {
                    name.clone_into(text);
                    written = true;
                }
            }
        });
        self.follow(text);
        written
    }
}

#[cfg(test)]
mod tests {
    use super::{Offers, bare};

    /// By hand, from spec 6.5 and commands.md 9.2: an arm is named by its source alone.
    #[test]
    fn a_source_is_named_bare() {
        assert_eq!(bare("voltage(x)"), "voltage");
        assert_eq!(bare("stop"), "stop");
        assert_eq!(bare("timeout 1 s"), "timeout");
        assert_eq!(bare("timeout ?"), "timeout");
        assert_eq!(bare(" quit (asked)"), "quit");
        // A notifier named `timeout_hit` is not the `timeout`.
        assert_eq!(bare("timeout_hit(x)"), "timeout_hit");
    }

    /// The rows hold the names that start with what is typed, before its `(`.
    #[test]
    fn the_rows_follow_what_is_typed() {
        let offers = Offers::new(vec!["voltage".to_owned(), "stop".to_owned(), "setpoint".to_owned()]);
        assert_eq!(offers.rows(""), ["voltage", "stop", "setpoint"]);
        assert_eq!(offers.rows("s"), ["stop", "setpoint"]);
        assert_eq!(offers.rows("Volt"), ["voltage"]);
        assert_eq!(offers.rows("voltage(x)"), ["voltage"]);
        assert!(offers.rows("timeout 1 s").is_empty());
        // A field that opens on the patterns of an arm shows every row until something else is typed.
        let opened = offers.clone().opened_on("voltage(v)");
        assert_eq!(opened.rows("voltage(v)"), ["voltage", "stop", "setpoint"]);
        assert_eq!(opened.rows("st"), ["stop"]);
    }
}
