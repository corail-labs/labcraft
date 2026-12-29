//! What a project has open, which the app keeps and gives back as it opens the project again (ide.md 3 and 9, setting
//! `view.restore_tabs`): the tabs and the windows that the session holds, and what the window holds of them, where each
//! detached window is and the zoom of each canvas.

use std::collections::BTreeMap;

use labcraft_engine::view::{OpenTabs, Opened, Published};
use serde::{Deserialize, Serialize};

use crate::{Ide, Pane, Place, Sides, pane};

/// What a project has open.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LeftOpen {
    /// The tabs and the detached windows, which the session puts back (`Session::reopen`).
    pub open: OpenTabs,
    /// Where each detached window is.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub places: Vec<WindowPlace>,
    /// The zoom of the canvas of each function, 1 for 100 %.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub zooms: BTreeMap<String, f32>,
}

/// Where the detached window of a tab is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindowPlace {
    pub tab: Opened,
    /// Its rectangle counted from the dock, whose place in the window of the project is not known before a first frame.
    pub place: Place,
    /// Its palette and its inspector; none for the window of a type, and for one that an earlier LabCraft kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sides: Option<Sides>,
}

/// What the window puts back of the project it opens, and what it has open.
#[derive(Debug, Default)]
pub(crate) struct Reopening {
    /// Given for the project that opens next, until its first frame.
    next: LeftOpen,
    /// The detached windows to come back, each with where it was and its sides, until the first frame of the project has them.
    pub windows: Vec<(Opened, Option<WindowPlace>)>,
    /// What the project has open now. The zoom of a canvas is that given back until the canvas is painted, then its own.
    now: LeftOpen,
    /// The windows that came back somewhere else, their screen gone, each with the place that the project keeps for it until
    /// the user moves it.
    away: Vec<WindowPlace>,
    /// A frame has shown the project: `now` is what it has open.
    shown: bool,
}

impl Reopening {
    /// Another project: what was given for it is put back, unless the setting is off.
    pub fn renew(&mut self, restore: bool) {
        let next = std::mem::take(&mut self.next);
        *self = Reopening::default();
        if restore {
            let place = |tab: &Opened| next.places.iter().find(|kept| kept.tab == *tab).cloned();
            self.windows = next.open.windows.iter().map(|window| (window.tab.clone(), place(&window.tab))).collect();
            self.now.zooms = next.zooms;
        }
    }

    /// Whether the window of `tab` comes back with its project, and where it was.
    pub fn take_window(&mut self, tab: &Opened) -> Option<Option<Place>> {
        let at = self.windows.iter().position(|(window, _)| window == tab)?;
        Some(self.windows.swap_remove(at).1.map(|kept| kept.place))
    }

    /// The sides that the window of `tab`, which comes back with its project, had.
    pub fn sides(&self, tab: &Opened) -> Option<Sides> {
        self.windows.iter().find(|(window, _)| window == tab)?.1.as_ref()?.sides
    }

    /// The zoom to give the canvas of `function` when it is first drawn.
    pub fn zoom(&self, function: &str) -> Option<f32> {
        self.now.zooms.get(function).copied()
    }

    /// The canvas of `function` is painted, at a zoom that was chosen, or fitting its drawing, which keeps none.
    pub fn painted(&mut self, function: &str, chosen: Option<f32>) {
        let Some(zoom) = chosen else {
            self.now.zooms.remove(function);
            return;
        };
        match self.now.zooms.get_mut(function) {
            Some(kept) => *kept = zoom,
            None => {
                self.now.zooms.insert(function.to_owned(), zoom);
            }
        }
    }

    /// The window that `kept` names opens somewhere else than there.
    pub fn keep_away(&mut self, kept: WindowPlace) {
        self.away.push(kept);
    }

    /// The user moved the window of `tab`: where it is now is what the project keeps.
    pub fn moved(&mut self, tab: &Opened) {
        self.away.retain(|kept| kept.tab != *tab);
    }
}

impl Ide {
    /// What the project that opens next had open: put back as it opens, but the tabs and the windows themselves, which
    /// its session opens (`Session::reopen`). Said before its first frame.
    pub fn reopen(&mut self, left: LeftOpen) {
        self.reopening.next = left;
    }

    /// What the project shown has open, as the last frame had it; none without a project. The app keeps it.
    pub fn left_open(&self) -> Option<&LeftOpen> {
        self.reopening.shown.then_some(&self.reopening.now)
    }

    /// Once the dock and the canvases of the frame are done.
    pub(crate) fn note_left_open(&mut self, view: &Published) {
        if view.folder.is_none() {
            return;
        }
        // A window closed or back in the window of the project has no place to keep.
        self.reopening.away.retain(|kept| view.is_tab_detached(&kept.tab));
        let away = |tab: &Opened| self.reopening.away.iter().find(|kept| kept.tab == *tab).map(|kept| kept.place.clone());
        let places = view
            .detached
            .iter()
            .filter_map(|shown| {
                let tab = shown.tab()?;
                let place = away(&tab).or_else(|| pane::floating_window(self.workspace.layout(), &Pane::of(&tab)).map(Place::of))?;
                Some(WindowPlace { tab, place, sides: self.sides(shown) })
            })
            .collect();
        self.reopening.now.zooms.retain(|function, _| view.has_tab(&Opened::Function(function.clone())));
        self.reopening.now.open = OpenTabs::of(view);
        self.reopening.now.places = places;
        self.reopening.shown = true;
    }
}
