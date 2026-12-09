//! The sources of an `events` (spec 6.5, notation 2.6): the list under the field where a source is typed, when the
//! structure is made ("Surround with ▸ `events`", quick insertion) and when an arm is added or its source changed ("Add
//! arm…", the `+` after its tabs, a double-click on a tab). It holds the controls of the panel of the function and its
//! element parameters, in their order, then the notifiers that the frame sees, each only while no arm names it; a
//! `timeout` is typed. The arrows choose a row, and Enter on it or a click writes its name, bare, the field staying open
//! for `(x)`; Enter with no row chosen sends what the field holds (decisions of the owner, 2026-12-09).

use std::collections::BTreeSet;

use egui::RichText;
use labcraft_diagram::Drawing;

use crate::frames::Seen;

/// The keys that the field of a source keeps while it has the focus: the arrows, as a text edit does, from the frame it
/// takes the focus, so that the arrows that choose a row never move the focus onto the rows.
pub const ARROWS: egui::EventFilter = egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, tab: false, escape: false };

/// The rows shown at most *(proposed)*, as the other lists: what is typed narrows them.
const SHOWN: usize = 200;

/// The source that an arm names, bare, as a command names the arm (commands.md 9.2): `voltage` for `voltage(x)`,
/// `timeout` for `timeout 1 s`.
pub fn bare(source: &str) -> &str {
    let source = source.trim();
    if source == "timeout" || source.starts_with("timeout ") {
        return "timeout";
    }
    source.split('(').next().unwrap_or(source).trim_end()
}

/// The sources of the arms of the structure `placed` that name one, bare: an arm `timeout D` names none, so that a
/// source named `timeout` keeps its place in the list.
pub(crate) fn armed(drawing: &Drawing, placed: usize) -> Vec<String> {
    let Some(node) = drawing.placed.get(placed) else { return Vec::new() };
    node.holds
        .iter()
        .filter_map(|&body| drawing.bodies.get(body))
        .filter(|body| !body.arm.trim().starts_with("timeout "))
        .map(|body| bare(&body.arm).to_owned())
        .collect()
}

/// The sources that the list offers: the controls of the panel and the element parameters of the function, then the
/// notifiers among `seen`, the values that the frame sees; none that `armed` names.
pub(crate) fn offered(drawing: &Drawing, seen: &[Seen], armed: &[String]) -> Vec<String> {
    let elements = drawing.nameable.iter().filter(|element| element.control || element.kind.is_empty()).map(|element| element.name.clone());
    let notifiers = seen.iter().filter(|value| value.ty.starts_with("notifier<")).map(|value| value.name.clone());
    // A set, so that a hostile panel of many controls stays linear.
    let mut met: BTreeSet<String> = armed.iter().cloned().collect();
    elements.chain(notifiers).filter(|name| met.insert(name.clone())).collect()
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

    /// The keys, before the field takes them: the arrows choose a row, and Enter on a row chosen writes its name in
    /// `text`, Enter then not reaching the field. True when it wrote one.
    pub fn keys(&mut self, ctx: &egui::Context, text: &mut String) -> bool {
        self.follow(text);
        let rows = self.rows(text);
        let (down, up) = ctx.input_mut(|input| {
            (input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown), input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp))
        });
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
        if !ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Enter)) {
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
            ui.label(RichText::new("No control or notifier without an arm: type a source, or timeout 1 s").weak().small());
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
