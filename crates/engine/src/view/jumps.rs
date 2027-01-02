//! Back and Forward (`docs/ide.md`, 3; `docs/commands.md`, 6.7): the jumps that took the user from a function or a type to
//! another, each with what was selected where it started. One history for the project and all its windows, kept with the
//! tabs, so that it follows a rename as they do; never written.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::window::{self, Opened, Selection, Tab, ViewKind};
use super::{Published, View, Which, read_again_if_stale};
use crate::error::CommandError;
use crate::params::Params;
use crate::session::Session;

/// At most this many places each way *(proposed)*: the oldest goes.
const MAX_PLACES: usize = 100;

/// Which way `view.back` and `view.forward` go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Back,
    Forward,
}

impl Way {
    /// Why there is nowhere to go.
    pub fn nowhere(self) -> &'static str {
        match self {
            Way::Back => "Back goes to where the last jump started: no jump led here",
            Way::Forward => "Forward goes to where Back left: nowhere now",
        }
    }
}

/// Where Back and Forward go, as the session publishes it: only what the folder still has.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Jumps {
    /// The nearest one last.
    pub back: Vec<Opened>,
    pub forward: Vec<Opened>,
    /// The tab that a single click showed, and the one that it was opened from: Back leaves the first for the second.
    pub previewed: Option<(Opened, Opened)>,
    /// The function that Back or Forward showed last with a selection, and a count that changes each time: its canvas brings
    /// the selection into view.
    pub landed: Option<(u64, String)>,
}

impl Jumps {
    /// Where to go from the tab `left`, none for a window that shows none. Never the tab left itself, which a click on its
    /// title may have shown again.
    pub fn next(&self, way: Way, left: Option<&Opened>) -> Option<&Opened> {
        let elsewhere = |tab: &&Opened| Some(*tab) != left;
        match way {
            Way::Back => {
                let from = self.previewed.as_ref().filter(|(tab, _)| Some(tab) == left).map(|(_, from)| from);
                from.into_iter().chain(self.back.iter().rev()).find(elsewhere)
            }
            Way::Forward => self.forward.iter().rev().find(elsewhere),
        }
    }
}

/// How the tab of a place showed it, for the tab that opens again.
#[derive(Clone, Copy, Debug)]
enum Views {
    Function(Tab),
    /// Of a type or of a library.
    File(ViewKind),
}

/// Where a jump started, or what Back or Forward left.
#[derive(Clone, Debug)]
struct Place {
    tab: Opened,
    views: Views,
    selection: Selection,
    /// The key of each node that the selection names by its line (`@N`).
    keys: HashMap<String, String>,
}

/// The history that the session holds.
#[derive(Default)]
pub(crate) struct History {
    /// The nearest one last.
    back: Vec<Place>,
    forward: Vec<Place>,
    /// The tab that a single click showed last, and where the user was, none when their window showed no tab: a jump if they keep
    /// it or go on from it.
    previewed: Option<(Opened, Option<Place>)>,
    landed: Option<(u64, String)>,
}

fn push(places: &mut Vec<Place>, place: Place) {
    // Never twice in a row: Back would stay where it is.
    places.pop_if(|last| last.tab == place.tab);
    places.push(place);
    if places.len() > MAX_PLACES {
        places.remove(0);
    }
}

impl History {
    /// A new jump from `place`, or from a window that shows no tab: what Forward had goes.
    fn jumped(&mut self, place: Option<Place>) {
        if let Some(place) = place {
            push(&mut self.back, place);
        }
        self.forward.clear();
    }

    /// The tabs where Back and Forward go.
    pub(super) fn tabs(&self) -> impl Iterator<Item = &Opened> {
        let left = self.previewed.as_ref().and_then(|(_, from)| from.as_ref());
        self.back.iter().chain(&self.forward).chain(left).map(|place| &place.tab)
    }

    /// The tab `old` is now `new` (`function.rename`, `type.rename`, their undo).
    pub(super) fn renamed(&mut self, old: &Opened, new: &Opened) {
        let follow = |tab: &mut Opened| {
            if tab == old {
                tab.clone_from(new);
            }
        };
        let previewed = self.previewed.as_mut().and_then(|(tab, place)| {
            follow(tab);
            place.as_mut()
        });
        for place in self.back.iter_mut().chain(&mut self.forward).chain(previewed) {
            follow(&mut place.tab);
            if let (Some(old), Some(new)) = (old.function(), new.function())
                && place.selection.function == old
            {
                new.clone_into(&mut place.selection.function);
            }
        }
        if let (Some((_, landed)), Some(old), Some(new)) = (&mut self.landed, old.function(), new.function())
            && landed == old
        {
            new.clone_into(landed);
        }
    }

    /// What the window reads, `now` being the folder and the tabs.
    pub(super) fn published(&self, now: &Published) -> Jumps {
        let there = |places: &[Place]| places.iter().map(|place| &place.tab).filter(|tab| exists(now, tab)).cloned().collect();
        let previewed = self.previewed.as_ref().and_then(|(tab, from)| Some((tab, from.as_ref()?))).filter(|(_, from)| exists(now, &from.tab));
        Jumps {
            back: there(&self.back),
            forward: there(&self.forward),
            previewed: previewed.map(|(tab, from)| (tab.clone(), from.tab.clone())),
            landed: self.landed.clone(),
        }
    }
}

/// Whether the folder, or a shipped library read, still has what the tab shows.
pub(super) fn exists(now: &Published, tab: &Opened) -> bool {
    match tab {
        Opened::Function(name) => now.functions.iter().chain(&now.shipped).any(|listed| listed.function == *name),
        Opened::Type(file) => now.types.iter().chain(&now.shipped_types).any(|listed| listed.file == *file),
        Opened::Library(file) => now.library_of(file).is_some(),
    }
}

/// The tab that the user leaves, which `named` names by `function` or by `file`: that of the window of the project when it
/// names none, or one that no window shows any more, since the window named it before the session answered.
fn left(view: &View, function: Option<&str>, file: Option<&str>) -> Option<Opened> {
    let named = match (function, file) {
        (Some(function), _) => Some(Opened::Function(function.to_owned())),
        (None, Some(file)) => view.now.tab_of_file(file),
        (None, None) => None,
    };
    named.filter(|tab| view.main.shown.shows(tab) || view.detached_at_tab(tab).is_some()).or_else(|| view.main.shown.tab())
}

/// The place that a tab shown is now.
fn place_of(view: &View, tab: &Opened) -> Place {
    let shown = view.detached_at_tab(tab).and_then(|at| view.detached.get(at)).unwrap_or(&view.main);
    let selection = Some(&shown.shown.selection).filter(|selection| tab.is_function(&selection.function)).cloned().unwrap_or_default();
    let of_wires = selection.wires.iter().flat_map(|wire| super::lines_of(&wire.wire));
    let by_line = selection.nodes.iter().map(String::as_str).chain(of_wires);
    let key = |name: &str| Some((name.to_owned(), super::key_of_line(shown.shown.drawing.as_deref(), name)?));
    Place {
        tab: tab.clone(),
        views: match tab {
            Opened::Function(name) => Views::Function(window::tab_of(&view.now, name)),
            Opened::Type(file) | Opened::Library(file) => Views::File(window::view_of_file(&view.now, file)),
        },
        keys: by_line.filter_map(key).collect(),
        selection,
    }
}

/// The user leaves `tab`, or keeps it: when a single click showed it, that was a jump.
pub(super) fn leave(view: &mut View, tab: &Opened) {
    if let Some((_, from)) = view.jumps.previewed.take_if(|(shown, _)| shown == tab) {
        view.jumps.jumped(from);
    }
}

/// `view.show_function` or `view.show_file`, by the user, is about to show `tab`. With `jump`, it is a jump from the tab that
/// it names; without, a tab shown again, as by a click on its title.
pub(super) fn shows(view: &mut View, tab: &Opened, params: &Params) {
    let preview = params.bool("preview");
    let Some(jump) = params.get("jump") else {
        if !preview && view.now.preview.as_ref() == Some(tab) {
            leave(view, tab);
            view.publish();
        }
        return;
    };
    let named = |part: &str| jump.get(part).and_then(Value::as_str);
    let start = left(view, named("function"), named("file"));
    match start {
        None if preview => view.jumps.previewed = Some((tab.clone(), None)),
        None => {
            view.jumps.previewed = None;
            view.jumps.jumped(None);
        }
        // The second click of a double click, or Enter on the line clicked.
        Some(start) if start == *tab => {
            if !preview {
                leave(view, tab);
            }
        }
        // From a preview to another: the user is still where the first one was opened from.
        Some(start) if preview => {
            let in_preview = view.now.preview.as_ref() == Some(&start);
            let from = match view.jumps.previewed.take_if(|(shown, _)| in_preview && *shown == start) {
                Some((_, from)) => from,
                None => {
                    leave(view, &start);
                    Some(place_of(view, &start))
                }
            };
            view.jumps.previewed = from.as_ref().is_none_or(|from| from.tab != *tab).then(|| (tab.clone(), from));
        }
        Some(start) => {
            leave(view, &start);
            view.jumps.previewed = None;
            let place = place_of(view, &start);
            view.jumps.jumped(Some(place));
        }
    }
    view.publish();
}

/// `view.back` and `view.forward`: shows the place that the user left last, or the one that Back left, with its selection. A
/// place whose function or type is gone is passed over and stays, since an undo may bring it back. Returns the tab shown,
/// `{ "function" }` or `{ "file" }`.
pub fn go(session: &mut Session, params: &Params, way: Way) -> Result<Value, CommandError> {
    read_again_if_stale(session);
    let view = &mut session.view;
    let start = left(view, params.str("function"), params.str("file"));
    if view.jumps.published(&view.now).next(way, start.as_ref()).is_none() {
        return Err(CommandError::new("history.empty", way.nowhere()));
    }
    let here = start.as_ref().map(|tab| place_of(view, tab));
    // As `leave`, but what Forward has stays.
    if let Some((_, Some(from))) = view.jumps.previewed.take_if(|(shown, _)| Some(&*shown) == start.as_ref()) {
        push(&mut view.jumps.back, from);
    }
    let History { back, forward, .. } = &mut view.jumps;
    let (from, to) = match way {
        Way::Back => (back, forward),
        Way::Forward => (forward, back),
    };
    if let Some(here) = here {
        push(to, here);
    }
    let place = loop {
        let Some(place) = from.pop() else { return Err(CommandError::internal("the place to go to went away")) };
        if Some(&place.tab) == start.as_ref() {
            continue;
        }
        if exists(&view.now, &place.tab) {
            break place;
        }
        push(to, place);
    };
    // Shown by the history now, no more by the click.
    view.jumps.previewed.take_if(|(shown, _)| *shown == place.tab);
    land(session, &place);
    Ok(place.tab.params())
}

/// Shows a place: its tab as the user left it, or opened again on the views that it had.
fn land(session: &mut Session, place: &Place) {
    let view = &mut session.view;
    let preview = view.now.preview.as_ref() == Some(&place.tab);
    let open = window::is_open(view, &place.tab);
    match (&place.tab, place.views) {
        (Opened::Function(name), Views::Function(tab)) if !open && tab != Tab::default() => {
            view.now.tabs.insert(name.clone(), tab);
        }
        (Opened::Type(file) | Opened::Library(file), Views::File(kind)) if !open => {
            view.now.file_views.insert(file.clone(), kind);
        }
        _ => {}
    }
    match &place.tab {
        Opened::Function(name) => {
            super::show_a_function(view, name, preview);
        }
        Opened::Type(_) | Opened::Library(_) => super::show_a_file(view, &place.tab, preview),
    }
    if let Some(name) = place.tab.function()
        && let Some(which) = view.which_shows(name)
    {
        select(session, &which, place);
    }
    session.view.publish();
}

/// Gives the window of a place its selection back, without what the function no longer has.
fn select(session: &mut Session, which: &Which, place: &Place) {
    let mut selection = place.selection.clone();
    let shown = session.view.window(which).and_then(|window| window.shown.drawing.clone());
    super::keep_keys(&mut selection, |name| place.keys.get(name).cloned(), shown.as_deref());
    if let Some(file) = session.view.file_shown(which).map(str::to_owned) {
        crate::edits::still_selectable(session, &file, &mut selection);
    }
    let view = &mut session.view;
    if !selection.is_empty() {
        view.jumps.landed = Some((view.count(), selection.function.clone()));
    }
    if let Some(window) = view.window_mut(which) {
        window.shown.selection = selection.or_none();
    }
}

/// The parameters of `jump` for a jump from `tab`, or from a window that shows none.
pub fn from(tab: Option<&Opened>) -> Value {
    tab.map_or_else(|| json!({}), Opened::params)
}

#[cfg(test)]
mod tests;
