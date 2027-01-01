//! The start page (ide.md 10): what the IDE shows with no project open. On its left, its name and its actions; on its right,
//! the recent projects when there are any, a project no longer there marked "not found", the pages to learn from, then the
//! examples by level. In a narrow room the right goes under the left, and nothing is cut. The page knows no command: the host
//! gives the actions as palette entries, and runs what comes back.

use egui::{Align, Layout, RichText, Vec2};
use kit_i18n::{tf, tl};

use crate::key::Hover;
use crate::palette::{Entry, State};
use crate::theme::{RADIUS, Tokens};

/// A recent project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recent {
    /// Its name, shown first.
    pub name: String,
    /// Where it is, shown under it.
    pub path: String,
    /// Whether it is still there: none until the host has looked, off the thread of the window.
    pub found: Option<bool>,
}

/// A page to learn from, which the host opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lesson {
    pub name: String,
    /// What it takes the reader to, under its name.
    pub line: String,
}

/// An example shipped with the IDE: a link, which opens it whole.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Example {
    pub name: String,
    /// What it is, on hover.
    pub line: String,
    /// How it opens, said beside its link; empty, nothing is.
    pub note: String,
    /// What it holds, by level, under its link: text, not links, since one link opens them all.
    pub levels: Vec<Level>,
}

/// The things of one level that an example holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Level {
    pub name: String,
    /// What they need, in a word or two.
    pub line: String,
    pub holds: Vec<Held>,
}

/// A thing that an example holds, with its sentence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Held {
    pub name: String,
    pub line: String,
}

/// What the page shows.
pub struct Page<'a> {
    /// The mark of the IDE, drawn beside its name, and its name.
    pub mark: Option<egui::ImageSource<'a>>,
    pub title: &'a str,
    /// Under the name, such as the version.
    pub line: &'a str,
    /// What starts the work: buttons, the first in the accent.
    pub actions: &'a [Entry],
    /// The other actions: small links under the buttons.
    pub more: &'a [Entry],
    /// The recent projects: with none, the page does not speak of them.
    pub recent: &'a [Recent],
    /// The pages to learn from, in their order, numbered: with none, the page has no `Learn`.
    pub learn: &'a [Lesson],
    pub examples: &'a [Example],
    /// A problem to say, such as a project that did not open.
    pub problem: Option<&'a str>,
}

/// What the user chose on the page.
#[derive(Clone, Debug, PartialEq)]
pub enum Chosen {
    /// The entry of this index of [`Page::actions`].
    Action(usize),
    /// The entry of this index of [`Page::more`].
    More(usize),
    Recent(usize),
    Lesson(usize),
    Example(usize),
}

/// The width of the left side, of the space after it, and the most that the right side takes.
const SIDE: f32 = 184.0;
const GAP: f32 = 40.0;
const MAIN: f32 = 600.0;
/// The least width of the right side beside the left one: with less, it goes under it.
const LEAST_MAIN: f32 = 360.0;
/// The least space on each side of the page.
const MARGIN: f32 = 16.0;
/// The least width of a column of recent projects, or of pages to learn from.
const COLUMN: f32 = 180.0;
/// The width of the names of the levels, and the least width of a list that has them in a column of their own.
const LEVEL: f32 = 112.0;
const LEAST_COLUMNS: f32 = 460.0;

/// Shows the page in `ui`.
pub fn show(ui: &mut egui::Ui, page: &Page) -> Option<Chosen> {
    let mut chosen = None;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        let room = (ui.available_width() - 2.0 * MARGIN).max(0.0);
        let beside = room >= SIDE + GAP + LEAST_MAIN;
        let width = room.min(if beside { SIDE + GAP + MAIN } else { MAIN });
        ui.add_space(if beside { 40.0 } else { 16.0 });
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(((ui.available_width() - width) / 2.0).max(0.0));
            if beside {
                cell(ui, SIDE, |ui| side(ui, page, &mut chosen));
                ui.add_space(GAP);
                cell(ui, width - SIDE - GAP, |ui| main(ui, page, &mut chosen));
            } else {
                cell(ui, width, |ui| {
                    side(ui, page, &mut chosen);
                    ui.add_space(24.0);
                    main(ui, page, &mut chosen);
                });
            }
        });
        ui.add_space(24.0);
    });
    chosen
}

/// A column of a line, `width` wide whatever it holds.
pub(crate) fn cell(ui: &mut egui::Ui, width: f32, add: impl FnOnce(&mut egui::Ui)) {
    let spacing = ui.ctx().global_style().spacing.item_spacing;
    ui.allocate_ui_with_layout(Vec2::new(width, 0.0), Layout::top_down(Align::Min), |ui| {
        ui.spacing_mut().item_spacing = spacing;
        ui.set_width(width);
        add(ui);
    });
}

/// The left side: the name of the IDE and the actions.
fn side(ui: &mut egui::Ui, page: &Page, chosen: &mut Option<Chosen>) {
    ui.horizontal(|ui| {
        if let Some(mark) = &page.mark {
            ui.add(egui::Image::new(mark.clone()).fit_to_exact_size(Vec2::splat(28.0)).alt_text(tf!("{title} logo", title = page.title)));
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.label(RichText::new(page.title).size(18.0).strong());
            ui.label(RichText::new(page.line).small().weak());
        });
    });
    ui.add_space(16.0);
    for (index, action) in page.actions.iter().enumerate() {
        if button(ui, action, index == 0) {
            *chosen = Some(Chosen::Action(index));
        }
    }
    ui.add_space(12.0);
    for (index, action) in page.more.iter().enumerate() {
        if link(ui, action) {
            *chosen = Some(Chosen::More(index));
        }
    }
}

/// Whether the user clicked on `response`, that of `action`, which can be chosen; says why when it cannot.
fn taken(response: egui::Response, action: &Entry) -> bool {
    match &action.state {
        State::Disabled(why) => {
            response.on_hover_text(why).on_disabled_hover_text(why);
            false
        }
        State::Enabled => response.clicked(),
    }
}

/// An action as a button of the width of its column, its key at its right end.
fn button(ui: &mut egui::Ui, action: &Entry, first: bool) -> bool {
    let tokens = Tokens::of(ui.ctx());
    let enabled = !matches!(action.state, State::Disabled(_));
    let mut text = RichText::new(action.label.as_str());
    if first {
        text = text.color(tokens.on_accent);
    }
    // The room that grows keeps the name on the left.
    let mut button = egui::Button::new((text, egui::Atom::grow())).corner_radius(RADIUS).min_size(Vec2::new(ui.available_width(), 28.0));
    if first {
        button = button.fill(tokens.accent);
    }
    let mut response = ui.add_enabled(enabled, button);
    if let Some(key) = action.key.as_deref() {
        let room = response.rect.shrink2(Vec2::new(8.0, 0.0));
        let font = egui::TextStyle::Button.resolve(ui.style());
        let name = ui.painter().layout_no_wrap(action.label.clone(), font, egui::Color32::PLACEHOLDER).size().x;
        // One too long for the button, or that would go over its name, is on its hover, as that of a link.
        if crate::key::paint_at_end(ui, key, room, (room.width() / 2.0).min(room.width() - name - 8.0)) == 0.0 {
            response = Hover::of_key(Some(key)).on(response);
        }
    }
    taken(response, action)
}

/// An action as a link, its key on hover.
fn link(ui: &mut egui::Ui, action: &Entry) -> bool {
    let text = RichText::new(action.label.as_str());
    let text = if matches!(action.state, State::Enabled) { text } else { text.weak() };
    let response = ui.link(text);
    taken(Hover::of_key(action.key.as_deref()).on(response), action)
}

fn heading(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(15.0).strong());
}

/// The right side: a problem, the recent projects, the pages to learn from, the examples.
fn main(ui: &mut egui::Ui, page: &Page, chosen: &mut Option<Chosen>) {
    if let Some(problem) = page.problem {
        ui.label(RichText::new(problem).color(ui.visuals().warn_fg_color));
        ui.add_space(16.0);
    }
    if !page.recent.is_empty() {
        heading(ui, tl!("Recent"));
        ui.add_space(4.0);
        recent(ui, page.recent, chosen);
        ui.add_space(16.0);
    }
    if !page.learn.is_empty() {
        ui.horizontal_wrapped(|ui| {
            heading(ui, tl!("Learn"));
            ui.label(RichText::new(tl!("short pages, in the browser")).weak());
        });
        ui.add_space(4.0);
        learn(ui, page.learn, chosen);
        ui.add_space(16.0);
    }
    if page.examples.is_empty() {
        return;
    }
    heading(ui, tl!("Examples"));
    ui.add_space(4.0);
    for (index, example) in page.examples.iter().enumerate() {
        ui.horizontal_wrapped(|ui| {
            if ui.link(&example.name).on_hover_text(&example.line).clicked() {
                *chosen = Some(Chosen::Example(index));
            }
            if !example.note.is_empty() {
                ui.label(RichText::new(&example.note).weak());
            }
        });
        if !example.levels.is_empty() {
            ui.add_space(4.0);
            levels(ui, &example.levels);
            ui.separator();
        }
    }
}

/// Lays `items` out in as many columns as there is room for: `add` draws one, by its index.
fn columns<T>(ui: &mut egui::Ui, items: &[T], mut add: impl FnMut(&mut egui::Ui, usize, &T)) {
    let gap = 16.0;
    let columns = ((ui.available_width() + gap) / (COLUMN + gap)).floor().max(1.0);
    let width = ((ui.available_width() + gap) / columns - gap).max(0.0);
    for (row, line) in items.chunks(columns as usize).enumerate() {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (column, item) in line.iter().enumerate() {
                cell(ui, width, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    add(ui, row * columns as usize + column, item);
                });
            }
        });
    }
}

/// The recent projects.
fn recent(ui: &mut egui::Ui, recent: &[Recent], chosen: &mut Option<Chosen>) {
    columns(ui, recent, |ui, index, project| {
        let gone = project.found == Some(false);
        ui.horizontal_wrapped(|ui| {
            let name = RichText::new(&project.name);
            let name = if gone { name.weak().strikethrough() } else { name };
            if ui.add_enabled(!gone, egui::Link::new(name)).on_hover_text(&project.path).clicked() {
                *chosen = Some(Chosen::Recent(index));
            }
            if gone {
                ui.label(RichText::new(tl!("not found")).small().italics().weak());
            }
        });
        ui.add(egui::Label::new(RichText::new(&project.path).small().weak()).truncate());
    });
}

/// The pages to learn from, numbered.
fn learn(ui: &mut egui::Ui, lessons: &[Lesson], chosen: &mut Option<Chosen>) {
    columns(ui, lessons, |ui, index, lesson| {
        if ui.link(format!("{}. {}", index + 1, lesson.name)).clicked() {
            *chosen = Some(Chosen::Lesson(index));
        }
        ui.label(RichText::new(&lesson.line).small().weak());
    });
}

fn heading_of(ui: &mut egui::Ui, level: &Level) {
    ui.label(&level.name);
    ui.label(RichText::new(&level.line).small().weak());
}

/// What an example holds, by level: the level, the names and their sentences in three columns; where there is not the room,
/// one under the other.
fn levels(ui: &mut egui::Ui, levels: &[Level]) {
    let font = egui::TextStyle::Monospace.resolve(ui.style());
    let width_of = |held: &Held| ui.painter().layout_no_wrap(held.name.clone(), font.clone(), egui::Color32::PLACEHOLDER).size().x;
    let names = levels.iter().flat_map(|level| &level.holds).map(width_of).fold(0.0, f32::max).ceil();
    let gap = 16.0;
    let sentences = ui.available_width() - LEVEL - names - 2.0 * gap;
    let columns = ui.available_width() >= LEAST_COLUMNS && sentences > LEVEL;
    for level in levels {
        ui.separator();
        if !columns {
            ui.horizontal_wrapped(|ui| heading_of(ui, level));
            for held in &level.holds {
                ui.indent(&held.name, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(RichText::new(&held.name).monospace());
                    ui.label(RichText::new(&held.line).weak());
                });
            }
            continue;
        }
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            cell(ui, LEVEL, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                heading_of(ui, level);
            });
            cell(ui, names + gap + sentences, |ui| {
                for held in &level.holds {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        cell(ui, names, |ui| {
                            ui.label(RichText::new(&held.name).monospace());
                        });
                        cell(ui, sentences, |ui| {
                            ui.label(RichText::new(&held.line).weak());
                        });
                    });
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT as _, Queryable as _};

    use super::*;

    fn held(name: &str, line: &str) -> Held {
        Held { name: name.to_owned(), line: line.to_owned() }
    }

    /// A context with one face for every text: the tests have none of the app.
    fn with_a_face() -> egui::Context {
        let mut fonts = egui::FontDefinitions::empty();
        let inter = egui::FontData::from_static(include_bytes!("../../../assets/fonts/Inter-Regular.ttf"));
        fonts.font_data.insert("Inter".to_owned(), inter.into());
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            fonts.families.insert(family, vec!["Inter".to_owned()]);
        }
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts);
        ctx
    }

    /// Everything that the page shows is inside it, however narrow it is: it was cut on its left under 760.
    #[test]
    fn nothing_is_cut_at_any_width() {
        let actions = [Entry { key: Some("Ctrl+N".to_owned()), ..Entry::new("new", "New project…") }, Entry::new("open", "Open folder…")];
        let more = [Entry::new("settings", "Settings…")];
        let project = |name: &str, found| Recent { name: name.to_owned(), path: format!("C:\\Users\\me\\Documents\\benches\\{name}"), found };
        let recent = [project("supply_test", Some(true)), project("old_bench", Some(false)), project("relays", None), project("rack", None)];
        let level = |name: &str, holds| Level { name: name.to_owned(), line: "simulated".to_owned(), holds };
        let examples = [Example {
            name: "The examples".to_owned(),
            line: String::new(),
            note: "one project, copied into your documents, and a note long enough to need two lines".to_owned(),
            levels: vec![
                level("One instrument", vec![held("check_voltage", "Checks the voltage of a multimeter against its limits")]),
                level("A whole bench", vec![held("run_station", "Tests a product step by step: a multimeter, a power supply and relays")]),
            ],
        }];
        let lesson = |name: &str| Lesson { name: name.to_owned(), line: "What it takes the reader to, in one sentence".to_owned() };
        let learn = [lesson("Install and run an example"), lesson("Draw a program"), lesson("Give it a panel")];
        for width in [260.0, 420.0, 610.0, 620.0, 700.0, 860.0, 1600.0] {
            let mut harness = Harness::builder().with_size(Vec2::new(width, 1400.0)).with_context(with_a_face()).build_ui(|ui| {
                let page = Page {
                    mark: None,
                    title: "An IDE",
                    line: "1.0",
                    actions: &actions,
                    more: &more,
                    recent: &recent,
                    learn: &learn,
                    examples: &examples,
                    problem: Some("A project did not open, for a reason that takes some words to say"),
                };
                assert_eq!(show(ui, &page), None);
            });
            harness.run_steps(3);
            for label in [
                "An IDE",
                "New project…",
                "Settings…",
                "Recent",
                "rack",
                "not found",
                "3. Give it a panel",
                "The examples",
                "A whole bench",
                "check_voltage",
            ] {
                let rect = harness.get_by_label(label).rect();
                assert!(rect.left() >= MARGIN - 1.0 && rect.right() <= width - MARGIN + 1.0, "{label} at {width}: {rect:?}");
            }
            let cut = harness.root().children_recursive().filter(|node| node.accesskit_node().label().is_some()).find(|node| {
                let rect = node.rect();
                rect.left() < 0.0 || rect.right() > width
            });
            assert!(cut.is_none(), "at {width}: {cut:?}");
        }
    }
}
