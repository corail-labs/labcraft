//! Scenario 8, point 2 (`docs/acceptance-0.6.0.md`): a snapshot of each kind, as control and indicator where it is both, in
//! the light and the dark theme, at rest and with a value, against its reference image in `tests/snapshots/`. Compared under
//! Linux only, where the CI renders them in software (the fonts and the rasterizers of the other systems differ), and only
//! with `LABCRAFT_PANEL_SNAPSHOTS=1`, which the CI sets: the references are those of lavapipe (`mesa-vulkan-drivers`), which
//! a machine without it, or with another Vulkan, does not render alike. A test
//! never writes a reference: `UPDATE_SNAPSHOTS=1` makes them, and the owner looks at each before it is kept (architecture
//! 13.6).
//!
//! With `LABCRAFT_PANEL_SHOT` set to a folder, on any system, the same images are rendered there too, for a person to look
//! at, never compared.

mod common;

use common::{element, with};
use labcraft_panel::{Element, Theme};
use serde_json::{Value, json};

/// An element at another size than that of its kind.
fn sized(mut element: Element, (width, height): (i64, i64)) -> Element {
    element.place.size = labcraft_types::panel::Size { width, height };
    element
}

/// The history of a `chart`: 200 values of a voltage that rises and swings, in volts; with `two`, each value set is a row
/// per curve, the second the first halved and shifted.
fn history(two: bool) -> Value {
    let voltage = |i: usize| {
        let t = i as f64 / 200.0;
        ((228.0 + 4.0 * t + 1.5 * (t * 25.0).sin()) * 100.0).round() / 100.0
    };
    Value::Array(
        (0..200)
            .map(|i| if two { json!([[voltage(i)], [(voltage(i) - 228.0) / 2.0 + 229.0]]) } else { json!(format!("{} V", voltage(i))) })
            .collect(),
    )
}

/// A `graph` of a struct: a sweep of 0 to 10 V, the current through a diode and a resistor, each named with its unit.
fn sweep() -> Value {
    let volts: Vec<f64> = (0..=50).map(|i| f64::from(i) / 5.0).collect();
    let diode: Vec<Value> = volts.iter().map(|v| json!(format!("{} mA", ((((v - 8.0) / 0.6).exp()) * 1000.0).round() / 1000.0))).collect();
    let resistor: Vec<Value> = volts.iter().map(|v| json!(format!("{} mA", (v * 2.0 * 1000.0).round() / 1000.0))).collect();
    let volts: Vec<Value> = volts.iter().map(|v| json!(format!("{v:?} V"))).collect();
    json!({ "voltage": volts, "diode": diode, "resistor": resistor })
}

/// A `dropdown` of the modes of a supply, as `run.panel` names its variants.
fn modes(element: Element) -> Element {
    Element { variants: ["Mode.Off", "Mode.Standby", "Mode.Constant_voltage", "Mode.Constant_current"].map(str::to_owned).to_vec(), ..element }
}

/// An error of a timeout, with an overload merged into it (spec 7.4).
fn timeout() -> Value {
    json!({
        "category": "io.timeout", "code": -1073807339, "message": "no answer to `MEAS:VOLT:DC?` within 2 s", "origin": {},
        "others": [{ "category": "dmm.overload", "code": 0, "message": "", "origin": {}, "others": [] }]
    })
}

/// Each kind, as control and as indicator where it is both, with the value it shows; a case whose name ends in `-open` is
/// shown with its list open.
fn cases() -> Vec<(&'static str, Element, Value)> {
    vec![
        ("numeric-control", with(element("voltage", "numeric", true, (0, 0), None), "label", "Voltage"), json!("230.03 V")),
        ("numeric-indicator", element("current", "numeric", false, (0, 0), None), json!("-0.0015 A")),
        ("text_box-control", element("command", "text_box", true, (0, 0), None), json!("MEAS:VOLT:DC?")),
        ("text_box-indicator", element("identity", "text_box", false, (0, 0), None), json!("A very long answer that is cut")),
        ("button-control", with(element("stop", "button", true, (0, 0), None), "label", "Stop"), json!(true)),
        ("switch-control", element("output", "switch", true, (0, 0), None), json!(true)),
        ("switch-indicator", element("enabled", "switch", false, (0, 0), None), json!(true)),
        ("led-indicator", element("limit", "led", false, (0, 0), None), json!(true)),
        ("led-indicator-enum", element("verdict", "led", false, (0, 0), None), json!("Verdict.Pass")),
        ("chart-indicator", with(element("live_voltage", "chart", false, (0, 0), None), "history", "200"), history(false)),
        ("chart-indicator-curves", with(element("rails", "chart", false, (0, 0), None), "history", "200"), history(true)),
        ("graph-indicator", element("sweep", "graph", false, (0, 0), None), sweep()),
        (
            "graph-indicator-rows",
            element("response", "graph", false, (0, 0), None),
            json!([[0, 1, 2, 3, 4, 5, 6], [0, 0.8, 0.95, 1.0, 0.97, 1.0, 1.0]]),
        ),
        ("chart-indicator-least", sized(with(element("live_voltage", "chart", false, (0, 0), None), "history", "200"), (120, 96)), history(false)),
        ("graph-indicator-least", sized(element("sweep", "graph", false, (0, 0), None), (120, 96)), sweep()),
        ("dropdown-control", modes(with(element("mode", "dropdown", true, (0, 0), None), "label", "Mode")), json!("Mode.Constant_voltage")),
        ("dropdown-indicator", modes(element("state", "dropdown", false, (0, 0), None)), json!("Mode.Standby")),
        ("dropdown-control-least", sized(modes(element("mode", "dropdown", true, (0, 0), None)), (64, 40)), json!("Mode.Standby")),
        ("dropdown-control-open", modes(with(element("mode", "dropdown", true, (0, 0), None), "label", "Mode")), json!("Mode.Standby")),
        ("error-indicator", element("fault", "error", false, (0, 0), None), timeout()),
        ("error-indicator-none", element("fault", "error", false, (0, 0), None), json!(null)),
        ("error-indicator-least", sized(element("fault", "error", false, (0, 0), None), (120, 48)), timeout()),
        ("other-indicator", element("level", "dial", false, (0, 0), None), json!(3)),
    ]
}

/// Shows each image of each case, one element alone, in one theme, without a value (`rest`) or with it (`value`), all in one
/// harness, which is never dropped: the lavapipe of Mesa 23 crashes the process when its last device is destroyed.
fn each_image(mut take: impl FnMut(String, &mut egui_kittest::Harness<'static, common::State>)) {
    let mut harness: Option<egui_kittest::Harness<'static, common::State>> = None;
    for (name, element, value) in cases() {
        for (theme, egui_theme, theme_name) in [(Theme::Light, egui::Theme::Light, "light"), (Theme::Dark, egui::Theme::Dark, "dark")] {
            for (state, shown) in [("rest", None), ("value", Some(value.clone()))] {
                let open = name.ends_with("-open");
                let elements = vec![Element { value: shown, ..element.clone() }];
                // Room for the list, which is drawn past the panel: its rows, 3 around them, 2 from the element.
                let list = if open {
                    let list = labcraft_panel::widgets::list_area(&element, labcraft_panel::widgets::rows_shown(&element, 0), false);
                    list.y + list.height - element.place.size.height as f32
                } else {
                    0.0
                };
                let size = labcraft_panel::size(&elements).0 + egui::vec2(16.0, 16.0 + list);
                let harness = harness.get_or_insert_with(|| common::harness(common::builder(&elements).wgpu(), Vec::new(), theme, true));
                harness.ctx.set_theme(egui_theme);
                harness.set_size(size);
                let shown = harness.state_mut();
                (shown.elements, shown.theme, shown.panel) = (elements, theme, labcraft_panel::Panel::default());
                harness.run_steps(2);
                if open {
                    common::named(harness, element.label()).click_accesskit();
                    harness.run_steps(2);
                }
                take(format!("{name}-{theme_name}-{state}"), harness);
            }
        }
    }
    std::mem::forget(harness);
}

#[cfg(target_os = "linux")]
#[test]
fn every_kind_looks_as_its_reference() {
    if std::env::var_os("LABCRAFT_PANEL_SNAPSHOTS").is_none_or(|on| on != "1") {
        eprintln!("the snapshots of the panel are compared with LABCRAFT_PANEL_SNAPSHOTS=1 only");
        return;
    }
    let mut failed = Vec::new();
    each_image(|name, harness| {
        if let Err(error) = harness.try_snapshot(&name) {
            failed.push(error.to_string());
        }
    });
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

#[test]
fn the_images_for_a_person() {
    let Some(folder) = std::env::var_os("LABCRAFT_PANEL_SHOT") else { return };
    let folder = std::path::PathBuf::from(folder);
    std::fs::create_dir_all(&folder).unwrap();
    each_image(|name, harness| harness.render().unwrap().save(folder.join(format!("{name}.png"))).unwrap());
}
