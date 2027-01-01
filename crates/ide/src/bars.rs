//! The bars of icons at the two sides of the window, the header of a view in the left or the right area, and the drag of a
//! view between them (ide.md 2). A bar is `kit_shell::icon_bar`; here are its views, and the commands that its icons run
//! (commands.md 6.7). Where the views are is [`crate::areas`].

use std::sync::Arc;

use craft_behavior::DropOperation;
use craft_keymap::CommandRef;
use craft_ui_contract::runtime::drag::{self, DragPreview, DropMark, DropTarget, DropZone, NameBeside};
use craft_ui_contract::runtime::env::{Env, Label};
use craft_ui_panels::docking::PanelDrag;
use egui::Rect;
use kit_i18n::{Said, en, says, text, tf, tl};
use kit_shell::icon::Icon;
use kit_shell::icon_bar::{self, Item};
use kit_shell::key::Hover;
use kit_shell::panel_header::{self, Action};
use kit_shell::theme::Tokens;
use kit_shell::top_bar::AreaToggle;
use labcraft_engine::view::Published;

use crate::areas::{self, AREAS, Area, Areas, ViewDrag, Zones};
use crate::pane::Pane;
use crate::{Ide, catalog, context, keys, panels, table};

pub(crate) fn icon_of(view: &Pane) -> Icon {
    match view {
        Pane::Project => Icon::Folder,
        Pane::Palette => Icon::Palette,
        Pane::Search => Icon::Search,
        Pane::Build => Icon::Build,
        Pane::Debug => Icon::Debug,
        Pane::Agent => Icon::Agent,
        Pane::Inspector => Icon::Inspector,
        Pane::Problems => Icon::Problems,
        Pane::Run => Icon::Runs,
        Pane::Console => Icon::Console,
        // No view: it has no icon on a bar.
        Pane::Start | Pane::Centre | Pane::Function(_) | Pane::Type(_) | Pane::Library(_) => Icon::File,
    }
}

/// What takes a view dropped on it: an area, or the part of a bar that serves it.
struct Takes {
    area: Area,
    rect: Rect,
    /// The name of the view shows beside a bar, which has no room for it.
    bar: bool,
}

impl<P> DropTarget<P> for Takes {
    type Drop = Area;

    fn accept(&self, _: &P, _: egui::Pos2, _: DropOperation) -> Option<Area> {
        Some(self.area)
    }

    fn mark(&self, _: &Area) -> DropMark {
        DropMark::region(self.rect)
    }

    fn name_beside(&self, _: &Area) -> Option<NameBeside> {
        self.bar.then(|| NameBeside::new(self.rect))
    }
}

/// The area of `places` that the view dragged as a `P` was dropped on at this frame; the area that it is in takes nothing.
fn dropped<P: Send + Sync + 'static>(ui: &egui::Ui, id: &str, bar: bool, from: Area, places: &[(Area, Rect)]) -> Option<Area> {
    let mut to = None;
    for &(area, rect) in places.iter().filter(|(area, _)| *area != from) {
        let zone = DropZone::new(ui.layer_id(), rect);
        to = to.or(drag::zone_target::<P, _>(ui, egui::Id::unique(id).with(area), zone, &Takes { area, rect, bar }));
    }
    to
}

/// Starts the drag of a view from the widget `source`.
fn drag_view(ui: &egui::Ui, source: egui::Id, view: &Pane) {
    let preview = DragPreview::Named(Label::from(view.title()));
    drag::start(ui.ctx(), source, &Env::of(ui).view(), Arc::new(ViewDrag(view.clone())), Vec::new(), preview);
}

/// The move of the view dragged by its icon or its header, once dropped on an area that the dock has just drawn.
pub(crate) fn dropped_on_area(ui: &egui::Ui, areas: &Areas, layout: &craft_behavior::dock::Layout<Pane>) -> Option<CommandRef> {
    let (view, from) = areas.dragged_view(layout)?;
    let to = dropped::<ViewDrag>(ui, "ide-area-drop", false, from, &areas.drawn(layout))?;
    Some(keys::move_panel(view.panel_name()?, to.name()))
}

impl Ide {
    /// The toggles of the areas, for the top bar.
    pub(crate) fn area_toggles(&self) -> Vec<AreaToggle> {
        let zones = self.areas.zones(self.workspace.layout());
        let toggle = |(area, name, label): &(Area, &'static str, &'static str)| AreaToggle {
            icon: match area {
                Area::Left => Icon::AreaLeft,
                Area::Bottom => Icon::AreaBottom,
                Area::Right => Icon::AreaRight,
            },
            name: text(label).to_owned(),
            says: table::said(&keys::toggle_area(name)).1.to_owned(),
            key: keys::key_of(&self.keymap, &keys::toggle_area(name)),
            shown: if zones.zone(*area).views.is_empty() { Err(no_view(label).to_string()) } else { Ok(!self.areas.is_folded(*area)) },
        };
        AREAS.iter().map(toggle).collect()
    }

    /// The icons of the views of `area`, in the order of the views; at the bottom of a bar, the first is the lowest.
    fn items(&self, zones: &Zones, area: Area, view: &Published) -> Vec<(Pane, Item)> {
        let item = |pane: &Pane| {
            let badge = (*pane == Pane::Problems).then(|| panels::badge(view.errors, self.lasting.len())).flatten();
            let item = Item {
                id: pane.panel_name().unwrap_or_default().to_owned(),
                icon: icon_of(pane),
                name: pane.title(),
                says: pane.panel_name().map_or("", |name| table::said(&keys::show_panel(name)).1).to_owned(),
                key: pane.panel_name().and_then(|name| keys::key_of(&self.keymap, &keys::show_panel(name))),
                shown: self.areas.shows_in(zones, pane),
                kept: self.areas.keeps(pane),
                bottom: area == Area::Bottom,
                badge,
            };
            (pane.clone(), item)
        };
        let mut items: Vec<_> = zones.zone(area).views.iter().filter(|pane| areas::has_icon(pane, area)).map(item).collect();
        if area == Area::Bottom {
            items.reverse();
        }
        items
    }

    /// The two bars, drawn before the dock; the commands that they ask for.
    pub(crate) fn bars(&self, ui: &mut egui::Ui, view: &Published) -> Vec<CommandRef> {
        let zones = self.areas.zones(self.workspace.layout());
        let dragged = self.areas.dragged_view(self.workspace.layout());
        let frame = egui::Frame::new().fill(Tokens::of(ui.ctx()).window);
        let mut commands = Vec::new();
        let sides = [
            (egui::Panel::left("ide-bar-left"), en!("Left bar"), [Area::Left, Area::Bottom].as_slice()),
            (egui::Panel::right("ide-bar-right"), en!("Right bar"), &[Area::Right]),
        ];
        // The column has the left one alone (ide.md 9).
        for (side, name, served) in sides.into_iter().filter(|(_, _, served)| served.iter().any(|area| self.areas.has(*area))) {
            let (panes, items): (Vec<Pane>, Vec<Item>) = served.iter().flat_map(|area| self.items(&zones, *area, view)).unzip();
            side.frame(frame).resizable(false).show_separator_line(false).exact_size(icon_bar::WIDTH).show(ui, |ui| {
                let named = |at: usize| panes.get(at).and_then(Pane::panel_name);
                match icon_bar::show(ui, text(name), &items, !self.areas.off().is_empty()) {
                    Some(icon_bar::Answer::Clicked(at)) => commands.extend(named(at).map(keys::toggle_panel)),
                    Some(icon_bar::Answer::Kept(at)) => commands.extend(named(at).map(keys::toggle_icon)),
                    Some(icon_bar::Answer::Reset) => commands.push(CommandRef::new("view.reset_bar")),
                    Some(icon_bar::Answer::Dragged(at, source)) => {
                        if let Some(pane) = panes.get(at) {
                            drag_view(ui, source, pane);
                        }
                    }
                    None => {}
                }
                // Each area that the bar serves takes its share of the height, folded or with no view too.
                let Some((pane, from)) = &dragged else { return };
                let share = ui.max_rect().height() / served.len() as f32;
                let part = |(nth, area): (usize, &Area)| {
                    let top = ui.max_rect().top() + nth as f32 * share;
                    (*area, Rect::from_x_y_ranges(ui.max_rect().x_range(), top..=top + share))
                };
                let parts: Vec<_> = served.iter().enumerate().map(part).collect();
                // By its icon or its header, or by its tab of the bottom area, which the dock drags.
                let to = dropped::<ViewDrag>(ui, name, true, *from, &parts).or_else(|| dropped::<PanelDrag>(ui, name, true, *from, &parts));
                commands.extend(to.zip(pane.panel_name()).map(|(to, name)| keys::move_panel(name, to.name())));
            });
        }
        commands
    }
}

/// Why an area has nothing to show, and how to give it a view; `area` is its label of [`AREAS`].
pub(crate) fn no_view(area: &'static str) -> Said {
    let (area, move_to) = (Said::kept_english(area), says!("Move to"));
    says!("{area}: no view in it. Drag the icon of a view there, or choose {move_to} in the menu of a view", area, move_to)
}

/// What the menu of a view does, from the header of the left or the right area or from a tab of the bottom one: the moves to
/// the other areas that the window has, each with the name of the area, and the fold of its own where it folds.
pub(crate) fn menu_of(view: &str, area: Area, areas: &Areas) -> (Vec<(&'static str, CommandRef)>, Option<CommandRef>) {
    let others = AREAS.iter().filter(|(to, _, _)| *to != area && areas.has(*to));
    let fold = areas.folds(area).then(|| keys::fold_area(area.name()));
    (others.map(|(_, to, label)| (*label, keys::move_panel(view, to))).collect(), fold)
}

/// A command of a view itself: its icon in the header, and why it cannot run now.
pub(crate) type Own = (Icon, CommandRef, Result<(), &'static str>);

/// What the header of a view has besides its name and the commands of its area.
pub(crate) struct Head<'a> {
    /// The view has the keyboard.
    pub keyed: bool,
    /// The `+` of a view that makes something.
    pub add: Option<panel_header::Add<'a>>,
    pub own: Vec<Own>,
}

/// The commands of `Project` itself. `tab_shown`: the window shows a function or a type, to be found in the tree.
pub(crate) fn of_project(tab_shown: bool) -> Vec<Own> {
    let can = if tab_shown { Ok(()) } else { Err(catalog::NO_TAB) };
    vec![(Icon::Locate, CommandRef::new(keys::SHOW_IN_PROJECT), can), (Icon::CollapseAll, CommandRef::new(keys::COLLAPSE_PROJECT), Ok(()))]
}

/// Draws the ground and the header of a view of the left or the right area in the whole of `ui`; the header drags the view.
/// Gives the room under it.
pub(crate) fn header(ui: &mut egui::Ui, view: &Pane, area: Area, areas: &Areas, head: Head<'_>, commands: &mut Vec<CommandRef>) -> Rect {
    let Head { keyed, add, own } = head;
    let (moves, fold) = menu_of(view.panel_name().unwrap_or_default(), area, areas);
    let title = view.title();
    let folds = tf!("Fold {title}", title);
    let mut actions: Vec<Action<'_>> = own
        .iter()
        .map(|(icon, command, can)| {
            let (name, says) = table::said(command);
            let hover = can.map_or_else(|why| Hover::from(text(why)), |()| Hover::new(name, None).says(says));
            Action { icon: *icon, name, hover, enabled: can.is_ok() }
        })
        .collect();
    actions.extend(fold.as_ref().map(|_| Action { icon: Icon::Fold, name: &folds, hover: tl!("Fold").into(), enabled: true }));
    let mut row = |ui: &mut egui::Ui, label: &str, can: Result<(), &str>, command: &CommandRef| {
        if context::named(ui, label, None, can.map_err(|why| text(why).to_owned())) {
            commands.push(command.clone());
        }
    };
    let shown = panel_header::show(ui, view.panel_name().unwrap_or_default(), &title, keyed, &actions, add, |ui| {
        own.iter().for_each(|(_, command, can)| row(ui, table::said(command).0, *can, command));
        if !own.is_empty() {
            ui.separator();
        }
        ui.menu_button(tl!("Move to"), |ui| moves.iter().for_each(|(label, command)| row(ui, text(label), Ok(()), command)));
        if let Some(fold) = &fold {
            row(ui, tl!("Fold"), Ok(()), fold);
        }
    });
    // The fold is after the commands of the view.
    commands.extend(shown.chosen.and_then(|at| own.get(at).map(|(_, command, _)| command.clone()).or(fold)));
    if let Some(source) = shown.dragged {
        drag_view(ui, source, view);
    }
    shown.body
}
