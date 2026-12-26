//! What names an element (spec 10.1): the elements that a function can name, and the inputs where it names one, with the
//! elements that fit each, for the list that the editor opens on such an input (notation 2.6, #525).

use std::collections::{HashMap, HashSet};

use labcraft_check::{Checked, CheckedFile};
use labcraft_graph::{Function, PanelDirection};
use labcraft_types::panel::Press;
use labcraft_types::{Interner, Name, TyId, panel};

use crate::graph::{ELEMENT, Expects, Graph, Kind, Node, definition};
use crate::shape::{Drawing, ElementInput, Nameable};

/// An element that the function can name, with what the rule of `LC5024` reads of it.
struct Candidate {
    shown: Nameable,
    ty: TyId,
    kind: Option<&'static panel::Kind>,
}

/// Whether a node names an element: a `ui.get`, a `ui.set`, or a call with an element parameter.
fn names_an_element(node: &Node<'_>) -> bool {
    matches!(node.kind, Kind::Ui { .. }) || node.inputs.iter().any(|terminal| terminal.expects == Expects::Never(ELEMENT))
}

/// Fills [`Drawing::nameable`] and [`Drawing::element_inputs`] of the drawing of `function`. The elements are those that
/// an `events` can wait on as well (spec 6.5), so a function has them whatever its nodes; one where no node names an
/// element has no inputs, and the rule of `LC5024` is not read.
pub(crate) fn fill(checked: &Checked, file: &CheckedFile, function: &Function, graph: &Graph<'_>, names: &Interner, drawing: &mut Drawing) {
    let declared = checked.libraries.get(file.library as usize);
    let viewer = declared.map(|library| library.id);
    let show = |ty: TyId| match viewer {
        Some(viewer) if !checked.types.has_error(ty) => checked.types.display(ty, viewer, names),
        _ => String::new(),
    };
    let signature: HashSet<Name> =
        function.signature.params.iter().map(|param| param.name).chain(function.signature.outputs.iter().map(|output| output.name)).collect();
    let mut candidates: Vec<Candidate> = Vec::new();
    for item in file.file.panel.iter().flat_map(|section| &section.items) {
        let ty = file.resolved.ty(item.id);
        let kind = names.resolve(item.kind);
        candidates.push(Candidate {
            shown: Nameable {
                name: names.resolve(item.name).to_owned(),
                ty: show(ty),
                kind: kind.to_owned(),
                control: item.direction == PanelDirection::Control,
                in_signature: signature.contains(&item.name),
                press: labcraft_check::press_of(item, names).is_some_and(|press| press != Press::Held),
            },
            ty,
            kind: panel::kind(kind),
        });
    }
    if let Some(own) = declared.and_then(|library| library.functions.get(&function.name)) {
        // The element that "Add to the front panel" adds for each terminal of the frame (notation 2.6).
        // The types by the name of their terminal, and the kind of each type once: a signature may be as long as its file.
        let mut follow = |ty: TyId| definition(&checked.types, &checked.libraries, ty);
        let mut types: HashMap<(&str, bool), TyId> = HashMap::new();
        for param in own.params.iter().filter(|param| !param.element) {
            types.entry((names.resolve(param.name), true)).or_insert(param.ty);
        }
        for output in &own.outputs {
            types.entry((names.resolve(output.name), false)).or_insert(output.ty);
        }
        let mut usual: HashMap<(TyId, bool), &'static str> = HashMap::new();
        for port in drawing.ports.iter_mut().filter(|port| port.frame && port.placed.is_none()) {
            let control = !port.input;
            let Some(&ty) = types.get(&(port.caption.as_str(), control)) else { continue };
            let kind = usual
                .entry((ty, control))
                .or_insert_with(|| panel::usual_kind(&checked.types, ty, control, &mut follow).map(|kind| kind.name).unwrap_or_default());
            port.on_panel = (*kind).to_owned();
        }
        for param in own.params.iter().filter(|param| param.element) {
            let shown = Nameable {
                name: names.resolve(param.name).to_owned(),
                ty: show(param.ty),
                kind: String::new(),
                control: false,
                in_signature: false,
                press: false,
            };
            candidates.push(Candidate { shown, ty: param.ty, kind: None });
        }
    }
    if !graph.nodes.iter().any(names_an_element) {
        drawing.nameable = candidates.into_iter().map(|candidate| candidate.shown).collect();
        return;
    }
    let mut follow = |ty: TyId| definition(&checked.types, &checked.libraries, ty);
    // The rule of `LC5024` (spec 10.1), once for each type of parameter: the inputs of one type share it.
    let mut fits_of: HashMap<TyId, usize> = HashMap::new();
    let mut element_fits: Vec<Vec<bool>> = Vec::new();
    let mut fits = |expected: TyId| {
        *fits_of.entry(expected).or_insert_with(|| {
            let fit = |candidate: &Candidate| panel::Kind::element_fits(candidate.kind, &checked.types, candidate.ty, expected, &mut follow);
            element_fits.push(candidates.iter().map(fit).collect());
            element_fits.len() - 1
        })
    };
    let placed_of: HashMap<&str, usize> = drawing.placed.iter().enumerate().map(|(at, placed)| (placed.key.as_str(), at)).collect();
    // The inputs of the nodes, by node and name.
    let port_of: HashMap<(usize, &str), usize> =
        drawing.ports.iter().enumerate().filter_map(|(at, port)| Some(((port.placed.filter(|_| port.input)?, port.caption.as_str()), at))).collect();
    let mut inputs = Vec::new();
    for node in graph.nodes.iter().filter(|node| names_an_element(node)) {
        let Some(&placed) = placed_of.get(node.stable.as_str()) else { continue };
        if let Kind::Ui { element, .. } = &node.kind {
            // `ui.get` and `ui.set` name any element: `check` judges the rest (decision of the owner, 2026-12-05).
            let Some(name) = drawing.placed.get(placed).map(|placed| placed.name.as_str()).filter(|name| !name.is_empty()) else { continue };
            inputs.push(ElementInput { to: format!("{name}.element"), placed, port: None, named: element.clone(), ty: String::new(), fits: None });
            continue;
        }
        for terminal in node.inputs.iter().filter(|terminal| terminal.expects == Expects::Never(ELEMENT)) {
            let port = port_of.get(&(placed, terminal.name.as_str())).copied();
            let Some(to) = port.and_then(|port| drawing.ports.get(port)).map(|port| port.name.clone()).filter(|to| !to.is_empty()) else { continue };
            let fits = Some(fits(terminal.ty));
            let named = terminal.seldom().element.clone().unwrap_or_default();
            inputs.push(ElementInput { to, placed, port, named, ty: show(terminal.ty), fits });
        }
    }
    drawing.nameable = candidates.into_iter().map(|candidate| candidate.shown).collect();
    drawing.element_inputs = inputs;
    drawing.element_fits = element_fits;
}
