//! A panel shown by `egui_kittest`, in Inter, the face of the panels of the window (architecture 11.5).

#![allow(dead_code)]

use std::sync::Arc;

use egui::accesskit::Role;
use egui::{FontData, FontDefinitions, FontFamily};
use egui_kittest::kittest::{By, Queryable};
use egui_kittest::{Harness, HarnessBuilder, Node};
use labcraft_panel::{Element, Intent, Panel, Theme};
use labcraft_types::panel::{Rect, Size};
use serde_json::Value;

static INTER: &[u8] = include_bytes!("../../../../assets/fonts/Inter-Regular.ttf");

pub struct State {
    pub panel: Panel,
    pub elements: Vec<Element>,
    pub intents: Vec<Intent>,
    pub theme: Theme,
    pub operable: bool,
}

/// An element at its default size, or at 144 by 48 for a kind that the table does not hold.
pub fn element(name: &str, kind: &str, control: bool, (x, y): (i64, i64), value: Option<Value>) -> Element {
    let size = labcraft_types::panel::kind(kind).map_or(Size { width: 144, height: 48 }, |kind| kind.size);
    Element {
        name: name.to_owned(),
        kind: kind.to_owned(),
        control,
        arguments: Vec::new(),
        place: Rect { x, y, size },
        value,
        text: None,
        unit: None,
        variants: Arc::from([]),
        kinds: Arc::from([]),
        ty: None,
        shows: false,
        heard: false,
        fixed: false,
    }
}

pub fn with(mut element: Element, argument: &str, value: &str) -> Element {
    element.arguments.push((argument.to_owned(), value.to_owned()));
    element
}

pub fn context() -> egui::Context {
    let ctx = egui::Context::default();
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert("inter".to_owned(), Arc::new(FontData::from_static(INTER)));
    fonts.families.insert(FontFamily::Proportional, vec!["inter".to_owned()]);
    fonts.families.insert(FontFamily::Monospace, vec!["inter".to_owned()]);
    ctx.set_fonts(fonts);
    ctx
}

pub fn builder(elements: &[Element]) -> HarnessBuilder<State> {
    // The harness puts 8 around what it shows.
    let (size, _) = labcraft_panel::size(elements);
    Harness::builder().with_size(size + egui::vec2(16.0, 16.0)).with_context(context()).with_pixels_per_point(1.0)
}

pub fn harness(builder: HarnessBuilder<State>, elements: Vec<Element>, theme: Theme, operable: bool) -> Harness<'static, State> {
    let mut harness = builder.build_ui_state(
        |ui, state: &mut State| {
            let intents = state.panel.show(ui, &state.elements, state.theme, state.operable);
            state.intents.extend(intents);
        },
        State { panel: Panel::default(), elements, intents: Vec::new(), theme, operable },
    );
    harness.run_steps(2);
    harness
}

/// The intents asked since the last call.
pub fn taken(harness: &mut Harness<'_, State>) -> Vec<Intent> {
    std::mem::take(&mut harness.state_mut().intents)
}

/// The node of an element, by its name in the AccessKit tree: its label, which a node of the role `Label` holds too.
pub fn named<'t>(harness: &'t Harness<'_, State>, label: &str) -> Node<'t> {
    let label = label.to_owned();
    harness.get(By::new().predicate(move |node| node.label().as_deref() == Some(label.as_str())))
}

/// The node of an element of this role and this name.
pub fn named_as<'t>(harness: &'t Harness<'_, State>, role: Role, label: &str) -> Node<'t> {
    let label = label.to_owned();
    harness.get(By::new().role(role).predicate(move |node| node.label().as_deref() == Some(label.as_str())))
}
