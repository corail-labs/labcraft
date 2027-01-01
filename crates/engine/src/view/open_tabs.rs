//! The tabs and the detached windows of a project, which its host keeps and gives back to the `view.open` that opens it
//! again (`docs/ide.md` 3 and 9, setting `view.restore_tabs`).

use serde::{Deserialize, Serialize};

use super::window::{self, HALVES, Tab, ViewKind, view_of_file, views_of};
use super::{Opened, Published, View, Which, choose_tab, draw_one, jumps, open_library_of};
use crate::session::Session;

/// What is open in a project, the preview left out.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OpenTabs {
    /// The tabs of the window of the project, in their order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tabs: Vec<OpenTab>,
    /// The detached windows, in their order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub windows: Vec<OpenTab>,
    /// The tab that the window of the project shows.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shown: Option<Opened>,
}

/// One tab, in the window of the project or in a window of its own, with how it shows what it shows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OpenTab {
    pub tab: Opened,
    /// The view of a type or of a library; that of a function when it shows more than its diagram.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<ViewKind>,
    /// The second view of a split, and where its line stands.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub split: Option<ViewKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub divider: Option<f64>,
}

impl OpenTabs {
    /// What `published` has open. A preview is not kept: when the window of the project shows it, the tab after it is the
    /// one shown, else the one before it, as when a tab closes (ide.md 3).
    pub fn of(published: &Published) -> OpenTabs {
        let kept = |tab: &&Opened| published.preview.as_ref() != Some(*tab);
        let shown = published.main.tab().and_then(|shown| {
            let at = published.opened.iter().position(|opened| *opened == shown)?;
            nearest(&published.opened, at, kept).cloned()
        });
        OpenTabs {
            tabs: published.opened.iter().filter(kept).map(|tab| entry(published, tab)).collect(),
            windows: published.detached.iter().filter_map(|window| window.tab()).map(|tab| entry(published, &tab)).collect(),
            shown,
        }
    }
}

/// The one at `at` when it stays, else the one after it that does, else the one before it: the tab shown once a tab
/// closes (ide.md 3).
fn nearest<T>(tabs: &[T], at: usize, stays: impl Fn(&&T) -> bool) -> Option<&T> {
    tabs.iter().skip(at).find(&stays).or_else(|| tabs.iter().take(at).rev().find(&stays))
}

fn entry(published: &Published, tab: &Opened) -> OpenTab {
    let how = tab.function().and_then(|function| published.tabs.get(function));
    let view = match tab {
        Opened::Function(_) => how.map(|how| how.view),
        Opened::Type(file) | Opened::Library(file) => Some(view_of_file(published, file)),
    };
    let split = how.and_then(|how| how.split);
    OpenTab { tab: tab.clone(), view, split, divider: split.and(how.map(|how| how.divider)) }
}

/// Puts back in the view, whose folder was just read, the tabs and the windows of `left` whose function or type is still
/// there, and draws the windows; whether there is any. The caller draws the window of the project.
pub(super) fn reopen(session: &mut Session, left: OpenTabs) -> bool {
    for entry in left.tabs.iter().chain(&left.windows) {
        open_library_of(session, &entry.tab);
    }
    let view = &mut session.view;
    let mut seen: Vec<Opened> = Vec::new();
    let mut here = |entry: &OpenTab| {
        let there = jumps::exists(&view.now, &entry.tab) && !seen.contains(&entry.tab);
        if there {
            seen.push(entry.tab.clone());
        }
        there
    };
    let tabs: Vec<&OpenTab> = left.tabs.iter().filter(|entry| here(entry)).collect();
    let windows: Vec<&OpenTab> = left.windows.iter().filter(|entry| here(entry)).collect();
    // Gone: the tab that was after it, else the one before it.
    let shown = left.shown.as_ref().and_then(|shown| {
        let at = left.tabs.iter().position(|entry| entry.tab == *shown)?;
        let kept = |entry: &&OpenTab| tabs.iter().any(|tab| tab.tab == entry.tab);
        nearest(&left.tabs, at, kept).map(|entry| entry.tab.clone())
    });
    if tabs.is_empty() && windows.is_empty() {
        return false;
    }
    for entry in tabs.iter().chain(&windows) {
        put_view(view, entry);
    }
    view.now.opened = tabs.iter().map(|entry| entry.tab.clone()).collect();
    for entry in windows {
        window::add_window(view, &entry.tab);
    }
    if let Some(tab) = shown.or_else(|| view.now.opened.first().cloned()) {
        choose_tab(view, &tab);
    }
    // Every function has its window: the tabs go to theirs, as when the mode is turned on.
    if view.now.in_windows {
        draw_one(view, &Which::Main, false);
        window::open_windows(view);
    }
    view.publish();
    true
}

/// How the tab shows what it shows; what is kept that no tab can show is left as a tab opens.
fn put_view(view: &mut View, entry: &OpenTab) {
    let views = views_of(&entry.tab);
    let first = entry.view.filter(|kind| views.contains(kind));
    match &entry.tab {
        Opened::Function(function) => {
            let kind = first.unwrap_or_default();
            let split = entry.split.filter(|second| views.contains(second) && kind.beside(*second));
            let divider = split.and(entry.divider).filter(|divider| *divider > 0.0 && *divider < 1.0).unwrap_or(HALVES);
            let how = Tab { view: kind, split, divider };
            if how != Tab::default() {
                view.now.tabs.insert(function.clone(), how);
            }
        }
        Opened::Type(file) | Opened::Library(file) => {
            let kind = first.unwrap_or_else(|| view_of_file(&view.now, file));
            view.now.file_views.insert(file.clone(), kind);
        }
    }
}

#[cfg(test)]
mod tests;
