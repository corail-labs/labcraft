//! `Export the diagram…` (ide.md 2): the entry, the dialog, what it asks of the app, and what the status bar says after it.

use egui::accesskit::Role;
use egui_kittest::kittest::NodeT as _;
use labcraft_engine::view::export::Export;

use super::menus::open;
use super::*;

const ENTRY: &str = "Export the diagram…";
const VALUES: &str = "Values of the last run";

fn says(harness: &Harness<'_, State>, text: &str) -> bool {
    harness.query_all_by_label_contains(text).next().is_some()
}

/// The theme chosen is kept for the next export, and no run is shown here, so its values are greyed.
#[test]
fn the_dialog_asks_the_app_for_the_picture_of_the_function_shown() {
    let mut harness = harness(fake());
    open(&mut harness, &["File", ENTRY]);
    assert!(with_role(&harness, VALUES, Role::CheckBox).unwrap().accesskit_node().is_disabled());
    click_role(&mut harness, "Dark", Role::RadioButton);
    shot(&mut harness, "export");
    click_role(&mut harness, "Export…", Role::Button);
    let asked = [Outward::ExportDiagram("main".to_owned(), Export { dark: true, values: false })];
    assert_eq!(harness.state().outward, asked);
    assert!(harness.state().ide.prefs().export_dark);
    harness.state_mut().ide.ask("ide.export_diagram");
    steps(&mut harness, 3);
    click_role(&mut harness, "Cancel", Role::Button);
    assert!(with_role(&harness, "Dark", Role::RadioButton).is_none(), "the dialog closed");
    assert_eq!(harness.state().outward, asked);
    for (result, said) in [
        (Ok(json!({ "written": "/x/main.svg" })), "Exported to `/x/main.svg`"),
        (Err(labcraft_engine::CommandError::new("file.unwritable", "`/y/main.svg` cannot be written: no")), "`/y/main.svg` cannot be written: no"),
    ] {
        harness.state_mut().ide.exporting(labcraft_ide::Reply::ready(result));
        steps(&mut harness, 3);
        assert!(says(&harness, said), "{said}");
    }
}

/// Greyed for a function that does not draw and on the web page, and the command says why.
#[test]
fn the_entry_is_greyed_where_nothing_can_be_exported() {
    let refused = |harness: &mut Harness<'_, State>, why: &str| {
        harness.state_mut().ide.ask("ide.export_diagram");
        steps(harness, 3);
        assert!(says(harness, &format!("Export the diagram: {why}")), "{why}");
        open(harness, &["File"]);
        assert!(menu_item(harness, ENTRY).unwrap().accesskit_node().is_disabled(), "{why}");
        assert!(harness.state().outward.is_empty());
    };
    let mut broken = harness(fake());
    broken.state().host.send("view.show_function", json!({ "function": "broken" })).take().unwrap().unwrap();
    steps(&mut broken, 4);
    refused(&mut broken, "This function does not draw now");
    let mut web = harness(fake());
    web.state_mut().start.in_memory = true;
    steps(&mut web, 3);
    refused(&mut web, "The desktop app exports a diagram");
}
