//! The operator window (ide.md 9; commands.md 9.9): the panel of a function for the one who runs a test, a window of the run
//! and not of a tab. The session holds whether it is open and of which function (`view.operator_window`,
//! `view.close_operator_window`), and gives its panel at its starting values; the window holds what the operator set.
//!
//! **The values of the controls** (decisions of the owner, 2026-12-05) are the window's, never written to the file. Before a
//! run, the operator sets a `numeric`, a `text_box`, a `switch` or a `dropdown`; a `button` is operated only while a run goes.
//! `Run` gives each control that is an input as an argument, and each other control whose value is not its starting value as
//! a `set` at 0 s (commands.md 6.4). After the run, each control keeps its last value, the operator's or the run's, so that
//! `Run` again runs with the same settings; the indicators start again empty with each run.
//!
//! What it shows, element by element, the last of these that has a value: its starting value; the value it was given at the
//! start of the last run; the value of the last run (`run.panel`); the value the operator set since the last run started.

use std::collections::HashMap;
use std::sync::Arc;

use labcraft_engine::view::Listed;
use labcraft_panel::{Act, Element};
use serde_json::{Map, Value, json};

use crate::panel_values::PanelValues;

/// The kind of a control that only a run takes: pressed while it goes.
const BUTTON: &str = "button";

/// What the window holds of the operator window, beside what the session publishes.
#[derive(Default)]
pub struct OperatorWindow {
    /// The function shown: what is held below is of it.
    function: Option<String>,
    /// By control, the value the operator set since the last run started.
    set: HashMap<String, Value>,
    /// By control, the value it was given at the start of the last run, or the last value of a run whose values went.
    given: HashMap<String, Value>,
    /// The run whose values of the controls are older than `given`: the one shown when `Run` was pressed.
    stale: Option<String>,
    /// The count of the calls that brought it to the front, as the session published it last.
    pub raised: u64,
    /// What the panel draws, with the state of a gesture in progress.
    pub pane: labcraft_panel::Panel,
    /// The elements merged last, and what they were merged from: merged again only when it changes, so that a `chart` of
    /// 100,000 values is not copied at each frame.
    merged: Option<(Merged, Arc<[Element]>)>,
    /// Counts the changes of `set` and `given`.
    revision: u64,
    /// The window of the system was open at the frame before: it opens at its place only once.
    pub open: bool,
}

/// What the merged elements come from: the panel published, the answers of the run taken, and the values of the window.
#[derive(Clone, PartialEq)]
struct Merged {
    generation: u64,
    run: Option<(String, u64)>,
    revision: u64,
}

/// Why `Run` is greyed in the operator window, besides what greys it in every window: an input that no control gives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Missing {
    /// An input with no default and no element on the panel: no operator can give it.
    NoElement(String),
    /// An input with no default whose control the operator has not set yet.
    NotSet(String),
}

impl Missing {
    /// What the bar says of it.
    pub fn said(&self) -> String {
        match self {
            Missing::NoElement(input) => format!("Run: the input `{input}` has no default and no element on the panel"),
            Missing::NotSet(input) => format!("Run: set `{input}` first: it has no default"),
        }
    }
}

impl OperatorWindow {
    /// The window shows `function`: another function starts with nothing set. Whether it is another.
    pub fn follow(&mut self, function: &str) -> bool {
        if self.function.as_deref() == Some(function) {
            return false;
        }
        *self = OperatorWindow { open: self.open, ..OperatorWindow::default() };
        self.function = Some(function.to_owned());
        true
    }

    /// The window is closed: what the operator set goes with it.
    pub fn close(&mut self) {
        *self = OperatorWindow::default();
    }

    /// The elements as the window shows them: `panel`, at its starting values, of this `generation`, under the values of
    /// `values`, the run of its function, and those of the window (module documentation).
    pub fn elements(&mut self, panel: &[Element], generation: u64, values: Option<&PanelValues>) -> Arc<[Element]> {
        let key = Merged { generation, run: values.map(|values| (values.run.clone(), values.generation)), revision: self.revision };
        if let Some((merged_from, merged)) = &self.merged
            && *merged_from == key
        {
            return merged.clone();
        }
        let merged: Arc<[Element]> = panel
            .iter()
            .map(|element| {
                let mut element = element.clone();
                if let Some(value) = self.given.get(&element.name) {
                    element.value = Some(value.clone());
                    element.text = None;
                }
                // The controls of the run shown when `Run` was pressed gave way to what it gave.
                let values = values.filter(|values| !(element.control && self.stale.as_ref() == Some(&values.run)));
                if let Some(value) = values.and_then(|values| values.value(&element.name)) {
                    element.value = Some(value.clone());
                    element.text = values.and_then(|values| values.text(&element.name)).map(str::to_owned);
                }
                if let Some(value) = self.set.get(&element.name) {
                    element.value = Some(value.clone());
                    element.text = None;
                }
                element
            })
            .collect();
        self.merged = Some((key, merged.clone()));
        merged
    }

    /// The values of a run of the function go: each control keeps its last value, as the window showed it (decision 80).
    pub fn keep(&mut self, values: &PanelValues) {
        if self.function.as_deref() != Some(values.function.as_str()) || self.stale.as_ref() == Some(&values.run) {
            return;
        }
        let Some((_, merged)) = &self.merged else { return };
        for element in merged.iter().filter(|element| element.control && element.kind != BUTTON) {
            if let Some(value) = values.value(&element.name) {
                self.given.insert(element.name.clone(), value.clone());
            }
        }
        self.revision = self.revision.wrapping_add(1);
    }

    /// A control operated while no run of the function goes: its value is the window's until the next run. A `button` is
    /// for a run only.
    pub fn operate(&mut self, elements: &[Element], element: &str, act: Act) {
        let Act::Set(value) = act else { return };
        if elements.iter().any(|shown| shown.name == element && shown.control && shown.kind != BUTTON) {
            self.set.insert(element.to_owned(), value);
            self.revision = self.revision.wrapping_add(1);
        }
    }

    /// The first input that keeps `Run` greyed, in the order of the signature: one with no default that no control gives,
    /// or whose control is not set yet (decision 25 of 0.6.0). `values`, the run of the function, whose controls count as set.
    pub fn missing(&self, listed: &Listed, elements: &[Element], values: Option<&PanelValues>) -> Option<Missing> {
        listed.needs.iter().find_map(|input| {
            let element = elements.iter().find(|element| element.name == *input && element.control);
            let Some(element) = element else { return Some(Missing::NoElement(input.clone())) };
            // A button is given released (decision of the owner, 2026-12-05): set only during a run.
            if element.kind == BUTTON {
                return None;
            }
            let set = self.set.contains_key(input) || self.given.contains_key(input) || values.is_some_and(|values| values.value(input).is_some());
            (!set).then(|| Missing::NotSet(input.clone()))
        })
    }

    /// What `Run` gives `run.start`, from `shown`, the elements as the window shows them, and `panel`, at their starting
    /// values: the arguments of the inputs that a control gives, and each other control set away from its starting value, at
    /// 0 s. What it gives becomes what the controls show until the run answers; what the operator set is given.
    pub fn start(&mut self, listed: &Listed, shown: &[Element], panel: &[Element], run: Option<&str>) -> (Map<String, Value>, Vec<Value>) {
        let mut args = Map::new();
        let mut set = Vec::new();
        self.given.clear();
        self.stale = run.map(str::to_owned);
        for element in shown.iter().filter(|element| element.control) {
            // A button that is an input is given released, as it is at rest; another is the run's alone.
            if element.kind == BUTTON {
                if listed.inputs.contains(&element.name) {
                    args.insert(element.name.clone(), element.value.clone().unwrap_or(Value::Bool(false)));
                }
                continue;
            }
            let Some(value) = &element.value else { continue };
            if listed.inputs.contains(&element.name) {
                args.insert(element.name.clone(), value.clone());
            } else if panel.iter().find(|start| start.name == element.name).and_then(|start| start.value.as_ref()) != Some(value) {
                set.push(json!({ "element": element.name, "value": value, "at": "0 s" }));
            } else {
                continue;
            }
            self.given.insert(element.name.clone(), value.clone());
        }
        self.set.clear();
        self.revision = self.revision.wrapping_add(1);
        (args, set)
    }
}

/// Where the operator window opens the first time, in the window of the project, in points.
const FIRST_RECT: egui::Rect = egui::Rect { min: egui::pos2(80.0, 60.0), max: egui::pos2(800.0, 580.0) };

/// Where the operator window opens on the desktop, in desktop points: where the user left it, on the monitors connected now,
/// else on the monitor of the window of the project, as a detached window opens.
pub fn place(ctx: &egui::Context, saved: Option<&craft_behavior::placement::Placement>) -> egui::Rect {
    let mut window = craft_behavior::dock::Floating::<()>::single(0, Vec::new(), 0, FIRST_RECT);
    window.native = saved.cloned();
    craft_ui_panels::docking::native::restore(ctx, &window)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn element(name: &str, kind: &str, control: bool, value: Value) -> Element {
        Element {
            name: name.to_owned(),
            kind: kind.to_owned(),
            control,
            arguments: Vec::new(),
            place: labcraft_types::panel::Rect { x: 0, y: 0, size: labcraft_types::panel::Size { width: 144, height: 48 } },
            fixed: false,
            value: Some(value),
            text: None,
            variants: Arc::from(Vec::<String>::new()),
            kinds: Arc::from(Vec::<String>::new()),
        }
    }

    fn listed(inputs: &[&str], needs: &[&str]) -> Listed {
        Listed {
            function: "soak".to_owned(),
            file: "soak.lcf".to_owned(),
            drawable: true,
            errors: 0,
            warnings: 0,
            needs: needs.iter().map(|name| (*name).to_owned()).collect(),
            inputs: inputs.iter().map(|name| (*name).to_owned()).collect(),
            external: false,
            live: true,
        }
    }

    /// The panel of the example: an input with a default, one without, a live control, a button and an indicator.
    fn panel() -> Arc<[Element]> {
        Arc::from(vec![
            element("volts", "numeric", true, json!(5.0)),
            element("cycles", "numeric", true, json!(0)),
            element("fast", "switch", true, json!(false)),
            element("stop", "button", true, json!(false)),
            element("current", "numeric", false, json!(0.0)),
        ])
    }

    /// ide.md 9 and decision 25 of 0.6.0: an input with no default must be set before `Run`; one with no element can never be.
    #[test]
    fn run_waits_for_each_input_with_no_default() {
        let mut window = OperatorWindow::default();
        window.follow("soak");
        let panel = panel();
        let shown = window.elements(&panel, 0, None);
        assert_eq!(window.missing(&listed(&["volts", "cycles"], &["cycles"]), &shown, None), Some(Missing::NotSet("cycles".to_owned())));
        assert_eq!(window.missing(&listed(&["volts", "count"], &["count"]), &shown, None), Some(Missing::NoElement("count".to_owned())));
        window.operate(&shown, "cycles", Act::Set(json!(3)));
        let shown = window.elements(&panel, 0, None);
        assert_eq!(window.missing(&listed(&["volts", "cycles"], &["cycles"]), &shown, None), None);
        // A button that is an input with no default is given released (decision of the owner, 2026-12-05).
        let stop = listed(&["stop"], &["stop"]);
        assert_eq!(window.missing(&stop, &shown, None), None);
        assert_eq!(Value::Object(window.start(&stop, &shown, &panel, None).0), json!({ "stop": false }));
    }

    /// The arguments come from the controls that are inputs, a live control set away from its start from `set` at 0 s; a
    /// button and an indicator give nothing, and a button is not set before a run. Worked out by hand from commands.md 6.4.
    #[test]
    fn run_gives_the_inputs_as_arguments_and_the_other_controls_at_0_s() {
        let mut window = OperatorWindow::default();
        window.follow("soak");
        let panel = panel();
        let shown = window.elements(&panel, 0, None);
        window.operate(&shown, "cycles", Act::Set(json!(3)));
        window.operate(&shown, "fast", Act::Set(json!(true)));
        window.operate(&shown, "stop", Act::Press);
        window.operate(&shown, "stop", Act::Set(json!(true)));
        window.operate(&shown, "current", Act::Set(json!(9.0)));
        let shown = window.elements(&panel, 0, None);
        let (args, set) = window.start(&listed(&["volts", "cycles"], &["cycles"]), &shown, &panel, None);
        assert_eq!(Value::Object(args), json!({ "volts": 5.0, "cycles": 3 }));
        assert_eq!(set, [json!({ "element": "fast", "value": true, "at": "0 s" })]);
        // What was given shows until the run answers; a function shown again starts with nothing set.
        let shown = window.elements(&panel, 0, None);
        assert_eq!(
            shown.iter().map(|element| element.value.clone().unwrap_or_default()).collect::<Vec<_>>(),
            [json!(5.0), json!(3), json!(true), json!(false), json!(0.0)]
        );
        let (args, set) = window.start(&listed(&["volts", "cycles"], &["cycles"]), &shown, &panel, None);
        assert_eq!((Value::Object(args), set.len()), (json!({ "volts": 5.0, "cycles": 3 }), 1), "Run again: the same settings");
        window.follow("other");
        assert_eq!(window.elements(&panel, 0, None)[1].value, Some(json!(0)));
    }
}
