//! `cargo xtask layers`: a crate depends only on lower layers (`docs/roadmap.md`, layers). The rules
//! work on a small model so that they can be tested without a workspace that breaks them.

use serde_json::Value;

#[derive(Clone, Copy)]
enum Class {
    Layer(u8),
    /// Apps and tooling sit above the layers and may depend on anything; no layer depends on them.
    Above,
    /// The pieces of the window for any IDE (`kit/`, ide.md 11): outside the layers, as the crates of `craft-libs`
    /// are, they depend on no crate of LabCraft; a layer may depend on them.
    Kit,
}

/// The table of `docs/roadmap.md`. A package that is not here is an error, so that a new crate must
/// be given its place.
const TABLE: &[(&str, Class)] = &[
    ("labcraft-types", Class::Layer(0)),
    ("labcraft-graph", Class::Layer(1)),
    ("labcraft-trace", Class::Layer(1)),
    ("labcraft-format", Class::Layer(2)),
    ("labcraft-check", Class::Layer(3)),
    ("labcraft-ir", Class::Layer(4)),
    ("labcraft-edit", Class::Layer(4)),
    ("labcraft-runtime", Class::Layer(5)),
    ("labcraft-diagram", Class::Layer(5)),
    ("labcraft-interop", Class::Layer(5)),
    ("labcraft-engine", Class::Layer(6)),
    ("labcraft-console", Class::Layer(6)),
    ("labcraft-file", Class::Layer(6)),
    ("labcraft-net", Class::Layer(6)),
    ("labcraft-serial", Class::Layer(6)),
    ("labcraft-visa", Class::Layer(6)),
    ("labcraft-results-log", Class::Layer(6)),
    ("labcraft-editor", Class::Layer(7)),
    ("labcraft-panel", Class::Layer(7)),
    ("labcraft-ide", Class::Layer(8)),
    ("labcraft-mcp", Class::Layer(7)),
    ("labcraft-codegen", Class::Layer(7)),
    ("labcraft", Class::Above),
    ("labcraft-cli", Class::Above),
    ("labcraft-web", Class::Above),
    ("labcraft-libs", Class::Above),
    ("labcraft-harness", Class::Above),
    ("xtask", Class::Above),
    ("kit-i18n", Class::Kit),
    ("kit-shell", Class::Kit),
    ("kit-text", Class::Kit),
    ("kit-text-egui", Class::Kit),
];

/// The crates of `kit/` that depend on no UI toolkit either (architecture 12.1).
const KIT_WITHOUT_UI: &[&str] = &["kit-i18n", "kit-text"];

/// Dependencies that the layers allow and the architecture does not: `panel` draws a panel without `engine`, so that the
/// executable of M6 draws one with it (architecture 13.1).
const FORBIDDEN: &[(&str, &str)] = &[("labcraft-panel", "labcraft-engine")];

/// Nothing below the interface depends on a UI toolkit (`docs/craft-ecosystem.md`). A name ending in
/// `*` is a prefix.
const UI_CRATES: &[&str] = &["egui*", "eframe", "winit", "wgpu*", "rfd", "craft-ui*", "craft-window", "craft-keymap"];
const FIRST_UI_LAYER: u8 = 7;

fn class(package: &str) -> Option<Class> {
    TABLE.iter().find(|(name, _)| *name == package).map(|(_, class)| *class)
}

fn is_ui_crate(name: &str) -> bool {
    UI_CRATES.iter().any(|pattern| match pattern.strip_suffix('*') {
        Some(prefix) => name.starts_with(prefix),
        None => name == *pattern,
    })
}

pub struct Dependency {
    name: String,
    /// In the workspace, as opposed to from a registry or a git repository.
    local: bool,
}

pub struct Crate {
    name: String,
    /// Every kind: a dev-dependency that goes up is an error too.
    dependencies: Vec<Dependency>,
}

pub fn from_metadata(metadata: &Value) -> Result<Vec<Crate>, String> {
    let packages = metadata["packages"].as_array().ok_or("metadata: no packages")?;
    let mut crates = Vec::new();
    for package in packages {
        let name = package["name"].as_str().ok_or("metadata: a package without a name")?.to_owned();
        let mut dependencies = Vec::new();
        for dependency in package["dependencies"].as_array().into_iter().flatten() {
            let dependency_name = dependency["name"].as_str().ok_or("metadata: a dependency without a name")?.to_owned();
            dependencies.push(Dependency { name: dependency_name, local: dependency["path"].is_string() });
        }
        crates.push(Crate { name, dependencies });
    }
    Ok(crates)
}

pub fn check(crates: &[Crate]) -> Vec<String> {
    let mut violations = Vec::new();
    for krate in crates {
        let Some(class) = class(&krate.name) else {
            violations.push(format!("{}: unknown crate, give it a place in the table of xtask/src/layers.rs", krate.name));
            continue;
        };
        if let Class::Kit = class {
            violations.extend(kit(krate));
            continue;
        }
        let Class::Layer(layer) = class else { continue };
        for dependency in krate.dependencies.iter().filter(|dependency| dependency.name != krate.name) {
            if FORBIDDEN.contains(&(krate.name.as_str(), dependency.name.as_str())) {
                violations.push(format!("{} -> {}: not this one, whatever its layer (architecture 13.1)", krate.name, dependency.name));
            }
            if dependency.local {
                match self::class(&dependency.name) {
                    Some(Class::Layer(target)) if target < layer => {}
                    // A kit with a UI toolkit only from the first layer with one.
                    Some(Class::Kit) if layer >= FIRST_UI_LAYER || KIT_WITHOUT_UI.contains(&dependency.name.as_str()) => {}
                    Some(Class::Kit) => {
                        violations
                            .push(format!("{} (L{layer}) -> {}: a piece of the window, only from L{FIRST_UI_LAYER}", krate.name, dependency.name));
                    }
                    // A local dependency that the table does not know is reported on its own entry.
                    None => {}
                    Some(Class::Layer(target)) => {
                        violations.push(format!("{} (L{layer}) -> {} (L{target}): only lower layers", krate.name, dependency.name));
                    }
                    Some(Class::Above) => {
                        violations.push(format!("{} (L{layer}) -> {}: an app or a tool, above the layers", krate.name, dependency.name));
                    }
                }
            } else if layer < FIRST_UI_LAYER && is_ui_crate(&dependency.name) {
                violations.push(format!("{} (L{layer}) -> {}: a UI toolkit, only from L{FIRST_UI_LAYER}", krate.name, dependency.name));
            }
        }
    }
    violations
}

/// A crate of `kit/` names no crate of LabCraft, and `kit-i18n` and `kit-text` no UI toolkit.
fn kit(krate: &Crate) -> Vec<String> {
    let mut violations = Vec::new();
    for dependency in krate.dependencies.iter().filter(|dependency| dependency.name != krate.name) {
        if dependency.name.starts_with("labcraft") {
            violations.push(format!("{} (kit) -> {}: a piece for any IDE depends on no crate of LabCraft", krate.name, dependency.name));
        } else if KIT_WITHOUT_UI.contains(&krate.name.as_str())
            && (is_ui_crate(&dependency.name) || (dependency.local && !KIT_WITHOUT_UI.contains(&dependency.name.as_str())))
        {
            violations.push(format!("{} (kit) -> {}: it depends on no UI toolkit", krate.name, dependency.name));
        }
    }
    violations
}

/// egui and eframe are built without their default fonts (architecture 11.5): the canvas and the app install theirs,
/// each with its line in `ATTRIBUTION.md`. A crate that enables them, through any feature of the graph, would embed
/// faces that no line names. One crate may read `epaint_default_fonts`, from its build script only: `craft-ui-contract`,
/// which embeds egui's default faces as the fallbacks of `craft-ui`'s fonts, each with its line in
/// `ATTRIBUTION.md`.
pub fn default_fonts(metadata: &Value) -> Result<Vec<String>, String> {
    let packages = metadata["packages"].as_array().ok_or("metadata: no packages")?;
    let name_of = |id: &str| packages.iter().find(|package| package["id"] == id).and_then(|package| package["name"].as_str());
    let mut violations = Vec::new();
    let mut read = false;
    for node in metadata["resolve"]["nodes"].as_array().into_iter().flatten() {
        let id = node["id"].as_str().unwrap_or_default();
        let features: Vec<&str> = node["features"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        if features.contains(&"default_fonts") {
            violations.push(format!("{id}: built with `default_fonts`"));
        }
        for dependency in node["deps"].as_array().into_iter().flatten() {
            if name_of(dependency["pkg"].as_str().unwrap_or_default()) != Some("epaint_default_fonts") {
                continue;
            }
            read = true;
            let kinds: Vec<&str> =
                dependency["dep_kinds"].as_array().into_iter().flatten().map(|kind| kind["kind"].as_str().unwrap_or("normal")).collect();
            let build_only = !kinds.is_empty() && kinds.iter().all(|kind| *kind == "build");
            if name_of(id) != Some(FONTS_READER) || !build_only {
                violations.push(format!("{id} -> epaint_default_fonts: only the build script of {FONTS_READER} reads egui's default faces"));
            }
        }
    }
    if !read && packages.iter().any(|package| package["name"] == "epaint_default_fonts") {
        violations.push("epaint_default_fonts is in the graph: a crate builds egui, epaint or eframe with `default_fonts`".to_owned());
    }
    Ok(violations)
}

/// The crate whose build script embeds egui's default faces (`default_fonts`).
const FONTS_READER: &str = "craft-ui-contract";

#[cfg(test)]
mod tests {
    use super::*;

    fn krate(name: &str, dependencies: &[(&str, bool)]) -> Crate {
        let dependencies = dependencies.iter().map(|(name, local)| Dependency { name: (*name).to_owned(), local: *local }).collect();
        Crate { name: name.to_owned(), dependencies }
    }

    fn violations(name: &str, dependencies: &[(&str, bool)]) -> Vec<String> {
        check(&[krate(name, dependencies)])
    }

    #[test]
    fn the_default_fonts_of_egui_are_refused() {
        let clean = serde_json::json!({ "packages": [{ "name": "egui" }], "resolve": { "nodes": [{ "id": "egui 0.37", "features": ["serde"] }] } });
        assert_eq!(default_fonts(&clean), Ok(Vec::new()));
        let fonts = serde_json::json!({
            "packages": [{ "name": "egui" }, { "name": "epaint_default_fonts" }],
            "resolve": { "nodes": [{ "id": "egui 0.37", "features": ["default_fonts"] }] }
        });
        assert_eq!(default_fonts(&fonts).map(|found| found.len()), Ok(2));
    }

    /// The graph of `cargo metadata` where `from` depends on `epaint_default_fonts` as `kind` (`null` for a normal
    /// dependency).
    fn reading_the_faces(from: &str, kind: serde_json::Value) -> Value {
        serde_json::json!({
            "packages": [{ "id": "a", "name": from }, { "id": "f", "name": "epaint_default_fonts" }],
            "resolve": { "nodes": [
                { "id": "a", "features": [], "deps": [{ "name": "epaint_default_fonts", "pkg": "f", "dep_kinds": [{ "kind": kind, "target": null }] }] },
                { "id": "f", "features": [], "deps": [] }
            ] }
        })
    }

    #[test]
    fn only_the_build_script_of_craft_ui_contract_reads_the_default_faces() {
        assert_eq!(default_fonts(&reading_the_faces("craft-ui-contract", "build".into())), Ok(Vec::new()));
        for (from, kind) in
            [("craft-ui-contract", serde_json::Value::Null), ("craft-ui-widgets", "build".into()), ("kit-shell", serde_json::Value::Null)]
        {
            let found = default_fonts(&reading_the_faces(from, kind.clone())).unwrap_or_default();
            assert_eq!(found.len(), 1, "{from} as {kind}: {found:?}");
            assert!(found[0].contains("only the build script of craft-ui-contract"), "{found:?}");
        }
    }

    #[test]
    fn a_lower_layer_is_allowed() {
        assert!(violations("labcraft-check", &[("labcraft-format", true), ("labcraft-types", true)]).is_empty());
    }

    #[test]
    fn a_higher_layer_is_refused() {
        let found = violations("labcraft-types", &[("labcraft-check", true)]);
        assert!(found[0].contains("(L0) -> labcraft-check (L3)"), "{found:?}");
    }

    #[test]
    fn the_same_layer_is_refused() {
        assert_eq!(violations("labcraft-diagram", &[("labcraft-runtime", true)]).len(), 1);
    }

    #[test]
    fn apps_and_tools_are_out_of_reach_of_the_layers() {
        for target in ["labcraft-cli", "labcraft-libs", "labcraft-harness", "xtask"] {
            assert_eq!(violations("labcraft-engine", &[(target, true)]).len(), 1, "{target}");
        }
    }

    #[test]
    fn apps_and_tools_may_depend_on_anything() {
        assert!(violations("labcraft-cli", &[("labcraft-mcp", true), ("egui", false)]).is_empty());
    }

    #[test]
    fn an_unknown_crate_is_refused() {
        let found = violations("labcraft-mystery", &[]);
        assert!(found[0].contains("unknown crate"), "{found:?}");
    }

    #[test]
    fn a_ui_toolkit_waits_for_the_ui_layer() {
        for toolkit in
            ["egui", "egui_extras", "eframe", "winit", "wgpu", "wgpu-core", "rfd", "craft-ui", "craft-ui-shell", "craft-window", "craft-keymap"]
        {
            assert_eq!(violations("labcraft-diagram", &[(toolkit, false)]).len(), 1, "{toolkit}");
        }
        assert!(violations("labcraft-editor", &[("egui", false)]).is_empty());
        assert!(violations("labcraft-diagram", &[("serde", false)]).is_empty());
    }

    #[test]
    fn a_kit_crate_depends_on_no_crate_of_labcraft() {
        let found = violations("kit-shell", &[("labcraft-types", true)]);
        assert!(found[0].contains("kit-shell (kit) -> labcraft-types"), "{found:?}");
        assert!(violations("kit-shell", &[("egui", false), ("craft-ui", false), ("kit-text", true)]).is_empty());
        assert_eq!(violations("kit-text", &[("egui", false)]).len(), 1);
        // Nor through a kit that has one.
        assert_eq!(violations("kit-text", &[("kit-shell", true)]).len(), 1);
        assert_eq!(violations("kit-text", &[("kit-text-egui", true)]).len(), 1);
    }

    #[test]
    fn a_kit_with_a_ui_toolkit_waits_for_the_ui_layer() {
        let found = violations("labcraft-types", &[("kit-shell", true)]);
        assert!(found[0].contains("labcraft-types (L0) -> kit-shell"), "{found:?}");
        assert!(violations("labcraft-format", &[("kit-text", true)]).is_empty());
    }

    #[test]
    fn a_layer_may_depend_on_the_kit() {
        assert!(violations("labcraft-ide", &[("kit-shell", true), ("labcraft-engine", true)]).is_empty());
        // The window is above the canvas it shows (decision of the owner, 2026-11-16).
        assert!(violations("labcraft-ide", &[("labcraft-editor", true), ("labcraft-mcp", true)]).is_empty());
    }

    #[test]
    fn the_panel_draws_without_the_engine() {
        let found = violations("labcraft-panel", &[("labcraft-engine", true)]);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("labcraft-panel -> labcraft-engine"), "{found:?}");
        assert!(violations("labcraft-panel", &[("labcraft-diagram", true), ("labcraft-types", true), ("egui", false)]).is_empty());
        assert_eq!(violations("labcraft-panel", &[("labcraft-editor", true)]).len(), 1);
    }

    #[test]
    fn a_crate_may_name_itself_for_its_tests() {
        assert!(violations("labcraft-types", &[("labcraft-types", true)]).is_empty());
    }

    #[test]
    fn metadata_gives_the_model() {
        let metadata = serde_json::json!({"packages": [{"name": "labcraft-types", "dependencies": [
            {"name": "labcraft-graph", "path": "/repo/crates/graph", "kind": "dev"},
            {"name": "serde", "kind": null},
        ]}]});
        let crates = from_metadata(&metadata).unwrap();
        assert!(crates[0].dependencies[0].local);
        assert!(!crates[0].dependencies[1].local);
        assert_eq!(check(&crates).len(), 1);
    }
}
