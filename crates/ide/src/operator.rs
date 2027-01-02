//! The operator window (ide.md 9; commands.md 9.9): the panel of a function for the one who runs a test, a window of the run
//! and not of a tab. The session holds whether it is open and of which function (`view.operator_window`,
//! `view.close_operator_window`), and gives its panel at its starting values; the window holds what the operator set.
//!
//! **The values of the controls** (decisions of the owner, 2026-12-05) are the window's, never written to the file. Before a
//! run, the operator sets a `numeric`, a `text_box`, a `switch` or a `dropdown`; a `button` is operated only while a run goes.
//! `Run` gives `run.start` the value of each control but a `button` as `panel`, and the session splits them (commands.md
//! 6.4): a control that is an input gives its argument, another one is set at 0 s where it is not at its starting value, and
//! a `button` that is an input is given released. After the run, each control keeps its last value, the operator's or the run's, so that
//! `Run` again runs with the same settings; the indicators start again empty with each run.
//!
//! What it shows, element by element, the last of these that has a value: its starting value; the value it was given at the
//! start of the last run; the value of the last run (`run.panel`); the value the operator set since the last run started.

use std::collections::HashMap;
use std::sync::Arc;

use kit_i18n::{Said, says};
use labcraft_engine::view::Listed;
use labcraft_panel::{Act, Element};
use serde_json::{Map, Value};

use crate::panel_values::PanelValues;

/// The kind of a control that only a run takes: pressed while it goes.
const BUTTON: &str = "button";

/// What the window holds of the operator window, beside what the session publishes.
#[derive(Default)]
pub struct OperatorWindow {
    /// The function shown: what is held below is of it.
    function: Option<String>,
    /// Which opening of the window by the session it is: a rename of the function leaves it.
    opened: Option<u64>,
    /// By control, the value the operator set since the last run started.
    set: HashMap<String, Value>,
    /// By control, the value it was given at the start of the last run, or the last value of a run whose values went.
    given: HashMap<String, Value>,
    /// The run whose values of the controls are older than `given`: the one shown when `Run` was pressed.
    stale: Option<String>,
    /// The count of the calls that brought it to the front, as the session published it last.
    pub raised: u64,
    /// How many of the renames of this opening (`engine::view::Operator::renamed`) the values followed.
    followed: usize,
    /// What the panel draws, with the state of a gesture in progress.
    pub pane: labcraft_panel::Panel,
    /// Why the last value set was refused: the bar says it until the operator changes a value or a run starts (ide.md 9).
    refusal: Option<Said>,
    /// At the frame before, a value was typed and not entered yet.
    typing: bool,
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
    pub fn said(&self) -> Said {
        match self {
            Missing::NoElement(input) => says!("Run: the input `{input}` has no default and no element on the panel", input),
            Missing::NotSet(input) => says!("Run: set `{input}` first: it has no default", input),
        }
    }
}

impl OperatorWindow {
    /// The window shows `function`, since the session `opened` it: another opening starts with nothing set, and a
    /// function renamed keeps what was. Whether it is another opening.
    pub fn follow(&mut self, opened: u64, function: &str) -> bool {
        let another = self.opened != Some(opened);
        if another {
            *self = OperatorWindow { open: self.open, opened: Some(opened), ..OperatorWindow::default() };
        }
        if !self.is_of(function) {
            self.function = Some(function.to_owned());
        }
        another
    }

    /// Whether the window is open on `function`.
    pub fn is_of(&self, function: &str) -> bool {
        self.function.as_deref() == Some(function)
    }

    /// A value was refused: `why` is said in the bar.
    pub fn refuse(&mut self, why: Said) {
        self.refusal = Some(why);
    }

    /// Why the last value was refused, while the bar says it.
    pub fn refusal(&self) -> Option<&Said> {
        self.refusal.as_ref()
    }

    /// The operator changes a value, or a run starts: what was refused is past.
    pub fn take_back_refusal(&mut self) {
        self.refusal = None;
    }

    /// Whether a value is typed and not entered yet at this frame: to start typing one changes a value.
    pub fn follow_typing(&mut self, elements: &[Element]) {
        let typing = self.pane.pending(elements).is_some();
        if typing && !self.typing {
            self.take_back_refusal();
        }
        self.typing = typing;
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

    /// What was set and given follows the elements renamed since the last frame, one after the other: an element
    /// that takes a name left free does not take the value of the one that had it.
    pub fn follow_renames(&mut self, renamed: &[(String, String)]) {
        let new = renamed.get(self.followed..).unwrap_or_default();
        if new.is_empty() {
            return;
        }
        for (from, to) in new {
            for values in [&mut self.set, &mut self.given] {
                match values.remove(from) {
                    Some(value) => values.insert(to.clone(), value),
                    None => values.remove(to),
                };
            }
        }
        self.followed = renamed.len();
        self.revision = self.revision.wrapping_add(1);
    }

    /// A control operated while no run of the function goes: its value is the window's until the next run. A `button` is
    /// for a run only.
    pub fn operate(&mut self, elements: &[Element], element: &str, act: Act) {
        let Act::Set(value) = act else { return };
        if elements.iter().any(|shown| shown.name == element && shown.control && shown.kind != BUTTON) {
            self.set.insert(element.to_owned(), value);
            self.take_back_refusal();
            self.revision = self.revision.wrapping_add(1);
        }
    }

    /// The first input that keeps `Run` greyed, in the order of the signature: one with no default that no control gives,
    /// or whose control is not set yet (decision 25 of 0.6.0). `values`, the run of the function, whose controls count as set, and `typed`, the control with a value typed that
    /// is not entered yet (#613).
    pub fn missing(&self, listed: &Listed, elements: &[Element], values: Option<&PanelValues>, typed: Option<&str>) -> Option<Missing> {
        listed.needs.iter().find_map(|input| {
            let element = elements.iter().find(|element| element.name == *input && element.control);
            let Some(element) = element else { return Some(Missing::NoElement(input.clone())) };
            // A button is given released (decision of the owner, 2026-12-05): set only during a run.
            if element.kind == BUTTON {
                return None;
            }
            let set = typed == Some(input.as_str())
                || self.set.contains_key(input)
                || self.given.contains_key(input)
                || values.is_some_and(|values| values.value(input).is_some());
            (!set).then(|| Missing::NotSet(input.clone()))
        })
    }

    /// What `Run` gives `run.start` as `panel`, from `shown`, the elements as the window shows them: the value of each control
    /// but a `button`, which only a run takes, and which the session gives released when it is an input. The session splits
    /// them into arguments and settings (commands.md 6.4). What it gives becomes what the controls show until the run
    /// answers; what the operator set is given.
    pub fn start(&mut self, shown: &[Element], run: Option<&str>) -> Map<String, Value> {
        let mut panel = Map::new();
        self.given.clear();
        self.stale = run.map(str::to_owned);
        for element in shown.iter().filter(|element| element.control && element.kind != BUTTON) {
            let Some(value) = &element.value else { continue };
            panel.insert(element.name.clone(), value.clone());
            self.given.insert(element.name.clone(), value.clone());
        }
        self.set.clear();
        self.revision = self.revision.wrapping_add(1);
        panel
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
    use craft_behavior::{Monitor, MonitorKey};
    use serde_json::json;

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
            unit: None,
            variants: Arc::from(Vec::<String>::new()),
            kinds: Arc::from(Vec::<String>::new()),
            ty: None,
            shows: false,
            heard: false,
            terminal: Vec::new(),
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
            defaults: Vec::new(),
            misread: None,
            refused: None,
            external: false,
            live: true,
            panel: true,
            sha: None,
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
        window.follow(1, "soak");
        let panel = panel();
        let shown = window.elements(&panel, 0, None);
        assert_eq!(window.missing(&listed(&["volts", "cycles"], &["cycles"]), &shown, None, None), Some(Missing::NotSet("cycles".to_owned())));
        assert_eq!(window.missing(&listed(&["volts", "count"], &["count"]), &shown, None, None), Some(Missing::NoElement("count".to_owned())));
        window.operate(&shown, "cycles", Act::Set(json!(3)));
        let shown = window.elements(&panel, 0, None);
        assert_eq!(window.missing(&listed(&["volts", "cycles"], &["cycles"]), &shown, None, None), None);
        // A button that is an input with no default never greys `Run` (decision of the owner, 2026-12-05): the session gives it
        // released, so `Run` does not give it.
        let stop = listed(&["stop"], &["stop"]);
        assert_eq!(window.missing(&stop, &shown, None, None), None);
        assert!(!window.start(&shown, None).contains_key("stop"));
    }

    /// `Run` gives the value of each control as the window shows it, which the session splits (commands.md 6.4); a button and
    /// an indicator give nothing, and a button is not set before a run. Worked out by hand from ide.md 9.
    #[test]
    fn run_gives_the_values_of_the_controls() {
        let mut window = OperatorWindow::default();
        window.follow(1, "soak");
        let panel = panel();
        let shown = window.elements(&panel, 0, None);
        window.operate(&shown, "cycles", Act::Set(json!(3)));
        window.operate(&shown, "fast", Act::Set(json!(true)));
        window.operate(&shown, "stop", Act::Press);
        window.operate(&shown, "stop", Act::Set(json!(true)));
        window.operate(&shown, "current", Act::Set(json!(9.0)));
        let shown = window.elements(&panel, 0, None);
        let given = window.start(&shown, None);
        assert_eq!(Value::Object(given), json!({ "volts": 5.0, "cycles": 3, "fast": true }));
        // What was given shows until the run answers; a function shown again starts with nothing set.
        let shown = window.elements(&panel, 0, None);
        assert_eq!(
            shown.iter().map(|element| element.value.clone().unwrap_or_default()).collect::<Vec<_>>(),
            [json!(5.0), json!(3), json!(true), json!(false), json!(0.0)]
        );
        let given = window.start(&shown, None);
        assert_eq!(Value::Object(given), json!({ "volts": 5.0, "cycles": 3, "fast": true }), "Run again: the same settings");
        window.follow(2, "other");
        assert_eq!(window.elements(&panel, 0, None)[1].value, Some(json!(0)));
    }

    /// Where the operator window (720 × 520) opens when it was left at 2100, 600 on a monitor at 1920, 0 and only the one
    /// at 0, 0 (1920 × 1080 pixels at scale 1, the taskbar over its last 40) is listed: kept at y = 600 it would reach
    /// under the taskbar.
    fn placed_with(system: Arc<dyn craft_window::system::WindowSystem>) -> egui::Rect {
        use craft_behavior::placement::Placement;
        let ctx = egui::Context::default();
        let spec = craft_ui_contract::InstallSpec::new(craft_host::target::ShellInfo::default(), system);
        assert!(craft_ui_contract::runtime::install(&ctx, spec).is_ok());
        let mut saved = Placement::new([720.0, 520.0], 1.0);
        saved.normal.pos = [2100.0, 600.0];
        saved.position_px = Some([2100, 600]);
        saved.monitor = Some(MonitorKey::new("second", [1920, 1080]));
        place(&ctx, Some(&saved))
    }

    /// #638: a window left on a monitor that is no longer connected opens on one that is, in the part the taskbar leaves
    /// free; a platform that lists no monitor keeps it where it was left, off every screen.
    #[test]
    fn a_window_left_on_a_monitor_gone_opens_on_one_connected() {
        let first = Monitor::new(MonitorKey::new("first", [1920, 1080]), [0, 0], [1920, 1080], 1.0).with_work_px([0, 0], [1920, 1040]);
        let listing = craft_window::system::FakeSystem::new();
        listing.set_monitors(vec![first]);
        let rect = placed_with(Arc::new(listing));
        let free = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1920.0, 1040.0));
        assert!(free.contains_rect(rect), "{rect:?}");
        assert_eq!(rect.size(), egui::vec2(720.0, 520.0));
        let rect = placed_with(Arc::new(craft_window::system::NoWindows));
        assert_eq!(rect.min, egui::pos2(2100.0, 600.0));
    }
}
