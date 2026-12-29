//! `diagram.export` (`docs/commands.md`, 6.5): the picture of a function as the window draws it, with the settings of the
//! reader, in a file of its own. The whole function, every arm of its structures drawn, in one theme.

use std::io::Read as _;
use std::path::Path;

use labcraft_diagram::{Choice, DiagramLimits, SCHEMA, ViewState, style, svg_of_values};
use labcraft_types::Report;
use serde_json::{Value, json};

use crate::drawings;
use crate::error::CommandError;
use crate::files::{refuse_case_twin, unwritable};
use crate::params::Params;
use crate::paths::{self, Wanted};
use crate::session::Session;

/// How a picture is drawn: its theme, and the values of the run that the window shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Export {
    pub dark: bool,
    pub values: bool,
}

/// `diagram.export`: into a file of the project.
pub(crate) fn command(session: &mut Session, params: &Params) -> Result<Value, CommandError> {
    let (path, shown, exists) = paths::in_project(session.workspace(), session.root(), params.text("path")?, "path", Wanted::Picture)?;
    if exists {
        // No step of the history gives back a file replaced.
        if !is_an_export(session, &path) {
            return Err(CommandError::of(
                "path.exists",
                "path",
                format!("`{shown}` exists already, and is no diagram of LabCraft: choose another name"),
            ));
        }
    } else {
        refuse_case_twin(session, &path, &shown, "path", None)?;
    }
    let export = Export { dark: params.str("theme") == Some("dark"), values: params.bool("values") };
    let function = params.text("function")?.to_owned();
    export_at(session, &function, &path, &shown, export)
}

/// Whether the file at `path` starts as an SVG of a diagram does, with its schema.
fn is_an_export(session: &Session, path: &Path) -> bool {
    const START: u64 = 1024;
    let mut start = Vec::new();
    let read = session.workspace().open(path, 0).and_then(|file| file.take(START).read_to_end(&mut start));
    read.is_ok() && String::from_utf8_lossy(&start).contains(&format!("data-schema=\"{SCHEMA}\""))
}

/// The picture of `function` in the file at `path`, whole or not at all: one that the save dialog of the window chose
/// anywhere on the disk, which a command cannot name (commands.md 2).
pub(crate) fn export_at(session: &mut Session, function: &str, path: &Path, shown: &str, export: Export) -> Result<Value, CommandError> {
    super::read_again_if_stale(session);
    let svg = svg_of(session, function, export)?;
    let write = || {
        if let Some(folder) = path.parent() {
            session.workspace().create_folders(folder)?;
        }
        session.workspace().write(path, svg.as_bytes())
    };
    write().map_err(|error| unwritable("path", shown, &error))?;
    Ok(json!({ "written": shown }))
}

fn svg_of(session: &Session, name: &str, export: Export) -> Result<String, CommandError> {
    let view = &session.view;
    super::known(view, name)?;
    let file = super::file_of(view, name);
    let not_drawn = |why: &str| CommandError::of("params.invalid", "function", format!("`{name}` has no drawing to export: {why}"));
    let loaded = view.loaded_of(&file).ok_or_else(|| not_drawn("its file is not read"))?;
    let function = loaded.functions.iter().find(|function| function.shown == file).ok_or_else(|| not_drawn("its file is not read"))?;
    let (seen, values) = view.state_of(&file);
    // Nobody unfolds a picture: the state of an export, with what the settings change of it.
    let state =
        ViewState { standard_everywhere: seen.standard_everywhere, standard: seen.standard, appearance: seen.appearance, ..ViewState::default() };
    style::scope(&values, || {
        let files = drawings::files_of(loaded.checked.as_ref());
        let mut added = Report::new(usize::MAX);
        let keeping = loaded.report.keeping_from_drawing(&function.shown);
        let limits = DiagramLimits::default();
        let (drawing, _, codes) =
            drawings::drawing_apart(function, loaded.checked.as_ref(), &files, &loaded.names, &state, &limits, keeping, &mut added);
        if drawing.is_none() {
            let codes: Vec<&str> = codes.iter().map(|code| code.as_str()).collect();
            return Err(not_drawn(&format!("it does not draw now ({})", codes.join(", "))));
        }
        let mut report = loaded.report.clone();
        report.merge(added);
        let picture = drawings::picture(function, drawing, &report);
        let overlay = if export.values {
            let window = view.which_shows(name).and_then(|which| view.window(&which));
            let Some((trace, judged)) = window.and_then(|window| window.traced.kept.as_ref()) else {
                return Err(CommandError::of("params.invalid", "values", format!("no window shows the values of a run of `{name}`")));
            };
            let choice = Choice { iterations: view.views.get(&file).map(|of| of.iterations.clone()).unwrap_or_default() };
            Some(labcraft_diagram::values(&picture, trace, judged, &choice))
        } else {
            None
        };
        Ok(svg_of_values(&picture, overlay.as_ref(), export.dark))
    })
}
