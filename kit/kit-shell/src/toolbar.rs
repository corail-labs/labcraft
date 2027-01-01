//! The buttons at the top of a tab (ide.md 3): the views in a group of their own, then the actions, by group. Those that the row has no
//! room for are in a menu "…" at its end, in their order, with their names and their keys.

use egui::{Response, UiBuilder};
use kit_i18n::{en, text};

use crate::icon::{self, Icon};
use crate::key::Hover;
use crate::theme::Tokens;

/// The name of the button of the menu, for its hover and the readers of the screen.
pub const MORE: &str = en!("More buttons");
/// The room that a line between two groups takes.
const APART: f32 = 6.0;
/// Between two views, and around them inside the line of their group.
const VIEWS: f32 = 2.0;
const VIEWS_LINE: f32 = 1.0;

/// How a tool is drawn in the row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Look<'a> {
    Button,
    /// This text, not the icon.
    Text(&'a str),
    /// Greyed, with a dot of this colour, and a click leads to why ([`icon::marked_button`]).
    Marked(egui::Color32),
    /// On or off.
    Toggle(bool),
    /// On or off, with a text that says its state.
    ToggleText(bool, &'a str),
}

impl Look<'_> {
    fn on(self) -> Option<bool> {
        match self {
            Look::Toggle(on) | Look::ToggleText(on, _) => Some(on),
            Look::Button | Look::Text(_) | Look::Marked(_) => None,
        }
    }
}

/// A button of the row, and what it does for the host. In the menu it has the words of its hover, and its key when it is
/// not a toggle.
#[derive(Clone, Copy, Debug)]
pub struct Tool<'a, T> {
    pub icon: Icon,
    pub look: Look<'a>,
    /// Its name for the readers of the screen, in the row.
    pub name: &'a str,
    pub enabled: bool,
    pub hover: Hover<'a>,
    /// The key that does the same, in the menu.
    pub key: Option<&'a str>,
    pub does: T,
}

impl<'a, T> Tool<'a, T> {
    /// A button named by its hover.
    pub fn new(icon: Icon, hover: Hover<'a>, does: T) -> Tool<'a, T> {
        Tool { icon, look: Look::Button, name: hover.text, enabled: true, hover, key: hover.key, does }
    }

    pub fn look(self, look: Look<'a>) -> Tool<'a, T> {
        Tool { look, ..self }
    }

    pub fn enabled(self, enabled: bool) -> Tool<'a, T> {
        Tool { enabled, ..self }
    }

    pub fn named(self, name: &'a str) -> Tool<'a, T> {
        Tool { name, ..self }
    }

    /// Its key in the menu, where its hover does not say it.
    pub fn keyed(self, key: Option<&'a str>) -> Tool<'a, T> {
        Tool { key, ..self }
    }

    fn width(&self, ui: &egui::Ui) -> f32 {
        match self.look {
            Look::Button | Look::Marked(_) => ui.spacing().interact_size.y,
            Look::Text(text) => icon::text_button_width(ui, text),
            Look::Toggle(_) => icon::toggle_width(ui, None),
            Look::ToggleText(_, text) => icon::toggle_width(ui, Some(text)),
        }
    }

    /// Shows it by itself, as the row does.
    pub fn button(&self, ui: &mut egui::Ui) -> Response {
        match self.look {
            Look::Button => icon::named_button(ui, self.icon, self.enabled, self.name, self.hover),
            Look::Text(text) => icon::text_button(ui, text, self.enabled, self.hover),
            Look::Marked(mark) => icon::marked_button(ui, self.icon, mark, self.name, self.hover),
            Look::Toggle(on) => icon::toggle(ui, self.icon, on, self.enabled, self.hover),
            Look::ToggleText(on, text) => icon::toggle_text(ui, self.icon, text, self.name, on, self.enabled, self.hover),
        }
    }

    /// Its row in the menu: whether it was chosen, which closes the menu.
    fn row(&self, ui: &mut egui::Ui) -> bool {
        let name = self.hover.text;
        let response = if let Some(mut on) = self.look.on() {
            ui.scope(|ui| {
                // A menu draws no edge around what is not under the pointer: the box of a tool that is off would not be seen.
                ui.visuals_mut().widgets.inactive.bg_stroke = egui::Stroke::new(1.0, Tokens::of(ui.ctx()).edge);
                ui.add_enabled(self.enabled, egui::Checkbox::new(&mut on, name))
            })
            .inner
        } else {
            // One that leads to why it cannot be done stays lit, as in the menus of the window: it can be chosen.
            let marked = matches!(self.look, Look::Marked(_));
            let button = egui::Button::new(name);
            let button = if let Some(key) = self.key { button.shortcut_text(key) } else { button };
            ui.add_enabled(self.enabled || marked, button)
        };
        // Reached by the arrows in a menu that scrolls.
        if response.gained_focus() {
            response.scroll_to_me(None);
        }
        let chosen = response.clicked();
        if let Some(says) = self.hover.says {
            response.on_hover_text(says).on_disabled_hover_text(says);
        }
        if chosen {
            ui.close();
        }
        chosen
    }
}

/// What the row gives back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shown<T> {
    pub chosen: Option<T>,
    /// The widget of the view that is on: "…" when the row has no room for it.
    pub lit: Option<egui::Id>,
}

/// Shows the row in the width that `ui`, a horizontal one, has left: `views`, then each group of `groups` after a line.
pub fn show<T: Clone>(ui: &mut egui::Ui, views: &[Tool<'_, T>], groups: &[Vec<Tool<'_, T>>]) -> Shown<T> {
    let gap = ui.spacing().item_spacing.x;
    let mut ends = Vec::new();
    let mut end = 2.0 * (VIEWS + VIEWS_LINE) - VIEWS;
    for view in views {
        end += VIEWS + view.width(ui);
        ends.push(end);
    }
    for group in groups {
        for (nth, tool) in group.iter().enumerate() {
            end += if nth == 0 { gap + APART } else { 0.0 } + gap + tool.width(ui);
            ends.push(end);
        }
    }
    let count = fitting(&ends, ui.available_width(), gap + ui.spacing().interact_size.y);
    let (mut chosen, mut lit) = (None, None);
    let mut press = |tool: &Tool<'_, T>, response: &Response| {
        if response.clicked() {
            chosen = Some(tool.does.clone());
        }
    };
    let (in_row, in_menu) = views.split_at(count.min(views.len()));
    if !in_row.is_empty() {
        let tokens = Tokens::of(ui.ctx());
        egui::Frame::new()
            .fill(tokens.sunken)
            .stroke(egui::Stroke::new(VIEWS_LINE, tokens.border))
            .corner_radius(egui::CornerRadius::same(crate::theme::RADIUS))
            .inner_margin(egui::Margin::from(VIEWS))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = VIEWS;
                for view in in_row {
                    let response = view.button(ui);
                    if view.look.on() == Some(true) {
                        lit = Some(response.id);
                    }
                    press(view, &response);
                }
            });
    }
    // The tools of the menu, by group.
    let mut stowed: Vec<&[Tool<'_, T>]> = vec![in_menu];
    let mut left = count.saturating_sub(views.len());
    for group in groups {
        let (in_row, in_menu) = group.split_at(left.min(group.len()));
        left -= in_row.len();
        if !in_row.is_empty() {
            ui.add(egui::Separator::default().spacing(APART));
        }
        for tool in in_row {
            let response = tool.button(ui);
            press(tool, &response);
        }
        stowed.push(in_menu);
    }
    stowed.retain(|group| !group.is_empty());
    if stowed.is_empty() {
        return Shown { chosen, lit };
    }
    // Its id does not go by the number of buttons before it: the menu stays open while the row gets wider or narrower.
    let id = ui.scope_id().with("more");
    let more = ui.scope_builder(UiBuilder::new().scope_id(id), |ui| icon::button(ui, Icon::More, true, text(MORE))).inner;
    if in_menu.iter().any(|view| view.look.on() == Some(true)) {
        lit = Some(more.id);
    }
    // An open menu is measured again when the row gives it tools or takes some back.
    let of_menu = views.len() + groups.iter().map(Vec::len).sum::<usize>() - count;
    let before = ui.data_mut(|data| {
        let before = data.get_temp::<usize>(id);
        data.insert_temp(id, of_menu);
        before
    });
    let menu = egui::Popup::menu(&more).max_height_from_constrain(true).sizing_pass(before.is_some_and(|before| before != of_menu));
    menu.show(|ui| {
        // A narrow tab puts most of its tools here, and its window may be lower than they are.
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (nth, group) in stowed.iter().enumerate() {
                if nth > 0 {
                    ui.separator();
                }
                for tool in *group {
                    if tool.row(ui) {
                        chosen = Some(tool.does.clone());
                    }
                }
            }
        });
    });
    Shown { chosen, lit }
}

/// How many tools the row shows in `room`, from the first one: all of them, else those that leave `more` for "…". `ends`: where the row
/// ends after each. It goes by the widths alone, so that a row whose width changes never goes back and forth.
fn fitting(ends: &[f32], room: f32, more: f32) -> usize {
    // What the place of the row loses to rounding.
    let room = room + 0.1;
    if ends.last().is_none_or(|end| *end <= room) {
        return ends.len();
    }
    ends.iter().take_while(|end| **end + more <= room).count()
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT as _, Queryable as _};

    use super::*;

    /// Worked out by hand: four buttons of 24 with 8 between them end at 24, 56, 88 and 120, and "…" takes 8 + 24.
    #[test]
    fn a_row_keeps_the_first_tools_and_the_room_of_the_menu() {
        let ends = [24.0, 56.0, 88.0, 120.0];
        for (room, count) in [(200.0, 4), (120.0, 4), (119.0, 2), (88.0, 2), (87.0, 1), (56.0, 1), (55.0, 0), (10.0, 0)] {
            assert_eq!(fitting(&ends, room, 32.0), count, "{room}");
        }
        assert_eq!(fitting(&[], 0.0, 32.0), 0);
    }

    /// Two views, the second one on, then an action that leads to why it cannot be done and one that cannot be done, in a row this wide:
    /// what was chosen last, and the widget of the view that is on.
    fn row(width: f32) -> Harness<'static, (Option<u8>, Option<egui::Id>)> {
        Harness::builder().with_size(egui::vec2(400.0, 300.0)).allow_missing_glyphs().build_ui_state(
            move |ui, (chosen, lit)| {
                ui.set_max_width(width);
                let tool = |name, does| Tool::new(Icon::Run, Hover::new(name, Some("F5")).says("Why"), does);
                let views = [tool("One", 1).look(Look::Toggle(false)), tool("Two", 2).look(Look::Toggle(true))];
                let actions = vec![tool("Run", 3).named("Run it").look(Look::Marked(egui::Color32::RED)), tool("Stop", 4).enabled(false)];
                let shown = ui.horizontal(|ui| show(ui, &views, &[actions])).inner;
                *chosen = shown.chosen.or(*chosen);
                *lit = shown.lit;
            },
            (None, None),
        )
    }

    /// The menu keeps an action that leads to why it cannot be done, greys the one that cannot be done, and has the views when the row
    /// has not even their room.
    #[test]
    fn the_menu_keeps_the_state_of_each_tool() {
        let mut harness = row(30.0);
        harness.run();
        assert!(harness.query_by_label("Two").is_none() && harness.query_by_label("Run it").is_none(), "only the menu shows");
        let more = harness.get_by_label(MORE);
        let lit = harness.state().1.expect("the widget of the view that is on");
        assert_eq!((u128::from(more.accesskit_node().id()) >> 64) as u64, lit.value(), "the button of the menu that has it");
        for (name, chosen) in [("Stop F5", None), ("Run F5", Some(3)), ("One", Some(1))] {
            harness.get_by_label(MORE).click();
            harness.run();
            harness.get_by_label(name).click();
            harness.run();
            assert_eq!(harness.state().0, chosen, "{name}");
            if chosen.is_none() {
                harness.key_press(egui::Key::Escape);
                harness.run();
            }
            assert!(harness.query_by_label("Run F5").is_none(), "{name}: the menu is closed");
        }
    }

    /// In a window lower than its entries, the menu scrolls: the arrows bring its last entry into view, where a click reaches it.
    #[test]
    fn a_menu_higher_than_its_window_scrolls() {
        let names: Vec<String> = (1..=14).map(|nth| format!("Tool {nth}")).collect();
        let window = egui::vec2(300.0, 200.0);
        let mut harness = Harness::builder().with_size(window).allow_missing_glyphs().build_ui_state(
            move |ui, chosen| {
                ui.set_max_width(30.0);
                let tools = names.iter().enumerate().map(|(nth, name)| Tool::new(Icon::Run, Hover::new(name, None), nth + 1)).collect();
                *chosen = ui.horizontal(|ui| show(ui, &[], &[tools])).inner.chosen.or(*chosen);
            },
            None,
        );
        harness.run();
        harness.get_by_label(MORE).focus();
        harness.run();
        harness.key_press(egui::Key::Enter);
        harness.run();
        let room = egui::Rect::from_min_size(egui::Pos2::ZERO, window);
        assert!(!room.contains_rect(harness.get_by_label("Tool 14").rect()), "CONTROL: the window is too low");
        for _ in 0..14 {
            harness.key_press(egui::Key::ArrowDown);
            harness.run();
        }
        let last = harness.get_by_label("Tool 14").rect();
        assert!(room.contains_rect(last), "{last:?}");
        harness.get_by_label("Tool 14").click();
        harness.run();
        assert_eq!(*harness.state(), Some(14));
    }

    /// The menu open while the row gets narrower has all that the row loses, at its whole height, and once more when it gets wider.
    #[test]
    fn an_open_menu_follows_the_width_of_the_row() {
        let names: Vec<String> = (1..=14).map(|nth| format!("Tool {nth}")).collect();
        let mut harness = Harness::builder().with_size(egui::vec2(600.0, 700.0)).allow_missing_glyphs().build_ui_state(
            move |ui, width: &mut f32| {
                ui.set_max_width(*width);
                let tools = names.iter().enumerate().map(|(nth, name)| Tool::new(Icon::Run, Hover::new(name, None), nth)).collect();
                ui.horizontal(|ui| show(ui, &[], &[tools]));
            },
            400.0,
        );
        harness.run();
        harness.get_by_label(MORE).click();
        harness.run();
        // The space of the menu around the entries, and between two of them, is the same at each width.
        let entries = |harness: &Harness<'_, f32>| {
            let more = harness.get_by_label(MORE).rect();
            let all = harness.query_all_by_label_contains("Tool ").map(|node| node.rect());
            let mut below: Vec<_> = all.filter(|rect| rect.top() >= more.bottom()).collect();
            below.sort_by(|a, b| a.top().total_cmp(&b.top()));
            below
        };
        let shown = |harness: &Harness<'_, f32>| {
            let id = harness.ctx.memory(|memory| memory.layer_ids().filter(|layer| layer.order == egui::Order::Foreground).last());
            id.and_then(|layer| harness.ctx.memory(|memory| memory.area_rect(layer.id))).expect("the menu is open")
        };
        let (first, around) = (entries(&harness), shown(&harness));
        let margin = around.bottom() - first.last().expect("its entries").bottom();
        assert!(first.len() < 14, "CONTROL: the row shows some");
        for width in [200.0, 60.0, 30.0, 400.0] {
            *harness.state_mut() = width;
            harness.run();
            let (all, around) = (entries(&harness), shown(&harness));
            if width == 30.0 {
                assert_eq!(all.len(), 14);
            }
            let last = all.last().expect("the menu stays open");
            assert!((around.bottom() - last.bottom() - margin).abs() < 1.0, "{width}: {around:?} ends after {last:?}");
        }
        assert_eq!(entries(&harness).len(), first.len());
    }

    /// The places of the buttons, worked out by hand: a view is 28 wide in a line of 1 and a margin of 2, with 2 between two views; then
    /// 8, a line that takes 6, 8, and buttons of 24 with 8 between them.
    #[test]
    fn a_row_with_the_room_has_its_buttons_in_their_places() {
        let mut harness = Harness::builder().with_size(egui::vec2(400.0, 100.0)).allow_missing_glyphs().build_ui(|ui| {
            ui.spacing_mut().interact_size.y = 24.0;
            ui.spacing_mut().item_spacing.x = 8.0;
            let tool = |name| Tool::new(Icon::Run, Hover::new(name, None), ());
            let views = [tool("One").look(Look::Toggle(false)), tool("Two").look(Look::Toggle(true))];
            ui.horizontal(|ui| show(ui, &views, &[vec![tool("Run"), tool("Stop")], vec![tool("Fit")]]));
        });
        harness.run();
        let left = |name: &str| harness.get_by_label(name).rect().left();
        let from = left("One") - 3.0;
        let places = ["One", "Two", "Run", "Stop", "Fit"].map(|name| left(name) - from);
        assert_eq!(places, [3.0, 33.0, 86.0, 118.0, 164.0]);
    }

    /// With the room, there is no menu.
    #[test]
    fn a_row_with_the_room_has_no_menu() {
        let mut harness = row(300.0);
        harness.run();
        assert!(harness.query_by_label(MORE).is_none());
        harness.get_by_label("Run it").click();
        harness.run();
        assert_eq!(harness.state().0, Some(3));
    }
}
