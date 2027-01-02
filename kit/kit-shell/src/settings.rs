//! The settings view of the workbench (`docs/ide.md`, sections 2 and 11): the tabs of the stores, a rail of the groups
//! and one page that holds them all, every setting in the same row (its title and its help, then its control) with a
//! bar in the accent colour on the left of one that the shown store holds. The host gives the groups and their rows
//! as data, draws the lists that go under a row, and writes what comes back ([`Answer`]): the view knows no key.
//!
//! The layout follows the settings of Craft Anything (`storytold/craft-anything`, `settings_ui.rs`): a rail that
//! turns into a strip of tabs when the view is narrow, and labels of one width.

use egui::{Align, Key, Label, Rect, RichText, Role, Sense, Stroke, Ui, WidgetInfo, pos2, vec2};
use kit_i18n::{tf, tl};

use crate::dialog::{GROUP, GROUP_TITLE, ROW, TIGHT, gap, ring};
use crate::theme::{RADIUS, Tokens};

/// Under this width, the rail is a strip of tabs above the page.
const NARROW: f32 = 620.0;
/// The width of the rail.
const RAIL: f32 = 140.0;
/// The width of the label block of a row: the title, then the help.
const LABELS: f32 = 280.0;
/// Under this width of the page, a control goes under its labels.
const STACKED: f32 = 460.0;
/// The room left of every row for the bar of a setting that the store holds.
const GUTTER: f32 = 12.0;
/// The width of the bar.
const BAR: f32 = 3.0;
/// A choice among more names than this is a combo box, else a segmented control.
const SEGMENTS: usize = 3;
/// The width of a tab of a store.
const TAB: f32 = 140.0;

/// A tab of a store, as "User" and "Project".
#[derive(Clone, Copy, Debug)]
pub struct Tab<'a> {
    pub title: &'a str,
    /// What it writes, or why it is not enabled.
    pub hover: &'a str,
    pub enabled: bool,
}

/// The tabs of the stores, `chosen` the one shown: the one clicked, when it is another.
pub fn tabs(ui: &mut Ui, tabs: &[Tab<'_>], chosen: usize) -> Option<usize> {
    let tokens = Tokens::of(ui.ctx());
    let mut clicked = None;
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        // Side by side in the narrowest window.
        let width = TAB.min(ui.available_width() / tabs.len().max(1) as f32);
        for (index, tab) in tabs.iter().enumerate() {
            let shown = index == chosen;
            let text = if shown { RichText::new(tab.title).strong() } else { RichText::new(tab.title).color(tokens.text_weak) };
            let button = egui::Button::new(text).frame_when_inactive(false).min_size(vec2(width, 30.0));
            let response = ui.add_enabled(tab.enabled, button);
            response.widget_info(|| WidgetInfo::selected(Role::Tab, tab.enabled, shown, tab.title));
            ring(ui, &response);
            if shown {
                let line = Rect::from_min_max(pos2(response.rect.left(), response.rect.bottom() - 2.0), response.rect.right_bottom());
                ui.painter().rect_filled(line, 0.0, tokens.accent);
            }
            if response.on_hover_text(tab.hover).on_disabled_hover_text(tab.hover).clicked() && !shown {
                clicked = Some(index);
            }
        }
    });
    let under = row.response.rect.bottom();
    ui.painter().hline(ui.max_rect().x_range(), under, Stroke::new(1.0, tokens.border));
    clicked
}

/// The control of a row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Control {
    Toggle(bool),
    /// One of `names`, `chosen` the one in force.
    Choice {
        names: Vec<String>,
        chosen: Option<usize>,
    },
    /// None beside the labels: the host draws a list under the row.
    List,
}

/// A setting.
#[derive(Clone, Debug)]
pub struct Row {
    /// A heading over it, smaller than that of the group: of this row and of those after it.
    pub heading: Option<String>,
    /// What names it in an [`Answer`] and to the host that draws its list.
    pub key: &'static str,
    pub title: String,
    pub help: String,
    pub control: Control,
    /// The shown store holds it: its bar, and what the bar says on hover.
    pub held: Option<String>,
    /// `Reset` beside its control.
    pub reset: bool,
    /// A few words beside the control, as who else sets it.
    pub note: Option<String>,
    /// The shown store may not hold it: greyed, with this reason on hover.
    pub locked: Option<String>,
}

/// A group of settings, an entry of the rail. With no row, as when a search keeps none of them, it is greyed there.
#[derive(Clone, Debug)]
pub struct Group {
    pub title: String,
    pub rows: Vec<Row>,
}

/// What the user did to a row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    Toggle { key: &'static str, on: bool },
    Choice { key: &'static str, chosen: usize },
    Reset { key: &'static str },
}

/// What the view keeps between two frames.
#[derive(Clone, Debug, Default)]
pub struct View {
    /// The group in view, marked in the rail.
    current: usize,
    /// The group that a click on the rail asked to scroll to.
    wanted: Option<usize>,
    /// The page was asked back to its top.
    top: bool,
}

impl View {
    /// Back to the top of the page, as when the view opens or what a search keeps changes.
    pub fn reset(&mut self) {
        *self = View { top: true, ..View::default() };
    }

    /// Shows the rail and the page in `height` points, and what the user did. `list` draws what goes under a row of
    /// [`Control::List`], by its key; `empty` is what the page says when no group has a row.
    pub fn show(&mut self, ui: &mut Ui, height: f32, groups: &[Group], empty: &str, list: &mut dyn FnMut(&mut Ui, &'static str)) -> Vec<Answer> {
        let mut answers = Vec::new();
        if ui.available_width() < NARROW {
            let top = ui.cursor().top();
            ui.horizontal_wrapped(|ui| self.rail(ui, groups));
            ui.separator();
            let strip = ui.cursor().top() - top;
            self.page(ui, (height - strip).max(0.0), groups, empty, list, &mut answers);
        } else {
            // Bounded: the separator would else take all the height that the window gives.
            let size = vec2(ui.available_width(), height);
            ui.allocate_ui_with_layout(size, egui::Layout::left_to_right(Align::Min), |ui| {
                ui.set_max_height(height);
                ui.allocate_ui_with_layout(vec2(RAIL, height), egui::Layout::top_down_justified(Align::Min), |ui| {
                    ui.set_width(RAIL);
                    ui.set_min_height(height);
                    egui::ScrollArea::vertical().id_salt("kit-shell-settings-rail").max_height(height).show(ui, |ui| self.rail(ui, groups));
                });
                ui.separator();
                ui.vertical(|ui| self.page(ui, height, groups, empty, list, &mut answers));
            });
        }
        answers
    }

    fn rail(&mut self, ui: &mut Ui, groups: &[Group]) {
        for (index, group) in groups.iter().enumerate() {
            let enabled = !group.rows.is_empty();
            let marked = enabled && index == self.current;
            let entry = ui.add_enabled(enabled, egui::Button::selectable(marked, &group.title));
            ring(ui, &entry);
            if entry.clicked() {
                self.wanted = Some(index);
            }
        }
    }

    fn page(
        &mut self,
        ui: &mut Ui,
        height: f32,
        groups: &[Group],
        empty: &str,
        list: &mut dyn FnMut(&mut Ui, &'static str),
        answers: &mut Vec<Answer>,
    ) {
        // A fixed height: a modal whose size changes moves under the pointer between two frames.
        let mut area =
            egui::ScrollArea::vertical().id_salt("kit-shell-settings").max_height(height).min_scrolled_height(height).auto_shrink([false, false]);
        if std::mem::take(&mut self.top) {
            area = area.vertical_scroll_offset(0.0);
        }
        area.show(ui, |ui| {
            let top = ui.clip_rect().top();
            let wanted = self.wanted.take();
            let mut in_view = None;
            let mut last = None;
            for (index, group) in groups.iter().enumerate().filter(|(_, group)| !group.rows.is_empty()) {
                if last.is_some() {
                    gap(ui, GROUP);
                }
                let heading = ui
                    .horizontal(|ui| {
                        ui.add_space(GUTTER);
                        ui.label(RichText::new(&group.title).strong().size(GROUP_TITLE));
                    })
                    .response
                    .rect;
                ui.separator();
                if wanted == Some(index) {
                    ui.scroll_to_rect_animation(heading, Some(Align::TOP), egui::style::ScrollAnimation::none());
                }
                if in_view.is_none() || heading.top() <= top + heading.height() {
                    in_view = Some(index);
                }
                for (nth, row) in group.rows.iter().enumerate() {
                    if nth > 0 {
                        // Twice the room of two rows: a row is a title and its help, which must not read as two rows.
                        gap(ui, 2.0 * ROW);
                    }
                    if let Some(heading) = &row.heading {
                        ui.horizontal(|ui| {
                            ui.add_space(GUTTER);
                            ui.label(RichText::new(heading).strong());
                        });
                    }
                    show_row(ui, row, list, answers);
                }
                last = Some(ui.cursor().top() - heading.top());
            }
            match last {
                // The room under the last group lets it reach the top of the page.
                Some(last) => ui.add_space((height - last).max(0.0)),
                None => {
                    ui.label(RichText::new(empty).weak());
                }
            }
            let in_view = in_view.unwrap_or_default();
            if in_view != self.current || wanted.is_some() {
                self.current = in_view;
                ui.ctx().request_repaint();
            }
        });
    }
}

fn show_row(ui: &mut Ui, row: &Row, list: &mut dyn FnMut(&mut Ui, &'static str), answers: &mut Vec<Answer>) {
    let tokens = Tokens::of(ui.ctx());
    let shown = ui.push_id(row.key, |ui| {
        ui.horizontal_top(|ui| {
            ui.add_space(GUTTER);
            ui.vertical(|ui| {
                if row.locked.is_some() {
                    ui.disable();
                }
                let width = ui.available_width();
                let stacked = width < STACKED;
                let mut both = |ui: &mut Ui| {
                    labels(ui, row, if stacked { width } else { LABELS }, answers);
                    ui.horizontal_wrapped(|ui| control(ui, row, answers));
                };
                if stacked {
                    both(ui);
                } else {
                    ui.horizontal_top(both);
                }
                if row.control == Control::List {
                    list(ui, row.key);
                }
            });
        });
    });
    if let Some(held) = &row.held {
        let rect = shown.response.rect;
        let bar = Rect::from_min_size(rect.left_top(), vec2(BAR, rect.height()));
        ui.painter().rect_filled(bar, 1.0, tokens.accent);
        // Wider than the bar, to be reached by the pointer.
        let reach = ui.interact(bar.expand2(vec2(3.0, 0.0)), ui.scope_id().with((row.key, "held")), Sense::hover());
        reach.widget_info(|| WidgetInfo::labeled(Role::Image, true, tf!("{title}: changed", title = row.title)));
        reach.on_hover_text(held);
    }
}

/// The title, then the help under it.
fn labels(ui: &mut Ui, row: &Row, width: f32, answers: &mut Vec<Answer>) {
    ui.allocate_ui_with_layout(vec2(width, 0.0), egui::Layout::top_down(Align::Min), |ui| {
        ui.set_width(width);
        ui.spacing_mut().item_spacing.y = TIGHT;
        let toggle = match row.control {
            Control::Toggle(on) => Some(on),
            _ => None,
        };
        let sense = if toggle.is_some() { Sense::CLICK } else { Sense::hover() };
        let title = locked(ui.add(Label::new(RichText::new(&row.title).strong()).wrap().sense(sense)), row);
        // The title of a toggle clicks its box.
        if title.clicked()
            && let Some(on) = toggle
        {
            answers.push(Answer::Toggle { key: row.key, on: !on });
        }
        locked(ui.add(Label::new(RichText::new(&row.help).weak().small()).wrap()), row);
    });
}

fn control(ui: &mut Ui, row: &Row, answers: &mut Vec<Answer>) {
    let enabled = row.locked.is_none();
    // What `Reset`, gone once it is pressed, leaves the keyboard to.
    let main = match &row.control {
        Control::Toggle(on) => {
            let mut now = *on;
            let response = ui.checkbox(&mut now, "");
            let id = response.id;
            ring(ui, &response);
            response.widget_info(|| WidgetInfo::selected(Role::CheckBox, enabled, now, &row.title));
            if locked(response, row).changed() {
                answers.push(Answer::Toggle { key: row.key, on: now });
            }
            Some(id)
        }
        Control::Choice { names, chosen } if names.len() <= SEGMENTS => segments(ui, row, names, *chosen, answers),
        Control::Choice { names, chosen } => {
            let shown = chosen.and_then(|index| names.get(index)).map_or("", String::as_str);
            let combo = egui::ComboBox::from_id_salt("choice").selected_text(shown).show_ui(ui, |ui| {
                ring_alone(ui);
                for (index, name) in names.iter().enumerate() {
                    let on = *chosen == Some(index);
                    let option = ui.selectable_label(on, name);
                    ring(ui, &option);
                    if option.clicked() {
                        if !on {
                            answers.push(Answer::Choice { key: row.key, chosen: index });
                        }
                        // By a key too, which egui does not take for a click that closes the list.
                        option.surrender_focus();
                        ui.close();
                    }
                }
            });
            let id = combo.response.id;
            // The list that closes, by a name taken or by Escape, gives the keyboard back to its box.
            let list = id.with("list");
            if combo.inner.is_some() {
                ui.data_mut(|data| data.insert_temp(list, ()));
            } else if ui.data_mut(|data| data.remove_temp::<()>(list)).is_some() && ui.memory(|memory| memory.focused().is_none()) {
                combo.response.request_focus();
            }
            combo.response.widget_info(|| WidgetInfo::labeled(Role::ComboBox, enabled, &row.title));
            ring(ui, &combo.response);
            locked(combo.response, row);
            Some(id)
        }
        Control::List => None,
    };
    if row.reset {
        let reset = ui.button(tl!("Reset")).accessible_name(tf!("Reset: {title}", title = row.title));
        ring(ui, &reset);
        if reset.clicked() {
            if reset.has_focus()
                && let Some(main) = main
            {
                ui.memory_mut(|memory| memory.request_focus(main));
                if let Control::Choice { chosen, .. } = &row.control {
                    let (stop, was) = (on_keyboard(ui), after_reset(ui));
                    ui.data_mut(|data| {
                        // The stop stays there meanwhile: egui takes the keyboard from a name that is not one.
                        data.insert_temp(stop, chosen.unwrap_or_default());
                        data.insert_temp(was, *chosen);
                    });
                }
            }
            answers.push(Answer::Reset { key: row.key });
        }
    }
    if let Some(note) = &row.note {
        ui.label(RichText::new(note).weak().small());
    }
}

/// Where the choice in `ui` keeps which of its names the keyboard is on.
fn on_keyboard(ui: &Ui) -> egui::Id {
    ui.scope_id().with("keyboard")
}

/// Where the choice in `ui` keeps the name that was in force when its `Reset` was pressed by a key: the keyboard goes to the name
/// that the host gives after it.
fn after_reset(ui: &Ui) -> egui::Id {
    ui.scope_id().with("reset")
}

/// The name that has the keyboard has its ring alone: with the fill of what is selected, two would look chosen.
fn ring_alone(ui: &mut Ui) {
    let hover = ui.visuals().widgets.hovered.weak_bg_fill;
    let active = &mut ui.visuals_mut().widgets.active;
    (active.bg_fill, active.weak_bg_fill) = (hover, hover);
}

/// A choice among a few names, a group of radio buttons: one stop of Tab, on the name in force, from which an arrow goes to the
/// next name and takes it, around the ends. Names too long for one line go on several. Gives that stop.
fn segments(ui: &mut Ui, row: &Row, names: &[String], chosen: Option<usize>, answers: &mut Vec<Answer>) -> Option<egui::Id> {
    let kept = on_keyboard(ui);
    // The name that the keyboard is on stays the stop until the host gives back the choice that an arrow made.
    let stop = ui.data(|data| data.get_temp::<usize>(kept)).or(chosen).filter(|&index| index < names.len()).unwrap_or_default();
    let group = egui::UiBuilder::new().accessibility_role(Role::RadioGroup).accessibility_label(&row.title);
    let edge = egui::Frame::new().stroke(ui.visuals().widgets.inactive.bg_stroke).corner_radius(RADIUS).inner_margin(1);
    let mut options = Vec::with_capacity(names.len());
    ui.scope_builder(group, |ui| {
        edge.show(ui, |ui| {
            ring_alone(ui);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(1.0, 1.0);
                for (index, name) in names.iter().enumerate() {
                    let on = chosen == Some(index);
                    let sense = if index == stop { Sense::click() } else { Sense::CLICK };
                    let option = ui.add(egui::Button::selectable(on, name).sense(sense));
                    option.widget_info(|| WidgetInfo::selected(Role::RadioButton, row.locked.is_none(), on, name));
                    ring(ui, &option);
                    options.push(option.id);
                    if locked(option, row).clicked() && !on {
                        answers.push(Answer::Choice { key: row.key, chosen: index });
                    }
                }
            });
        });
    });
    // The memory is asked, since `Response::has_focus` is false while another window has the focus.
    let focused = ui.memory(|memory| options.iter().copied().enumerate().find(|&(_, id)| memory.has_focus(id)));
    let mut at = focused.map(|(from, _)| from);
    let reset = after_reset(ui);
    if ui.data(|data| data.get_temp::<Option<usize>>(reset)).is_some_and(|was| was != chosen) {
        ui.data_mut(|data| data.remove::<Option<usize>>(reset));
        if at.is_some()
            && let Some(&now) = chosen.and_then(|index| options.get(index))
        {
            ui.memory_mut(|memory| memory.request_focus(now));
            at = chosen;
        }
    }
    if let Some((from, focused)) = focused {
        let arrows = egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..egui::EventFilter::default() };
        ui.memory_mut(|memory| memory.set_focus_lock_filter(focused, arrows));
        let (back, on) = ui.input_mut(|input| {
            let mut pressed = |key| input.count_and_consume_key(egui::Modifiers::NONE, key);
            (pressed(Key::ArrowLeft) + pressed(Key::ArrowUp), pressed(Key::ArrowRight) + pressed(Key::ArrowDown))
        });
        let count = options.len();
        // Back by `back` is on by what is left of a turn.
        let to = (from + on + (count - back % count)) % count;
        if to != from
            && let Some(&next) = options.get(to)
        {
            ui.memory_mut(|memory| memory.request_focus_with_filter(next, arrows));
            ui.data_mut(|data| data.remove::<Option<usize>>(reset));
            answers.push(Answer::Choice { key: row.key, chosen: to });
            at = Some(to);
        }
    }
    ui.data_mut(|data| match at {
        Some(at) => {
            data.insert_temp(kept, at);
        }
        None => data.remove::<usize>(kept),
    });
    options.get(stop).copied()
}

/// The reason of a locked row, on hover.
fn locked(response: egui::Response, row: &Row) -> egui::Response {
    match &row.locked {
        Some(why) => response.on_disabled_hover_text(why),
        None => response,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};

    /// egui is built without its fonts: the tests give it that of the window, and draw from the frame after.
    fn fonts(ui: &Ui, installed: &mut bool) -> bool {
        if !std::mem::replace(installed, true) {
            let mut fonts = egui::FontDefinitions::empty();
            let hack = egui::FontData::from_static(include_bytes!("../../../assets/fonts/Hack-Regular.ttf"));
            fonts.font_data.insert("Hack".to_owned(), hack.into());
            for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                fonts.families.insert(family, vec!["Hack".to_owned()]);
            }
            ui.ctx().set_fonts(fonts);
            return false;
        }
        true
    }

    struct State {
        view: View,
        groups: Vec<Group>,
        answers: Vec<Answer>,
        fonts: bool,
    }

    fn row(key: &'static str, control: Control) -> Row {
        Row {
            heading: None,
            key,
            title: key.to_owned(),
            help: format!("The help of {key}."),
            control,
            held: None,
            reset: false,
            note: None,
            locked: None,
        }
    }

    fn group(title: &str, keys: &[&'static str]) -> Group {
        Group { title: title.to_owned(), rows: keys.iter().map(|key| row(key, Control::Toggle(false))).collect() }
    }

    fn harness(width: f32, groups: Vec<Group>) -> Harness<'static, State> {
        let mut harness = Harness::builder().with_size(vec2(width, 400.0)).build_ui_state(
            |ui, state: &mut State| {
                if !fonts(ui, &mut state.fonts) {
                    return;
                }
                let answers = state.view.show(ui, 300.0, &state.groups, "Nothing", &mut |ui, key| {
                    ui.label(format!("The list of {key}"));
                });
                state.answers.extend(answers);
            },
            State { view: View::default(), groups, answers: Vec::new(), fonts: false },
        );
        harness.run_steps(4);
        harness
    }

    fn three() -> Vec<Group> {
        vec![group("First", &["a", "b", "c", "d"]), group("Second", &["e", "f", "g", "h"]), group("Third", &["i"])]
    }

    #[test]
    fn a_click_on_a_group_of_the_rail_scrolls_to_it_and_marks_it() {
        for width in [800.0, 500.0] {
            let mut harness = harness(width, three());
            assert_eq!(harness.state().view.current, 0);
            // The last group too, short as it is.
            for (index, title, first) in [(1, "Second", "The help of e."), (2, "Third", "The help of i."), (0, "First", "The help of a.")] {
                harness.get_by_role_and_label(Role::Button, title).click();
                harness.run_steps(4);
                assert_eq!(harness.state().view.current, index, "{title} at {width}");
                let at = harness.get_by_label(first).rect().top();
                assert!(at > 0.0 && at < 200.0, "{title} at the top, {at}");
            }
        }
    }

    #[test]
    fn the_rail_is_a_strip_above_the_page_when_the_view_is_narrow() {
        let wide = harness(800.0, three());
        let narrow = harness(500.0, three());
        let at = |harness: &Harness<'_, State>, title| harness.get_by_role_and_label(Role::Button, title).rect();
        assert!(at(&wide, "Second").top() > at(&wide, "First").bottom() - 1.0, "a rail");
        assert!(at(&narrow, "Second").left() > at(&narrow, "First").right() - 1.0, "a strip");
    }

    #[test]
    fn a_group_with_no_row_is_greyed_in_the_rail() {
        let mut groups = three();
        groups[0].rows.clear();
        let harness = harness(800.0, groups);
        assert!(harness.get_by_role_and_label(Role::Button, "First").accesskit_node().is_disabled());
        assert!(!harness.get_by_role_and_label(Role::Button, "Second").accesskit_node().is_disabled());
        assert_eq!(harness.state().view.current, 1, "the first group with a row is marked");
    }

    #[test]
    fn a_reset_view_is_back_at_the_top_of_its_page() {
        let mut harness = harness(800.0, three());
        harness.get_by_role_and_label(Role::Button, "Third").click();
        harness.run_steps(4);
        // As a search that leaves the first group without a row: the second one is then at the top.
        harness.state_mut().groups[0].rows.clear();
        harness.state_mut().view.reset();
        harness.run_steps(4);
        assert_eq!(harness.state().view.current, 1);
        let at = harness.get_by_label("The help of e.").rect().top();
        assert!(at > 0.0 && at < 200.0, "at the top, {at}");
    }

    #[test]
    fn a_held_row_shows_its_bar_and_reset_and_a_default_row_neither() {
        let mut groups = vec![group("First", &["a", "b"])];
        groups[0].rows[1].held = Some("From the user".to_owned());
        groups[0].rows[1].reset = true;
        let mut harness = harness(800.0, groups);
        assert!(harness.query_by_label("a: changed").is_none());
        assert!(harness.query_by_label("b: changed").is_some());
        assert_eq!(harness.query_all_by_label_contains("Reset").count(), 1);
        harness.get_by_label("b: changed").hover();
        harness.run_steps(40);
        assert!(harness.query_by_label("From the user").is_some(), "where it comes from, on hover");
        harness.get_by_label("Reset: b").click();
        harness.run_steps(2);
        assert_eq!(harness.state().answers, vec![Answer::Reset { key: "b" }]);
    }

    #[test]
    fn a_control_answers_a_toggle_by_its_box_or_its_title_and_a_choice_by_its_name() {
        let mut groups = vec![group("First", &["a"])];
        let names = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
        groups[0].rows.push(row("few", Control::Choice { names: names(&["One", "Two"]), chosen: Some(0) }));
        groups[0].rows.push(row("many", Control::Choice { names: names(&["North", "East", "South", "West"]), chosen: Some(1) }));
        groups[0].rows.push(row("under", Control::List));
        let mut harness = harness(800.0, groups);
        harness.get_by_role_and_label(Role::CheckBox, "a").click();
        harness.run_steps(2);
        harness.get_by_role_and_label(Role::Label, "a").click();
        harness.run_steps(2);
        harness.get_by_label("Two").click();
        harness.run_steps(2);
        assert!(harness.query_by_label("South").is_none(), "four names are in a combo box");
        harness.get_by_role_and_label(Role::ComboBox, "many").click();
        harness.run_steps(2);
        harness.get_by_label("South").click();
        harness.run_steps(2);
        assert!(harness.query_by_label("The list of under").is_some());
        let toggled = Answer::Toggle { key: "a", on: true };
        let expected = vec![toggled.clone(), toggled, Answer::Choice { key: "few", chosen: 1 }, Answer::Choice { key: "many", chosen: 2 }];
        assert_eq!(harness.state().answers, expected);
    }

    fn choice(key: &'static str, names: &[&str], chosen: usize) -> Row {
        row(key, Control::Choice { names: names.iter().map(|name| (*name).to_owned()).collect(), chosen: Some(chosen) })
    }

    /// The name of the radio button that has the keyboard.
    fn on(harness: &Harness<'_, State>) -> Option<String> {
        harness.query_all_by_role(Role::RadioButton).find(|node| node.is_focused()).and_then(|node| node.accesskit_node().label())
    }

    #[test]
    fn a_choice_is_one_stop_of_tab_and_an_arrow_takes_the_next_name() {
        let rows = vec![choice("first", &["A", "B", "C"], 1), choice("second", &["D", "E"], 0)];
        let mut harness = harness(800.0, vec![Group { title: "Group".to_owned(), rows }]);
        // The rail, then the name in force.
        for _ in 0..2 {
            harness.key_press(Key::Tab);
            harness.run_steps(2);
        }
        assert_eq!(on(&harness).as_deref(), Some("B"));
        // The host has not given the choice back: the next arrow starts from the name that the one before it took all the same.
        for name in ["C", "A", "B"] {
            harness.key_press(Key::ArrowRight);
            harness.run_steps(2);
            assert_eq!(on(&harness).as_deref(), Some(name));
        }
        harness.key_press(Key::ArrowUp);
        harness.run_steps(2);
        let taken: Vec<_> = [2, 0, 1, 0].map(|chosen| Answer::Choice { key: "first", chosen }).into();
        assert_eq!(harness.state().answers, taken);
        harness.key_press(Key::Tab);
        harness.run_steps(2);
        assert_eq!(on(&harness).as_deref(), Some("D"), "out of the choice by one Tab");
    }

    #[test]
    fn names_too_long_for_a_line_go_on_another_one_within_the_page() {
        let long = "A name that a language writes with more words";
        for width in [800.0, 640.0, 300.0] {
            let mut held = choice("held", &[long, long, long], 0);
            held.reset = true;
            held.note = Some(format!("Project: {long}"));
            let mut harness = harness(width, vec![Group { title: "Group".to_owned(), rows: vec![held] }]);
            harness.run_steps(4);
            for node in harness.query_all_by(|node| matches!(node.role(), Role::RadioButton | Role::Button | Role::Label)) {
                let rect = node.rect();
                assert!(rect.left() >= 0.0 && rect.right() <= width, "{:?} at {rect:?} in {width}", node.accesskit_node().label());
            }
        }
    }

    /// The spaces of the rules (ide.md 2): 12 between two rows that have a help, and between two groups.
    #[test]
    fn rows_and_groups_are_at_the_spaces_of_the_rules() {
        let harness = harness(800.0, three());
        let help = |key: &str| harness.get_by_label(&format!("The help of {key}.")).rect().bottom();
        let row = harness.get_by_role_and_label(Role::Label, "b").rect().top() - help("a");
        let heading = harness.get_by_role_and_label(Role::Label, "Second").rect().top() - help("d");
        // A row is as high as its box, which may go under its help by a few points.
        for (what, space) in [("rows", row), ("groups", heading)] {
            assert!((12.0..15.0).contains(&space), "{what}: {space}");
        }
    }

    #[test]
    fn a_locked_row_answers_nothing() {
        let mut groups = vec![group("First", &["a"])];
        groups[0].rows[0].locked = Some("User only".to_owned());
        let mut harness = harness(800.0, groups);
        assert!(harness.get_by_role_and_label(Role::CheckBox, "a").accesskit_node().is_disabled());
        harness.get_by_role_and_label(Role::CheckBox, "a").click();
        harness.run_steps(2);
        assert!(harness.state().answers.is_empty());
    }

    #[test]
    fn a_tab_of_a_store_answers_only_when_another_and_enabled() {
        let mut harness = Harness::new_ui_state(
            |ui, (installed, answers): &mut (bool, Vec<usize>)| {
                if !fonts(ui, installed) {
                    return;
                }
                let shown = [
                    Tab { title: "User", hover: "", enabled: true },
                    Tab { title: "Project", hover: "", enabled: true },
                    Tab { title: "Closed", hover: "", enabled: false },
                ];
                answers.extend(tabs(ui, &shown, 0));
            },
            (false, Vec::new()),
        );
        harness.run_steps(3);
        for title in ["User", "Closed", "Project"] {
            harness.get_by_label(title).click();
            harness.run_steps(2);
        }
        assert_eq!(harness.state().1, vec![1]);
    }
}
