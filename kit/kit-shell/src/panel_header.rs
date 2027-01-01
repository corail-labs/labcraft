//! The header of a panel that has no tab (ide.md 2): its ground, its name, the icons of its own actions while the user is on the
//! panel, and a menu ⋮ of them, which a right click opens too. The header may be dragged: the host makes of it a move of the panel.

use egui::{Id, Rect, Sense, Vec2};
use kit_i18n::tf;

use crate::icon::{self, Icon};
use crate::key::Hover;
use crate::theme::{EDGE, RADIUS, Tokens};

/// The height of a header.
const HEIGHT: f32 = 34.0;

/// What the header leaves to the host.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shown {
    /// The room of the panel, under the header.
    pub body: Rect,
    /// A drag of the header started, from this widget.
    pub dragged: Option<egui::Id>,
    /// The action whose icon was clicked, by its place in the actions given.
    pub chosen: Option<usize>,
}

/// An action whose icon shows while the pointer is on the panel or the panel has the keyboard. Its menu has it too.
#[derive(Clone, Copy, Debug)]
pub struct Action<'a> {
    pub icon: Icon,
    /// Its name for the readers of the screen.
    pub name: &'a str,
    pub hover: Hover<'a>,
    pub enabled: bool,
}

/// A `+` of the header, before its menu.
pub struct Add<'a> {
    /// What it adds, on hover.
    pub hover: &'a str,
    /// Draws the rows of its menu.
    pub rows: &'a mut dyn FnMut(&mut egui::Ui),
}

/// Draws the ground and the header of the panel `title` in the whole of `ui`; `id` tells it from the others, whatever the language. `keyed`: the panel has the keyboard. `rows` draws the
/// rows of its menu.
pub fn show(
    ui: &mut egui::Ui,
    id: &str,
    title: &str,
    keyed: bool,
    actions: &[Action<'_>],
    add: Option<Add<'_>>,
    mut rows: impl FnMut(&mut egui::Ui),
) -> Shown {
    // As the other panels, inside the line that the dock draws.
    let room = ui.max_rect().shrink(EDGE);
    let tokens = Tokens::of(ui.ctx());
    ui.painter().rect_filled(room, f32::from(RADIUS), tokens.chrome);
    let band = Rect::from_min_size(room.min, Vec2::new(room.width(), HEIGHT));
    let response = ui.interact(band, ui.scope_id().with(("header", id)), Sense::click_and_drag());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Heading, true, title));
    // The buttons, from the end of the header.
    let button = Rect::from_center_size(egui::pos2(band.right() - 18.0, band.center().y), Vec2::splat(ui.spacing().interact_size.y));
    let nth = |nth: usize| button.translate(Vec2::new(-(button.width() + 2.0) * nth as f32, 0.0));
    let kept = 1 + usize::from(add.is_some());
    // The title is cut where the icons start, shown or not: nothing moves when they appear.
    let (left, end) = (band.left() + 12.0, nth(kept + actions.len() - 1).left() - 4.0);
    let text = Rect::from_min_max(egui::pos2(left, band.top()), egui::pos2(end.max(left), band.bottom()));
    let label = egui::Label::new(egui::RichText::new(title).strong()).truncate().selectable(false).sense(Sense::empty());
    ui.new_child(egui::UiBuilder::new().max_rect(text).layout(egui::Layout::left_to_right(egui::Align::Center))).add(label);
    // The keyboard on a button of the header is on the panel too.
    let own = response.id.with("buttons");
    let had: Vec<Id> = ui.data(|data| data.get_temp(own)).unwrap_or_default();
    let lit = keyed || ui.rect_contains_pointer(room) || ui.memory(|memory| memory.focused()).is_some_and(|id| had.contains(&id));
    let mut buttons = Vec::new();
    let mut chosen = None;
    for (at, action) in actions.iter().enumerate() {
        // Its place is made whether it shows or not: the ids of what follows go by the number of places before it.
        let mut place = ui.new_child(egui::UiBuilder::new().max_rect(nth(kept + actions.len() - 1 - at)));
        if lit {
            let response = icon::named_button(&mut place, action.icon, action.enabled, action.name, action.hover);
            if response.clicked() {
                chosen = Some(at);
            }
            buttons.push(response.id);
        }
    }
    if let Some(add) = add {
        let mut place = ui.new_child(egui::UiBuilder::new().max_rect(nth(1)));
        let opens = icon::button(&mut place, Icon::Add, true, add.hover);
        buttons.push(opens.id);
        egui::Popup::menu(&opens).show(add.rows);
    }
    let mut place = ui.new_child(egui::UiBuilder::new().max_rect(button));
    let menu = icon::button(&mut place, Icon::Menu, true, &tf!("Menu of {title}", title));
    buttons.push(menu.id);
    ui.data_mut(|data| data.insert_temp(own, buttons));
    egui::Popup::menu(&menu).show(&mut rows);
    response.context_menu(&mut rows);
    let dragged = response.drag_started_by(egui::PointerButton::Primary).then_some(response.id);
    Shown { body: Rect::from_min_max(egui::pos2(room.left(), band.bottom()), room.max), dragged, chosen }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT as _, Queryable as _};

    use super::*;

    const TITLE: &str = "A panel whose name is long";

    /// What the header of a panel of 200 points gives: whether the panel has the keyboard, and the action chosen last.
    fn header() -> Harness<'static, (bool, Option<usize>)> {
        Harness::builder().with_size(Vec2::new(400.0, 200.0)).allow_missing_glyphs().build_ui_state(
            |ui, (keyed, chosen): &mut (bool, Option<usize>)| {
                let mut panel = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(egui::Pos2::ZERO, Vec2::splat(200.0))));
                let action = |icon, name, enabled| Action { icon, name, hover: name.into(), enabled };
                let actions = [action(Icon::CollapseAll, "Collapse", true), action(Icon::Fold, "Fold", false)];
                let mut rows = |_: &mut egui::Ui| {};
                let shown = show(&mut panel, "project", TITLE, *keyed, &actions, Some(Add { hover: "Add", rows: &mut rows }), |_| {});
                *chosen = chosen.or(shown.chosen);
                // A field of the panel, whose id must not change with the icons.
                panel.scope_builder(egui::UiBuilder::new().max_rect(shown.body), |ui| {
                    let field = ui.text_edit_singleline(&mut String::from("field"));
                    ui.ctx().accesskit_node_builder(field.id, |node| node.set_label("Field"));
                });
            },
            (false, None),
        )
    }

    /// The icons show with the pointer on the panel, anywhere, or the keyboard in it; the title, `+` and ⋮ stay where they are, and
    /// so do the ids of the panel.
    #[test]
    fn the_icons_show_while_the_user_is_on_the_panel_and_nothing_moves() {
        let mut harness = header();
        let there = |harness: &Harness<'_, _>| {
            let label = harness.query_all_by_role(egui::Role::Label).next().map(|node| node.rect());
            let buttons = ["Add", &format!("Menu of {TITLE}")].map(|name| harness.get_by_label(name).rect());
            let field = harness.get_by_role(egui::Role::TextInput).accesskit_node().id();
            (label, buttons, field)
        };
        let icons = |harness: &Harness<'_, _>| ["Collapse", "Fold"].map(|name| harness.query_by_label(name).is_some());
        harness.run();
        let at_rest = there(&harness);
        assert_eq!(icons(&harness), [false; 2]);
        harness.hover_at(egui::pos2(100.0, 180.0));
        harness.run();
        assert_eq!((icons(&harness), there(&harness)), ([true; 2], at_rest), "the pointer is on the panel");
        let title = at_rest.0.unwrap();
        assert!(title.right() < harness.get_by_label("Collapse").rect().left(), "{title:?}");
        harness.hover_at(egui::pos2(300.0, 100.0));
        harness.run();
        assert_eq!((icons(&harness), there(&harness)), ([false; 2], at_rest), "the pointer left it");
        harness.state_mut().0 = true;
        harness.run();
        assert_eq!((icons(&harness), there(&harness)), ([true; 2], at_rest), "the panel has the keyboard");
        // On a button of the header, the keyboard is on the panel still.
        harness.get_by_label("Collapse").focus();
        harness.run();
        harness.state_mut().0 = false;
        harness.run();
        assert_eq!(icons(&harness), [true; 2]);
        harness.key_press(egui::Key::Enter);
        harness.run();
        assert_eq!(harness.state().1, Some(0));
    }

    /// The icon of an action that cannot run now takes no click.
    #[test]
    fn a_click_on_an_icon_chooses_its_action() {
        let mut harness = header();
        harness.state_mut().0 = true;
        harness.run();
        harness.get_by_label("Fold").click();
        harness.run();
        assert_eq!(harness.state().1, None);
        harness.get_by_label("Collapse").click();
        harness.run();
        assert_eq!(harness.state().1, Some(0));
    }
}
