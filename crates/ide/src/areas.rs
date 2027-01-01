//! The areas of the window (ide.md 2): the left, the bottom and the right one hold the views, around a centre that holds
//! the tabs of the functions and of the types and never goes away. They are one split tree of the dock: this module alone
//! builds it, reads the areas back from it, and says where a pane may go.
//!
//! A view is always in the layout: an area folded is not drawn ([`Areas::folded`], [`Areas::hidden`]), so it keeps its
//! views, its size and the view it showed. Beside it, on the bars of icons (`crate::bars`), each view has its icon, unless the
//! user took it off ([`Areas::keeps`]). A narrow window folds every area but the one called back last, and remembers what
//! was shown before ([`Areas::fit`]). While every function has its window, the window of the project is a column
//! ([`Areas::set_column`]): the left area over the bottom one, whatever the layout says, which stays as it is.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use craft_behavior::CancelReason;
use craft_behavior::dock::{
    Action, DockError, DockPlacement, DockSide, Layout, Node, PanelState, Permissions, SplitSize, Workspace, first_active, tree_panels,
};
use craft_behavior::flow::Axis;
use craft_ui_contract::runtime::drag;
use craft_ui_panels::docking::{DockDrag as _, DockSpot, DockTargets, GroupDrag, PanelDrag};
use kit_i18n::{Said, en, says};
use serde::{Deserialize, Serialize};

use crate::pane::{self, PANELS, Pane};

/// An area of the window beside its centre.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Area {
    Left,
    Bottom,
    Right,
}

/// The areas, with their names in the commands (commands.md 6.7) and in the menus.
pub const AREAS: &[(Area, &str, &str)] = &[
    (Area::Left, Area::Left.name(), Area::Left.label()),
    (Area::Bottom, Area::Bottom.name(), Area::Bottom.label()),
    (Area::Right, Area::Right.name(), Area::Right.label()),
];

/// The names of the areas in the commands, for a message.
pub(crate) fn names() -> String {
    AREAS.iter().map(|(_, name, _)| *name).collect::<Vec<_>>().join(", ")
}

/// Whether a view has an icon on the bar of `area`: `Console` and `Debug` have none at the bottom, where their tabs are always
/// beside that of `Run` (ide.md 2).
pub(crate) fn has_icon(view: &Pane, area: Area) -> bool {
    !(matches!(view, Pane::Console | Pane::Debug) && area == Area::Bottom)
}

/// Why the window has no `Agent` (ide.md 8).
fn agent_without_ai() -> Said {
    says!("{agent}: AI is off in {settings}", agent = says!("Agent"), settings = says!("Settings"))
}
/// Why the column does not show the `Inspector` (ide.md 9).
fn inspector_in_windows() -> Said {
    says!("{inspector}: each function has it in its own window", inspector = says!("Inspector"))
}

/// The most groups of tabs that the centre is split in (ide.md 2).
const CENTRE_GROUPS: usize = 2;

/// The width of the window, in points, under which it is narrow (ide.md 2).
const NARROW: f32 = 1000.0;

/// What the window itself may do with a pane, by a command: all of it. What a gesture may do is less ([`Rules`]).
pub(crate) const BY_COMMAND: fn(&Pane) -> Permissions = |_| Permissions::ALL;

impl Area {
    /// Its name in the commands.
    pub const fn name(self) -> &'static str {
        match self {
            Area::Left => "left",
            Area::Bottom => "bottom",
            Area::Right => "right",
        }
    }

    /// Its name in the window.
    pub const fn label(self) -> &'static str {
        match self {
            Area::Left => en!("Left area"),
            Area::Bottom => en!("Bottom area"),
            Area::Right => en!("Right area"),
        }
    }

    /// The area of this name of `view.move_panel`.
    pub(crate) fn named(name: &str) -> Option<Area> {
        AREAS.iter().find(|(_, id, _)| *id == name).map(|(area, _, _)| *area)
    }

    /// The area where the layout of ide.md 2 puts a view.
    pub(crate) fn home(view: &Pane) -> Area {
        match view {
            Pane::Inspector | Pane::Agent => Area::Right,
            Pane::Problems | Pane::Run | Pane::Console | Pane::Debug => Area::Bottom,
            Pane::Project | Pane::Palette | Pane::Search | Pane::Build => Area::Left,
            // These are of the centre: no area is theirs.
            Pane::Start | Pane::Centre | Pane::Function(_) | Pane::Type(_) | Pane::Library(_) => Area::Left,
        }
    }
}

/// What an area holds: its views, the one it shows, and its size, a width or, at the bottom, a height.
#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    pub views: Vec<Pane>,
    pub active: Option<Pane>,
    pub size: f32,
}

impl Zone {
    fn new(size: f32) -> Zone {
        Zone { views: Vec::new(), active: None, size }
    }

    /// Its group of tabs, of the views that `keeps` tells and of the one shown; none without a view.
    fn tabs(&self, keeps: impl Fn(&Pane) -> bool) -> Option<Node<Pane>> {
        let views: Vec<Pane> = self.views.iter().filter(|view| keeps(view) || self.active.as_ref() == Some(view)).cloned().collect();
        let shown = views.iter().position(|view| Some(view) == self.active.as_ref()).unwrap_or(0);
        (!views.is_empty()).then(|| Node::tabs(views, shown))
    }
}

/// The three areas, and the centre as the tree has it: none when it holds nothing.
#[derive(Clone, Debug, PartialEq)]
pub struct Zones {
    pub left: Zone,
    pub bottom: Zone,
    pub right: Zone,
    pub centre: Option<Node<Pane>>,
}

impl Default for Zones {
    /// The layout of ide.md 2, its centre empty.
    fn default() -> Zones {
        let mut zones = Zones::empty();
        for (view, _, _) in PANELS {
            zones.push(Area::home(view), view.clone());
        }
        zones
    }
}

impl Zones {
    fn empty() -> Zones {
        Zones { left: Zone::new(240.0), bottom: Zone::new(180.0), right: Zone::new(280.0), centre: None }
    }

    pub fn zone(&self, area: Area) -> &Zone {
        match area {
            Area::Left => &self.left,
            Area::Bottom => &self.bottom,
            Area::Right => &self.right,
        }
    }

    fn zone_mut(&mut self, area: Area) -> &mut Zone {
        match area {
            Area::Left => &mut self.left,
            Area::Bottom => &mut self.bottom,
            Area::Right => &mut self.right,
        }
    }

    fn push(&mut self, area: Area, view: Pane) {
        self.zone_mut(area).views.push(view);
    }

    /// The area that holds a view.
    pub fn area_of(&self, view: &Pane) -> Option<Area> {
        AREAS.iter().map(|(area, _, _)| *area).find(|area| self.zone(*area).views.contains(view))
    }

    /// Whether a view has an icon where it is ([`has_icon`]).
    pub(crate) fn has_icon(&self, view: &Pane) -> bool {
        self.area_of(view).is_none_or(|area| has_icon(view, area))
    }

    /// Reads the areas of any layout, one of LabCraft 0.8 included: what is beside the centre is in the area of that side,
    /// and a view that floats, or stands among the tabs of the centre, in the area where ide.md 2 puts it.
    pub fn read(layout: &Layout<Pane>) -> Zones {
        let mut zones = Zones::empty();
        let mut at = layout.root.as_ref();
        while let Some(Node::Split { axis, size, first, second, .. }) = at {
            let centre_first = match (holds_centre(first), holds_centre(second)) {
                (true, false) => true,
                (false, true) => false,
                _ => break,
            };
            let (centre, side) = if centre_first { (first, second) } else { (second, first) };
            let area = match axis {
                Axis::Y => Area::Bottom,
                _ if centre_first => Area::Right,
                _ => Area::Left,
            };
            let zone = zones.zone_mut(area);
            // The size of the group nearest the edge of the window, when an area of 0.8 had several.
            if zone.views.is_empty()
                && let (SplitSize::FixedSecond(points), true) | (SplitSize::FixedFirst(points), false) = (size, centre_first)
            {
                zone.size = *points;
            }
            if zone.active.is_none() {
                zone.active = first_active(side).cloned();
            }
            zone.views.extend(tree_panels(side).into_iter().cloned());
            at = Some(&**centre);
        }
        let mut centre = Layout::new(at.cloned(), Vec::new());
        let strays: Vec<Pane> = centre.panels().into_iter().filter(|pane| !pane.is_centre()).cloned().collect();
        for view in strays {
            let _ = centre.apply(Action::close(view.clone()));
            zones.push(Area::home(&view), view);
        }
        zones.centre = centre.root.take().filter(holds_centre);
        for window in &layout.floating {
            for view in window.panels().filter(|pane| !pane.is_centre()) {
                zones.push(Area::home(view), view.clone());
            }
        }
        zones
    }

    /// The tree of the dock: the bottom area under the centre, the right and the left one over the whole height.
    fn build(&self) -> Node<Pane> {
        let mut node = self.centre.clone().unwrap_or_else(|| Node::tabs(vec![Pane::Centre], 0));
        for area in [Area::Bottom, Area::Right, Area::Left] {
            let zone = self.zone(area);
            let Some(tabs) = zone.tabs(|_| true) else { continue };
            // Y stacks the children, the first on top; X puts them side by side, the first at the start.
            node = match area {
                Area::Bottom => Node::split(Axis::Y, SplitSize::FixedSecond(zone.size), node, tabs),
                Area::Right => Node::split(Axis::X, SplitSize::FixedSecond(zone.size), node, tabs),
                Area::Left => Node::split(Axis::X, SplitSize::FixedFirst(zone.size), tabs, node),
            };
        }
        node
    }

    /// The tree of the column (ide.md 9): the left area over the bottom one when it is shown, `height` high, and no centre.
    /// `keeps`: whether a view has a tab.
    pub fn column(&self, bottom: Option<f32>, keeps: impl Fn(&Pane) -> bool) -> Layout<Pane> {
        let below = bottom.and_then(|height| Some((height, self.bottom.tabs(&keeps)?)));
        let root = match (self.left.tabs(&keeps), below) {
            (Some(left), Some((height, below))) => Some(Node::split(Axis::Y, SplitSize::FixedSecond(height), left, below)),
            (left, below) => left.or(below.map(|(_, below)| below)),
        };
        Layout::new(root, Vec::new())
    }

    /// The layout of these areas, with no window.
    pub fn layout(&self) -> Layout<Pane> {
        Layout::new(Some(self.build()), Vec::new())
    }
}

fn holds_centre(node: &Node<Pane>) -> bool {
    tree_panels(node).into_iter().any(Pane::is_centre)
}

/// How many of these groups are of the centre.
fn centre_groups(groups: &[(Vec<Pane>, Option<Pane>)]) -> usize {
    groups.iter().filter(|(group, _)| group.iter().any(Pane::is_centre)).count()
}

/// The panes of the centre: the tabs that no window holds.
pub(crate) fn centre(layout: &Layout<Pane>) -> Vec<Pane> {
    layout.panels().into_iter().filter(|pane| pane.is_centre() && !pane::is_floating(layout, pane)).cloned().collect()
}

/// Whether the layout keeps the rules of ide.md 2: every view is once in an area and an area is one group of tabs, no
/// group mixes them with the tabs of the centre, the centre has one group or two, and only the tab of a file has a window.
pub fn sound(layout: &Layout<Pane>) -> Result<(), String> {
    layout.validate().map_err(|error| format!("{error:?}"))?;
    if let Some(pane) = pane::floating(layout).into_iter().find(|pane| !pane.is_tab()) {
        return Err(format!("{pane:?} floats"));
    }
    if let Some(window) = layout.floating.iter().find(|window| window.panels().count() > 1) {
        return Err(format!("a window with several tabs: {:?}", window.panels().collect::<Vec<_>>()));
    }
    if let Some((view, _, _)) = PANELS.iter().find(|(view, _, _)| !layout.contains(view)) {
        return Err(format!("{view:?} is lost"));
    }
    let groups = pane::groups(layout);
    let of_centre = centre_groups(&groups);
    if let Some((group, _)) = groups.iter().find(|(group, _)| group.iter().any(Pane::is_centre) && !group.iter().all(Pane::is_centre)) {
        return Err(format!("a view among the tabs of the centre: {group:?}"));
    }
    if !(1..=CENTRE_GROUPS).contains(&of_centre) {
        return Err(format!("{of_centre} groups in the centre"));
    }
    let zones = Zones::read(layout);
    let filled = AREAS.iter().filter(|(area, _, _)| !zones.zone(*area).views.is_empty()).count();
    if groups.len() != of_centre + filled {
        return Err(format!("{} groups for {filled} areas", groups.len() - of_centre));
    }
    Ok(())
}

/// The layout of ide.md 2, its centre empty.
pub fn default_workspace() -> Workspace<Pane> {
    Workspace::new(Zones::default().layout())
}

/// The layout kept by the settings, one of LabCraft 0.8 included, made areas: each view is in its area, none lost and none
/// twice, the centre is empty (the session holds the tabs), and nothing floats. A view that 0.8 had hidden comes back
/// behind the others, and one that the layout does not know yet behind them all, in an area as wide as `sizes` says when it held
/// no view. The areas returned are those that showed no view: they open folded.
///
/// A layout that does not validate is the default one. So is one written before LabCraft 0.5.0 (a version before
/// `Workspace::VERSION`): the settings of that release could write a part of the layout twice (a split and a group of tabs
/// at one place), which reads back with every panel hidden.
pub(crate) fn restored(saved: Option<&Workspace<Pane>>, sizes: &BTreeMap<Area, f32>) -> (Workspace<Pane>, BTreeSet<Area>) {
    let sound = |saved: &&Workspace<Pane>| saved.version() >= Workspace::<Pane>::VERSION && saved.validate().is_ok();
    let Some(saved) = saved.filter(sound) else { return (default_workspace(), BTreeSet::new()) };
    let was_hidden = |view: &Pane| saved.hidden().iter().any(|(hidden, _)| hidden == view);
    let shown_by = Zones::read(saved.layout());
    // Each view hidden, back where it was: only to know in which area.
    let mut whole = saved.clone();
    for (view, _, _) in PANELS.iter().filter(|(view, _, _)| was_hidden(view)) {
        let _ = whole.set_visible(view.clone(), true, None, false, BY_COMMAND);
    }
    let mut zones = Zones::read(whole.layout());
    let new: Vec<&Pane> = PANELS.iter().map(|(view, _, _)| view).filter(|view| zones.area_of(view).is_none()).collect();
    for view in &new {
        let zone = zones.zone_mut(Area::home(view));
        if zone.views.is_empty()
            && let Some(size) = sizes.get(&Area::home(view)).filter(|size| size.is_finite() && **size > 0.0)
        {
            zone.size = *size;
        }
        zone.views.push((*view).clone());
    }
    zones.centre = None;
    let mut folded = BTreeSet::new();
    for (area, _, _) in AREAS {
        let zone = zones.zone_mut(*area);
        zone.views.sort_by_key(|view| (new.contains(&view), was_hidden(view)));
        let active = shown_by.zone(*area).active.clone().filter(|view| zone.views.contains(view));
        zone.active = active.or_else(|| zone.views.first().cloned());
        if zone.views.first().is_some_and(|view| new.contains(&view) || was_hidden(view)) {
            folded.insert(*area);
        }
    }
    (Workspace::new(zones.layout()), folded)
}

/// The layout as the settings keep it: the areas around the start page. The tabs and the windows of the functions are the
/// session's.
pub fn to_save(workspace: &Workspace<Pane>) -> Workspace<Pane> {
    let zones = Zones { centre: Some(Node::tabs(vec![Pane::Start], 0)), ..Zones::read(workspace.layout()) };
    Workspace::new(zones.layout())
}

/// Changes the layout, and keeps its centre: when the last tab leaves it, by any way, it is empty and stays there; when
/// one comes, it is no longer empty.
pub(crate) fn apply(
    workspace: &mut Workspace<Pane>,
    action: Action<Pane>,
    permissions: impl Fn(&Pane) -> Permissions,
) -> Result<Vec<Pane>, DockError> {
    if let [last] = centre(workspace.layout()).as_slice()
        && *last != Pane::Centre
    {
        // The last one: tried first, so that the empty centre is in its group before it leaves.
        let mut after = workspace.layout().clone();
        after.apply_with_permissions(action.clone(), &permissions)?;
        if centre(&after).is_empty() {
            workspace.apply(Action::open(Pane::Centre, Some(last.clone())), false, BY_COMMAND)?;
        }
    }
    let closed = workspace.apply(action, false, permissions);
    let left = centre(workspace.layout());
    if left.len() > 1 && left.contains(&Pane::Centre) {
        let _ = workspace.apply(Action::close(Pane::Centre), false, BY_COMMAND);
        workspace.forget_hidden(|pane| *pane == Pane::Centre);
    }
    closed
}

/// Opens a tab in the centre, beside those of the files, else in the place of what it holds.
pub(crate) fn open_in_centre(workspace: &mut Workspace<Pane>, pane: Pane) -> Result<Vec<Pane>, DockError> {
    let tabs = centre(workspace.layout());
    let anchor = tabs.iter().find(|tab| tab.is_tab()).or(tabs.first()).cloned();
    // The dock would put one closed before back where it was: a window, or a group more than the centre has.
    workspace.forget_hidden(|closed| *closed == pane);
    apply(workspace, Action::open(pane, anchor), BY_COMMAND)
}

/// Builds the tree of the layout again, around the same windows. Not `Workspace::replace`, which would make the detached windows
/// new ones.
fn around_the_windows(workspace: &mut Workspace<Pane>, zones: &Zones) {
    let layout = Layout::new(Some(zones.build()), workspace.layout().floating.clone());
    let floor = workspace.layout().window_floor();
    *workspace = Workspace::from_parts(layout, workspace.hidden().to_vec(), workspace.floated().to_vec());
    workspace.raise_window_floor(floor);
}

/// A view dragged by its icon on a bar, or by its header: the areas and the bars take it. A tab dragged is the dock's.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ViewDrag(pub Pane);

/// Where the dock drew a group: the pane shown, its body, and the height of the strip of tabs over it, 0 for none.
#[derive(Clone, Debug)]
struct Drawn {
    pane: Pane,
    body: egui::Rect,
    strip: f32,
}

/// The areas of the column that the window of the project is while every function has its window (ide.md 9).
#[derive(Clone, Debug, Default, PartialEq)]
struct Column {
    /// The view chosen for its top; none, the one that the left area shows.
    top: Option<Pane>,
    /// Its bottom is shown: folded until it is asked for.
    bottom: bool,
}

/// How the window shows its areas.
#[derive(Clone, Debug, Default)]
enum Mode {
    /// As `folded` says.
    #[default]
    Whole,
    /// In a narrow window, the one area called back, if any: every other is folded, whatever `folded` says.
    Narrow(Option<Area>),
    /// The window is the column, which folds and shows in its own way.
    Column(Column),
}

/// What the window keeps of its areas beside the layout of the dock.
#[derive(Clone, Debug, Default)]
pub(crate) struct Areas {
    /// The areas folded, kept in the settings of the user.
    folded: BTreeSet<Area>,
    /// The views whose icon the user took off its bar, kept in the settings.
    off: Vec<Pane>,
    /// The size of each area when it last held a view: an area that a view comes back to has it again.
    sizes: BTreeMap<Area, f32>,
    /// The window shows nothing of AI: it has no `Agent`, which keeps its place in the layout.
    without_ai: bool,
    mode: Mode,
    /// The pane whose tab, whose window, whose icon or whose header is dragged now.
    dragged: Option<Pane>,
    /// Where the dock drew each group at this frame.
    bodies: Vec<Drawn>,
}

impl Areas {
    /// From the settings of the user: the areas folded, the views off the bars, and the sizes of the areas with no view.
    pub fn new(folded: BTreeSet<Area>, off: &[Pane], sizes: &BTreeMap<Area, f32>, layout: &Layout<Pane>) -> Areas {
        let zones = Zones::read(layout);
        let had = |view: &&Pane| off.contains(view) && zones.has_icon(view);
        let off = PANELS.iter().map(|(view, _, _)| view).filter(had).cloned().collect();
        let sizes = sizes.iter().filter(|(_, size)| size.is_finite() && **size > 0.0).map(|(area, size)| (*area, *size)).collect();
        Areas { folded, off, sizes, ..Areas::default() }
    }

    /// The areas folded in a window that is not narrow, as the settings keep them.
    pub fn folded(&self) -> &BTreeSet<Area> {
        &self.folded
    }

    /// The views whose icon is off its bar, as the settings keep them.
    pub fn off(&self) -> &[Pane] {
        &self.off
    }

    /// The sizes of the areas that hold no view, as the settings keep them: the layout has those of the others.
    pub fn sizes_of_empty(&self, layout: &Layout<Pane>) -> BTreeMap<Area, f32> {
        let zones = Zones::read(layout);
        self.sizes.iter().filter(|(area, _)| zones.zone(**area).views.is_empty()).map(|(area, size)| (*area, *size)).collect()
    }

    /// Takes, at each frame, whether the window shows AI: without it, an area that showed `Agent` shows another view, and folds
    /// when no other has its icon. Whether that changed something.
    pub fn set_ai(&mut self, workspace: &mut Arc<Workspace<Pane>>, on: bool) -> bool {
        self.without_ai = !on;
        if on {
            return false;
        }
        let zones = Zones::read(workspace.layout());
        let Some(area) = zones.area_of(&Pane::Agent).filter(|area| zones.zone(*area).active.as_ref() == Some(&Pane::Agent)) else { return false };
        let zone = zones.zone(area);
        // Alone in its area, it stays: the area has nothing to show and is not drawn.
        let Some(other) = zone.views.iter().find(|view| **view != Pane::Agent) else { return false };
        let workspace = Arc::make_mut(workspace);
        // The area that folds shows it no longer either.
        let _ = workspace.apply(Action::activate(other.clone()), false, BY_COMMAND);
        self.show_kept(workspace, zone, area);
        true
    }

    /// Notes the size of each area, before what may take its last view away, and returns the areas for [`Areas::settle`].
    pub fn note_sizes(&mut self, layout: &Layout<Pane>) -> Zones {
        let zones = Zones::read(layout);
        let filled = AREAS.iter().map(|(area, _, _)| (*area, zones.zone(*area))).filter(|(_, zone)| !zone.views.is_empty());
        self.sizes.extend(filled.map(|(area, zone)| (area, zone.size)));
        zones
    }

    /// Once views have moved: an area that the view it showed has left, `before` the move, shows one that has its icon. The
    /// dock takes the neighbour, whose icon may be off. `Console` leaves `Run` in front, the end of the run beside its lines.
    pub fn settle(&mut self, workspace: &mut Workspace<Pane>, before: &Zones) {
        let zones = Zones::read(workspace.layout());
        self.off.retain(|view| zones.has_icon(view));
        for (area, _, _) in AREAS {
            let zone = zones.zone(*area);
            let Some(left) = before.zone(*area).active.as_ref().filter(|view| !zone.views.contains(view)) else { continue };
            if *left == Pane::Console && zone.views.contains(&Pane::Run) && self.offers(&Pane::Run) {
                let _ = workspace.apply(Action::activate(Pane::Run), false, BY_COMMAND);
            } else if zone.active.as_ref().is_some_and(|shown| !self.offers(shown)) {
                self.show_kept(workspace, zone, *area);
            }
        }
    }

    /// Whether an area may show a view that nobody asked for: one that the window has, whose icon is not off.
    fn offers(&self, view: &Pane) -> bool {
        self.keeps(view) && self.gone(view).is_none()
    }

    /// Makes an area show the first of its views that has its icon, or fold when none has.
    fn show_kept(&mut self, workspace: &mut Workspace<Pane>, zone: &Zone, area: Area) {
        if let Some(kept) = zone.views.iter().find(|view| self.offers(view)) {
            let _ = workspace.apply(Action::activate(kept.clone()), false, BY_COMMAND);
        } else {
            self.fold(area);
            self.folded.insert(area);
        }
    }

    /// Takes the width of the window: narrow, it folds the areas; wide again, it shows those shown before.
    pub fn fit(&mut self, width: f32) {
        let narrow = width < NARROW;
        if !self.is_column() && narrow != self.is_narrow() {
            self.mode = if narrow { Mode::Narrow(None) } else { Mode::Whole };
        }
    }

    pub fn is_narrow(&self) -> bool {
        matches!(self.mode, Mode::Narrow(_))
    }

    /// Makes the window the column, or a whole window again. The rule of a narrow window does not hold for the column.
    pub fn set_column(&mut self, on: bool) {
        if on != self.is_column() {
            self.mode = if on { Mode::Column(Column::default()) } else { Mode::Whole };
        }
    }

    pub fn is_column(&self) -> bool {
        matches!(self.mode, Mode::Column(_))
    }

    /// Whether the window has this area: the column has no right one.
    pub fn has(&self, area: Area) -> bool {
        !(self.is_column() && area == Area::Right)
    }

    /// Whether this area folds: the top of the column stays.
    pub fn folds(&self, area: Area) -> bool {
        !(self.is_column() && area == Area::Left)
    }

    /// Whether the areas have this view.
    pub fn has_view(&self, view: &Pane) -> bool {
        self.why_not(view).is_none()
    }

    /// Why the areas do not have this view, when they do not: `Inspector` is not in the column, where each function has it in its
    /// window, and `Agent` is nowhere without AI.
    pub fn why_not(&self, view: &Pane) -> Option<Said> {
        match view {
            Pane::Inspector if self.is_column() => Some(inspector_in_windows()),
            _ => self.gone(view),
        }
    }

    /// Why the window has nothing of this view, nor its icon to choose, when it does not have it: `Agent` without AI.
    pub fn gone(&self, view: &Pane) -> Option<Said> {
        (self.without_ai && *view == Pane::Agent).then(agent_without_ai)
    }

    /// The areas as the window shows them: those of the layout, without the views that the window does not have; in the column,
    /// the views of the left and of the right area at its top.
    pub fn zones(&self, layout: &Layout<Pane>) -> Zones {
        let mut zones = Zones::read(layout);
        if let Mode::Column(column) = &self.mode {
            let right = std::mem::take(&mut zones.right.views);
            zones.right.active = None;
            zones.left.views.extend(right);
            if column.top.is_some() {
                zones.left.active.clone_from(&column.top);
            }
        }
        for zone in [&mut zones.left, &mut zones.bottom, &mut zones.right] {
            zone.views.retain(|view| self.has_view(view));
            zone.active = zone.active.take().filter(|view| zone.views.contains(view)).or_else(|| zone.views.first().cloned());
        }
        zones
    }

    /// Whether an area is folded now.
    pub fn is_folded(&self, area: Area) -> bool {
        match &self.mode {
            Mode::Whole => self.folded.contains(&area),
            Mode::Narrow(called) => *called != Some(area),
            Mode::Column(column) => match area {
                Area::Left => false,
                Area::Bottom => !column.bottom,
                Area::Right => true,
            },
        }
    }

    /// Unfolds an area; whether that changed something.
    fn unfold(&mut self, area: Area) -> bool {
        match &mut self.mode {
            Mode::Whole => self.folded.remove(&area),
            Mode::Narrow(called) => called.replace(area) != Some(area),
            Mode::Column(column) => area == Area::Bottom && !std::mem::replace(&mut column.bottom, true),
        }
    }

    /// Folds an area; whether that changed something.
    fn fold(&mut self, area: Area) -> bool {
        match &mut self.mode {
            Mode::Whole => self.folded.insert(area),
            Mode::Narrow(called) => called.take_if(|called| *called == area).is_some(),
            Mode::Column(column) => area == Area::Bottom && std::mem::take(&mut column.bottom),
        }
    }

    /// Shows or folds an area; with no `on`, the other of the two. Whether that changed something: none for an area with no
    /// view, which has nothing to show.
    pub fn set_area(&mut self, layout: &Layout<Pane>, area: Area, on: Option<bool>) -> Option<bool> {
        if self.zones(layout).zone(area).views.is_empty() {
            return None;
        }
        Some(if on.unwrap_or(self.is_folded(area)) { self.unfold(area) } else { self.fold(area) })
    }

    /// Whether the bar keeps the icon of a view. Without it, the view has its icon, and its tab, only while it is shown. A view
    /// that comes where it has no icon ([`has_icon`]) is kept.
    pub fn keeps(&self, view: &Pane) -> bool {
        !self.off.contains(view)
    }

    /// Takes the icon of a view off its bar, or puts it back; with no `on`, the other of the two. An area that showed the
    /// view shows another that has its icon, or folds. Whether that changed something.
    pub fn keep(&mut self, workspace: &mut Workspace<Pane>, view: &Pane, on: Option<bool>) -> bool {
        let kept = self.keeps(view);
        let zones = Zones::read(workspace.layout());
        if !zones.has_icon(view) || on.unwrap_or(!kept) == kept {
            return false;
        }
        if !kept {
            self.off.retain(|off| off != view);
            return true;
        }
        self.off.push(view.clone());
        if let Mode::Column(column) = &mut self.mode {
            column.top.take_if(|top| top == view);
        }
        if let Some(area) = zones.area_of(view)
            && zones.zone(area).active.as_ref() == Some(view)
        {
            self.show_kept(workspace, zones.zone(area), area);
        }
        true
    }

    /// Puts every icon back on the bars; whether one was off.
    pub fn reset_bars(&mut self) -> bool {
        !std::mem::take(&mut self.off).is_empty()
    }

    /// The layout of ide.md 2, no area folded, every icon on the bars; the tabs of the centre in one group, `front` shown.
    /// The windows go, unless `windows` keeps them.
    pub fn reset(&mut self, workspace: &mut Workspace<Pane>, front: Option<&Pane>, windows: bool) {
        let tabs = centre(workspace.layout());
        let shown = front.and_then(|front| tabs.iter().position(|tab| tab == front)).unwrap_or(0);
        let centre = (!tabs.is_empty()).then(|| Node::tabs(tabs, shown));
        let zones = Zones { centre, ..Zones::default() };
        if windows {
            around_the_windows(workspace, &zones);
        } else {
            workspace.replace(Workspace::new(zones.layout()));
        }
        if let Mode::Column(column) = &mut self.mode {
            *column = Column::default();
        }
        self.folded.clear();
        self.off.clear();
        self.sizes.clear();
    }

    /// Whether the user sees a view: its area is not folded, and shows it.
    pub fn shows(&self, layout: &Layout<Pane>, view: &Pane) -> bool {
        self.shows_in(&self.zones(layout), view)
    }

    /// [`Areas::shows`], in areas already read.
    pub fn shows_in(&self, zones: &Zones, view: &Pane) -> bool {
        zones.area_of(view).is_some_and(|area| !self.is_folded(area) && zones.zone(area).active.as_ref() == Some(view))
    }

    /// The views that the dock does not draw: those that the window does not have, those of the areas folded, and those of the
    /// others that are off their bar, but the one shown, so that they have no tab.
    pub fn hidden(&self, zones: &Zones) -> Vec<Pane> {
        let mut hidden: Vec<Pane> = PANELS.iter().map(|(view, _, _)| view).filter(|view| !self.has_view(view)).cloned().collect();
        for (area, _, _) in AREAS {
            let zone = zones.zone(*area);
            let folded = self.is_folded(*area);
            hidden.extend(zone.views.iter().filter(|view| folded || !self.keeps(view) && zone.active.as_ref() != Some(view)).cloned());
        }
        hidden
    }

    /// Shows a view: its area unfolds, and the view comes in front of the others. Whether that changed something.
    pub fn show(&mut self, workspace: &mut Workspace<Pane>, view: &Pane) -> bool {
        let Some(area) = self.zones(workspace.layout()).area_of(view) else { return false };
        // The top of the column does not fold.
        let top = area == Area::Left && self.is_column();
        let unfolded = !top && self.unfold(area);
        self.bring_forward(workspace, view) || unfolded
    }

    /// Puts a view in front of the others of its area, which stays folded when it is. Whether that changed something.
    pub fn bring_forward(&mut self, workspace: &mut Workspace<Pane>, view: &Pane) -> bool {
        let Some(area) = self.zones(workspace.layout()).area_of(view) else { return false };
        if area == Area::Left
            && let Mode::Column(column) = &mut self.mode
        {
            return column.top.replace(view.clone()).as_ref() != Some(view);
        }
        let behind = workspace.layout().panel_state(view) != PanelState::Front;
        behind && workspace.apply(Action::activate(view.clone()), false, BY_COMMAND).is_ok()
    }

    /// Puts `Run` in front for a run that the user starts, unless its area shows `Console`, where they read the lines of the
    /// run (ide.md 4). Whether that changed something.
    pub fn bring_run(&mut self, workspace: &mut Workspace<Pane>) -> bool {
        let zones = self.zones(workspace.layout());
        let on_console = zones.area_of(&Pane::Run).is_some_and(|area| zones.zone(area).active == Some(Pane::Console));
        !on_console && self.bring_forward(workspace, &Pane::Run)
    }

    /// Shows a view, or folds its area; with no `on`, the other of the two. A view that is not seen already is left as it is.
    /// Whether that changed something.
    pub fn set_shown(&mut self, workspace: &mut Workspace<Pane>, view: &Pane, on: Option<bool>) -> bool {
        let seen = self.shows(workspace.layout(), view);
        if on.unwrap_or(!seen) {
            return self.show(workspace, view);
        }
        seen && self.zones(workspace.layout()).area_of(view).is_some_and(|area| self.fold(area))
    }

    /// Moves a view to an area, and shows it there, as its last tab. Whether that changed something.
    pub fn move_to(&mut self, workspace: &mut Workspace<Pane>, view: &Pane, to: Area) -> bool {
        let before = self.note_sizes(workspace.layout());
        let mut zones = before.clone();
        let Some(from) = zones.area_of(view) else { return false };
        if from != to {
            if let Some(anchor) = zones.zone(to).views.last() {
                let moved = Action::move_beside(view.clone(), anchor.clone(), DockPlacement::tab(None));
                if workspace.apply(moved, false, BY_COMMAND).is_err() {
                    return false;
                }
            } else {
                // The area has no group in the tree: the tree is built again, around the same centre and the same windows.
                zones.zone_mut(from).views.retain(|other| other != view);
                zones.push(to, view.clone());
                if let Some(size) = self.sizes.get(&to) {
                    zones.zone_mut(to).size = *size;
                }
                around_the_windows(workspace, &zones);
            }
            // An area that goes is not folded when a view brings it back.
            if zones.zone(from).views.iter().all(|other| other == view) {
                self.folded.remove(&from);
            }
            self.settle(workspace, &before);
        }
        self.show(workspace, view) || from != to
    }

    /// Reads what is dragged, once the dock is drawn: the next frame lets it go where it may. The empty part of a strip of
    /// tabs moves nothing (ide.md 2), where the dock would move the whole group: that drag ends as it starts.
    pub fn follow_drag(&mut self, ctx: &egui::Context, layout: &Layout<Pane>) {
        let tab = drag::active::<PanelDrag>(ctx).and_then(|drag| drag.unit(layout));
        let group = drag::active::<GroupDrag<Pane>>(ctx).and_then(|drag| drag.unit(layout));
        let stays = group.as_ref().is_some_and(|unit| !pane::is_floating(layout, unit.lead()));
        if stays {
            drag::cancel(ctx, CancelReason::Removed);
        }
        let view = drag::active::<ViewDrag>(ctx).map(|drag| drag.0.clone());
        self.dragged = view.or(tab.or(group).filter(|_| !stays).map(|unit| unit.lead().clone()));
    }

    /// The view dragged now, and the area that it is in.
    pub fn dragged_view(&self, layout: &Layout<Pane>) -> Option<(Pane, Area)> {
        let view = self.dragged.as_ref()?;
        Some((view.clone(), self.zones(layout).area_of(view)?))
    }

    /// Where each area is drawn, with its strip of tabs if it has one, while a view is dragged: what a view dragged by its
    /// icon or by its header is dropped on.
    pub fn drawn(&self, layout: &Layout<Pane>) -> Vec<(Area, egui::Rect)> {
        let zones = self.zones(layout);
        let area = |drawn: &Drawn| {
            let whole = egui::Rect::from_min_max(drawn.body.min - egui::vec2(0.0, drawn.strip), drawn.body.max);
            Some((zones.area_of(&drawn.pane)?, whole))
        };
        self.bodies.iter().filter_map(area).collect()
    }

    /// Notes where the dock draws the body of a group, under a strip of tabs of this height (0 for none), for
    /// [`Areas::whole_bodies`] and [`Areas::drawn`].
    pub fn drew(&mut self, pane: &Pane, body: egui::Rect, strip: f32) {
        if self.dragged.is_some() {
            self.bodies.push(Drawn { pane: pane.clone(), body, strip });
        }
    }

    /// Makes the whole body of a group take the tab dragged, where the group takes a tab and is not split: the dock keeps
    /// the outer thirds of a body for a split, and a drop there would do nothing. Called once the dock `dock` is drawn.
    pub fn whole_bodies(&mut self, ctx: &egui::Context, dock: egui::Id, layout: &Layout<Pane>) {
        let bodies = std::mem::take(&mut self.bodies);
        if self.dragged.is_none() {
            return;
        }
        let rules = self.rules(layout);
        for Drawn { pane, body, .. } in bodies.into_iter().filter(|drawn| !pane::is_floating(layout, &drawn.pane)) {
            let takes = rules.permissions(&pane, false);
            if takes.accepts_tabs && !takes.accepts_splits {
                // The one hides the spots of the dock under it, the other takes the drop in their place.
                DockTargets::register(ctx, dock, DockSpot::<Pane>::Blocked, body);
                DockTargets::register(ctx, dock, DockSpot::group(pane, DockSide::Center), body);
            }
        }
    }

    /// Where the panes may go while the dock is drawn.
    pub fn rules(&self, layout: &Layout<Pane>) -> Rules {
        let groups = pane::groups(layout);
        // The tab alone in its group leaves no group behind it.
        let alone = self.dragged.as_ref().is_some_and(|dragged| groups.iter().any(|(group, _)| group.as_slice() == std::slice::from_ref(dragged)));
        Rules {
            view: self.dragged.as_ref().is_some_and(|dragged| !dragged.is_centre()),
            tab: self.dragged.as_ref().is_some_and(Pane::is_centre),
            splits: centre_groups(&groups) < CENTRE_GROUPS || alone,
        }
    }
}

/// What is dragged, and what the centre takes: the dock reads the permissions of a pane from it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, craft_ui_contract::contract::PlainData)]
pub(crate) struct Rules {
    /// A view is dragged: the areas take it, and nothing else does.
    view: bool,
    /// A tab of the centre is dragged: the centre takes it, and nothing else does.
    tab: bool,
    /// The centre may be split once more.
    splits: bool,
}

impl Rules {
    /// The permissions the dock draws a pane with. A view stays in the areas, with no × (#278); the tab of a file may have
    /// a window, which takes no other tab (ide.md 9); the empty centre stays where it is.
    pub fn permissions(self, pane: &Pane, floating: bool) -> Permissions {
        if !pane.is_centre() {
            return Permissions::ALL.closable(false).floatable(false).accepts_splits(false).accepts_tabs(self.view);
        }
        let takes = self.tab && !floating;
        let splits = takes && self.splits && *pane != Pane::Centre;
        let tab = Permissions::ALL.accepts_tabs(takes).accepts_splits(splits).shares_column(!floating);
        if *pane == Pane::Centre { tab.movable(false).floatable(false).closable(false) } else { tab.floatable(pane.is_tab()) }
    }
}

#[cfg(test)]
mod tests {
    use craft_behavior::dock::{DockEdge, Target};

    use super::*;

    /// The layout that LabCraft 0.8 made by default, after these changes of its dock.
    fn of_0_8(actions: Vec<Action<Pane>>) -> Workspace<Pane> {
        let mut saved = to_save(&default_workspace());
        // It had no panel to come (ide.md 6), and `Console` was in `Run`.
        let new = [Pane::Search, Pane::Build, Pane::Console, Pane::Debug, Pane::Agent];
        for view in &new {
            saved.apply(Action::close(view.clone()), false, BY_COMMAND).unwrap();
        }
        saved.forget_hidden(|view| new.contains(view));
        for action in actions {
            saved.apply(action, false, BY_COMMAND).unwrap();
        }
        saved
    }

    /// A layout of 0.9 before `Console` was a view: it comes last in the bottom area, which stays shown.
    #[test]
    fn a_layout_without_console_opens_with_it_last_at_the_bottom() {
        let mut saved = to_save(&default_workspace());
        saved.apply(Action::close(Pane::Console), false, BY_COMMAND).unwrap();
        saved.forget_hidden(|view| *view == Pane::Console);
        let (opened, folded) = restored(Some(&saved), &BTreeMap::new());
        sound(opened.layout()).unwrap();
        assert_eq!(Zones::read(opened.layout()).bottom.views, [Pane::Problems, Pane::Run, Pane::Debug, Pane::Console]);
        assert!(folded.is_empty());
    }

    /// Each layout, and by hand from ide.md 2: the views of the left, the bottom and the right area, and the areas folded. The
    /// panels to come are the last of their area, and an area that held no view opens folded.
    #[test]
    fn a_layout_of_0_8_keeps_every_view_once_in_its_area() {
        use Pane::{Agent, Build, Console, Debug, Inspector, Palette, Problems, Project, Run, Search};
        let rect = egui::Rect::from_min_size(egui::pos2(300.0, 200.0), egui::vec2(300.0, 300.0));
        let close = |panes: &[Pane]| panes.iter().cloned().map(Action::close).collect::<Vec<_>>();
        let beside = |pane, anchor, side| vec![Action::move_beside(pane, anchor, DockPlacement::Split(side))];
        let (left, bottom, right) = (vec![Project, Palette, Search, Build], vec![Problems, Run, Console, Debug], vec![Inspector, Agent]);
        type Case = (&'static str, Vec<Action<Pane>>, [Vec<Pane>; 3], Vec<Area>);
        let cases: Vec<Case> = vec![
            ("the default", vec![], [left.clone(), bottom.clone(), right.clone()], vec![]),
            ("Palette floats", vec![Action::float(Palette, rect)], [left.clone(), bottom.clone(), right.clone()], vec![]),
            (
                "Inspector under Project",
                beside(Inspector, Project, DockSide::Bottom),
                [vec![Project, Palette, Inspector, Search, Build], bottom.clone(), vec![Agent]],
                vec![Area::Right],
            ),
            ("Run beside Problems", beside(Run, Problems, DockSide::End), [left.clone(), bottom.clone(), right.clone()], vec![]),
            (
                "Run among the tabs",
                vec![Action::move_beside(Run, Pane::Start, DockPlacement::tab(None))],
                [left.clone(), bottom.clone(), right.clone()],
                vec![],
            ),
            (
                "Palette on the right of the canvas",
                beside(Palette, Pane::Start, DockSide::End),
                [vec![Project, Search, Build], bottom.clone(), vec![Inspector, Palette, Agent]],
                vec![],
            ),
            (
                "Problems over the whole width, at the top",
                vec![Action::move_beside(Problems, Pane::Start, DockPlacement::Edge(DockSide::Top))],
                [left.clone(), bottom.clone(), right.clone()],
                vec![],
            ),
            (
                "Inspector in a column at the left edge",
                vec![Action::move_panel(Inspector, Target::new_dock(DockEdge::Start))],
                [vec![Inspector, Project, Palette, Search, Build], bottom.clone(), vec![Agent]],
                vec![Area::Right],
            ),
            ("Problems and Run hidden", close(&[Problems, Run]), [left.clone(), bottom.clone(), right.clone()], vec![Area::Bottom]),
            ("Project hidden", close(&[Project]), [vec![Palette, Project, Search, Build], bottom.clone(), right.clone()], vec![]),
            (
                "every panel hidden",
                close(&[Problems, Run, Project, Palette, Inspector]),
                [left.clone(), bottom.clone(), right.clone()],
                vec![Area::Left, Area::Bottom, Area::Right],
            ),
            (
                "Inspector moved to the left, then hidden",
                [beside(Inspector, Project, DockSide::Bottom), close(&[Inspector])].concat(),
                [vec![Project, Palette, Inspector, Search, Build], bottom.clone(), vec![Agent]],
                vec![Area::Right],
            ),
            // What closed the last tab could take the centre away (#891): no side of it is left to read.
            ("no centre", close(&[Pane::Start]), [left.clone(), bottom.clone(), right.clone()], vec![]),
        ];
        for (name, actions, areas, folded) in cases {
            // Through the text of the settings, as it is read.
            let text = serde_json::to_string(&of_0_8(actions)).unwrap();
            let (workspace, now_folded) = restored(serde_json::from_str(&text).ok().as_ref(), &BTreeMap::from([(Area::Right, 360.0)]));
            sound(workspace.layout()).unwrap_or_else(|why| panic!("{name}: {why}"));
            let zones = Zones::read(workspace.layout());
            // The width kept for the right area is that of one that held no view.
            let width = if zones.right.views == [Agent] { 360.0 } else { 280.0 };
            assert_eq!(zones.right.size, width, "{name}");
            assert_eq!([zones.left.views, zones.bottom.views, zones.right.views], areas, "{name}");
            assert_eq!(now_folded.iter().copied().collect::<Vec<_>>(), folded, "{name}");
            // What this version keeps reads back the same.
            let (again, _) = restored(Some(&to_save(&workspace)), &BTreeMap::new());
            assert_eq!(again.layout(), workspace.layout(), "{name}");
        }
    }

    #[test]
    fn a_saved_layout_that_does_not_read_is_the_default() {
        let default = || (default_workspace().layout().clone(), BTreeSet::new());
        let read = |saved: Option<Workspace<Pane>>| {
            let (workspace, folded) = restored(saved.as_ref(), &BTreeMap::new());
            (workspace.layout().clone(), folded)
        };
        let broken = Workspace::new(Layout::new(Some(Node::tabs(vec![Pane::Project, Pane::Project], 0)), Vec::new()));
        assert_eq!(read(Some(broken)), default());
        assert_eq!(read(None), default());
    }

    /// A layout of LabCraft 0.4 (version 2 of the workspace) is the default, all panels shown.
    #[test]
    fn a_layout_written_before_the_port_is_the_default() {
        let mut text = serde_json::to_value(of_0_8(vec![Action::close(Pane::Project)])).unwrap();
        text["version"] = serde_json::json!(2);
        let old: Workspace<Pane> = serde_json::from_value(text).unwrap();
        assert_eq!(old.version(), 2);
        let (workspace, folded) = restored(Some(&old), &BTreeMap::new());
        assert_eq!((workspace.layout(), folded), (default_workspace().layout(), BTreeSet::new()));
    }

    #[test]
    fn the_layout_kept_holds_no_tab() {
        let mut workspace = default_workspace();
        let main = Pane::Function("main".to_owned());
        apply(&mut workspace, Action::open(main.clone(), Some(Pane::Centre)), BY_COMMAND).unwrap();
        assert!(!workspace.layout().contains(&Pane::Centre), "no longer empty");
        let saved = to_save(&workspace);
        assert!(!saved.layout().contains(&main) && !saved.layout().contains(&Pane::Centre));
        assert!(saved.layout().contains(&Pane::Start), "the start page keeps the place of the tabs");
        assert_eq!(saved.validate(), Ok(()));
    }

    /// Whatever takes the last tab out of the centre leaves it there, empty, and the areas as they were.
    #[test]
    fn the_centre_never_goes_away() {
        let rect = egui::Rect::from_min_size(egui::pos2(300.0, 200.0), egui::vec2(300.0, 300.0));
        let main = Pane::Function("main".to_owned());
        for leave in [Action::close(main.clone()), Action::float(main.clone(), rect)] {
            let mut workspace = default_workspace();
            apply(&mut workspace, Action::open(main.clone(), Some(Pane::Centre)), BY_COMMAND).unwrap();
            apply(&mut workspace, leave, BY_COMMAND).unwrap();
            assert_eq!(centre(workspace.layout()), [Pane::Centre]);
            sound(workspace.layout()).unwrap();
            assert_eq!(workspace.layout().root, default_workspace().layout().root);
        }
    }
}
