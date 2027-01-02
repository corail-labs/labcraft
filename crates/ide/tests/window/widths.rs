//! What does not fit: every panel, every view of a tab and every dialog, in a large and in a small window, with the words of
//! today and with words 30% longer, as a translation has them (#1423; ide.md 2 to 4 and 9). Nothing is drawn: what egui would paint
//! gives the texts, its widgets and the AccessKit tree give the controls.
//!
//! The longer words are those of today in a face whose letters are 30% wider ([`wider`]): the app that ships has nothing of it.

use std::collections::{BTreeMap, BTreeSet};

use egui::accesskit::Role;
use egui::{FontData, Pos2, Rect, Shape, Vec2, pos2, vec2};
use egui_kittest::kittest::NodeT as _;

use super::craft_ui_fonts::{Family, FontRef, I18nScripts, SystemFonts, UiFonts};
use super::dialogs::agent_asks;
use super::locked::execute;
use super::*;

/// The faces of the app: Inter for the panels, Hack for the notation and the text.
static INTER: &[u8] = include_bytes!("../../../../assets/fonts/Inter-Regular.ttf");

/// `face` with each letter `by` times as wide, its drawing unchanged: the advances of its table `hmtx`.
fn wider(face: &[u8], by: f32) -> Vec<u8> {
    let short = |at: usize| u16::from_be_bytes([face[at], face[at + 1]]);
    let long = |at: usize| u32::from_be_bytes([face[at], face[at + 1], face[at + 2], face[at + 3]]) as usize;
    let table =
        |tag: &[u8]| (0..usize::from(short(4))).map(|table| 12 + 16 * table).find(|at| &face[*at..at + 4] == tag).map(|at| long(at + 8)).unwrap();
    let (advances, count) = (table(b"hmtx"), usize::from(short(table(b"hhea") + 34)));
    let mut wide = face.to_vec();
    for at in (0..count).map(|letter| advances + 4 * letter) {
        wide[at..at + 2].copy_from_slice(&((f32::from(short(at)) * by).round() as u16).to_be_bytes());
    }
    wide
}

/// A text as egui would paint it: its rows on the screen, and what clips them.
#[derive(Clone, Debug)]
pub(super) struct Text {
    pub(super) text: String,
    rows: Vec<Rect>,
    clip: Rect,
    elided: bool,
}

/// A control, whole, and the part of it that its panel or its dialog shows.
#[derive(Clone, Debug)]
struct Control {
    id: u64,
    name: String,
    rect: Rect,
    seen: Rect,
    layer: Option<egui::LayerId>,
    kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Control,
    Field,
    /// A text that is not clicked. egui paints nothing of one that is wholly out of view: its place alone says so.
    Label,
}

/// What a frame shows, in front: with a dialog open, the dialog alone.
pub(super) struct Seen {
    pub(super) texts: Vec<Text>,
    controls: Vec<Control>,
    /// The dialog in front, with its margins.
    dialog: Option<Rect>,
}

/// The texts of `shape`, but those of the canvas, which are in the face of the notation: the user places them.
fn texts_of(shape: &Shape, clip: Rect, found: &mut Vec<Text>) {
    match shape {
        Shape::Vec(shapes) => shapes.iter().for_each(|shape| texts_of(shape, clip, found)),
        Shape::Text(text) if text.angle == 0.0 && !text.galley.job.text.trim().is_empty() => {
            let notation = egui::FontFamily::Name(labcraft_editor::FAMILY.into());
            if text.galley.job.sections.iter().any(|section| section.format.font_id.family == notation) {
                return;
            }
            let rows = text.galley.rows.iter().filter(|row| row.row.glyphs.iter().any(|glyph| !glyph.chr.is_whitespace()));
            let rows = rows.map(|row| row.rect_without_leading_space().translate(text.pos.to_vec2())).collect();
            found.push(Text { text: text.galley.job.text.clone(), rows, clip, elided: text.galley.elided });
        }
        _ => {}
    }
}

/// The texts of `shapes`, clipped by `window` too.
fn texts_in(shapes: &[egui::epaint::ClippedShape], window: Rect) -> Vec<Text> {
    let mut texts = Vec::new();
    for clipped in shapes {
        texts_of(&clipped.shape, clipped.clip_rect.intersect(window), &mut texts);
    }
    texts
}

/// Whether `shape` is the ground that a dialog puts over the whole window.
fn covers(shape: &Shape, window: Rect) -> bool {
    matches!(shape, Shape::Rect(rect) if rect.rect.contains_rect(window) && rect.fill != egui::Color32::TRANSPARENT && !rect.fill.is_opaque())
}

fn is_control(role: Role) -> bool {
    use Role::{Button, CheckBox, ComboBox, Link, MultilineTextInput, RadioButton, Slider, SpinButton, Tab, TextInput};
    matches!(role, Button | CheckBox | ComboBox | Link | MultilineTextInput | RadioButton | Slider | SpinButton | Tab | TextInput)
}

pub(super) fn look(harness: &Harness<'_, State>) -> Seen {
    let window = harness.ctx.content_rect();
    let front = harness.ctx.memory(egui::Memory::top_modal_layer);
    let shapes = &harness.output().shapes;
    let first = front.and_then(|_| shapes.iter().rposition(|clipped| covers(&clipped.shape, window))).unwrap_or(0);
    let texts = texts_in(&shapes[first..], window);
    let places: BTreeMap<u64, egui::WidgetRect> = harness.ctx.viewport(|viewport| {
        let widgets = viewport.prev_pass.widgets.layers().flat_map(|(_, widgets)| widgets);
        widgets.map(|widget| (widget.id.value(), *widget)).collect()
    });
    let mut controls = Vec::new();
    for node in harness.root().children_recursive() {
        let access = node.accesskit_node();
        let kind = match access.role() {
            Role::TextInput | Role::MultilineTextInput => Kind::Field,
            Role::Label => Kind::Label,
            role if is_control(role) => Kind::Control,
            _ => continue,
        };
        let id = (u128::from(access.id()) >> 64) as u64;
        let name = access.label().or_else(|| access.value()).unwrap_or_default();
        let name = format!("the {:?} `{name}`", access.role());
        // The strip of the dock draws its own: they have a place in the tree alone.
        let place = places.get(&id);
        let layer = place.map(|place| place.layer_id);
        if front.is_some() && layer != front {
            continue;
        }
        let (rect, seen) = place.map_or_else(|| (node.rect(), node.rect().intersect(window)), |place| (place.rect, place.interact_rect));
        controls.push(Control { id, name, rect, seen, layer, kind });
    }
    let dialog = front.and_then(|front| harness.ctx.memory(|memory| memory.area_rect(front.id)));
    Seen { texts, controls, dialog }
}

/// How far `rect` goes past `edge`, and which way: none when it is in it, but for a point that rounding takes.
fn past(rect: Rect, edge: Rect) -> Option<(f32, &'static str, Vec2)> {
    let sides = [
        (rect.right() - edge.right(), "right", vec2(1.0, 0.0)),
        (edge.left() - rect.left(), "left", vec2(-1.0, 0.0)),
        (rect.bottom() - edge.bottom(), "bottom", vec2(0.0, 1.0)),
        (edge.top() - rect.top(), "top", vec2(0.0, -1.0)),
    ];
    sides.into_iter().filter(|(by, ..)| *by > 1.5).max_by(|a, b| a.0.total_cmp(&b.0))
}

/// Where each control and each text is, by its id or by its words and their place among the same words.
type Places = BTreeMap<What, Pos2>;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum What {
    Control(u64),
    Text(String, usize),
}

/// Each text with what names it.
fn named(texts: &[Text]) -> impl Iterator<Item = (What, &Text)> {
    let mut same = BTreeMap::<&str, usize>::new();
    texts.iter().map(move |text| {
        let nth = same.entry(&text.text).or_default();
        *nth += 1;
        (What::Text(text.text.clone(), *nth), text)
    })
}

fn places(seen: &Seen) -> Places {
    let controls = seen.controls.iter().map(|control| (What::Control(control.id), control.rect.min));
    controls.chain(named(&seen.texts).filter_map(|(what, text)| Some((what, text.rows.first()?.min)))).collect()
}

/// What each turn of the wheel moved, towards which side: a list of a hundred lines is tried once.
type Moved = Vec<(Vec2, BTreeSet<What>)>;

fn wheel(harness: &mut Harness<'_, State>, at: Pos2, delta: Vec2) {
    harness.input_mut().events.push(egui::Event::PointerMoved(at));
    steps(harness, 1);
    harness.input_mut().events.push(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta,
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: Modifiers::NONE,
    });
    steps(harness, 4);
}

/// Whether a turn of the wheel over what is seen, `edge`, brings `what`, which goes past it `towards` a side.
fn scrolls(harness: &mut Harness<'_, State>, moved: &mut Moved, what: &What, edge: Rect, towards: Vec2) -> bool {
    if moved.iter().any(|(side, all)| *side == towards && all.contains(what)) {
        return true;
    }
    let inside = edge.intersect(harness.ctx.content_rect());
    // On the side that cuts it: `edge` may be turned over when nothing of it is seen.
    let mut at = inside.center();
    match (towards.x, towards.y) {
        (1.0, _) => at.x = inside.right() - 14.0,
        (-1.0, _) => at.x = inside.left() + 14.0,
        (_, 1.0) => at.y = inside.bottom() - 6.0,
        _ => at.y = inside.top() + 6.0,
    }
    // What the pointer changes where it rests is not what the wheel moves.
    harness.input_mut().events.push(egui::Event::PointerMoved(at));
    steps(harness, 4);
    let before = places(&look(harness));
    wheel(harness, at, -towards * 24.0);
    let after = places(&look(harness));
    wheel(harness, at, towards * 24.0);
    let nearer = |(what, from): (&What, &Pos2)| after.get(what).is_some_and(|to| (*from - *to).dot(towards) > 1.0).then(|| what.clone());
    let all: BTreeSet<What> = before.iter().filter_map(nearer).collect();
    let reached = all.contains(what);
    moved.push((towards, all));
    reached
}

/// Whether the pointer on the text cut shows the whole of it.
fn whole_on_hover(harness: &mut Harness<'_, State>, text: &Text) -> bool {
    let Some(row) = text.rows.first() else { return false };
    let row = row.intersect(text.clip);
    let whole = |harness: &Harness<'_, State>| {
        let texts = texts_in(&harness.output().shapes, Rect::EVERYTHING);
        texts.iter().filter(|seen| !seen.elided && seen.text.contains(text.text.trim())).count()
    };
    // The same words may show elsewhere, as those of a tab: the pointer has to bring them once more.
    harness.input_mut().events.push(egui::Event::PointerGone);
    steps(harness, 2);
    let before = whole(harness);
    harness.input_mut().events.push(egui::Event::PointerMoved(pos2(row.left() + 8.0_f32.min(row.width() / 2.0), row.center().y)));
    steps(harness, 5);
    let after = whole(harness);
    harness.input_mut().events.push(egui::Event::PointerGone);
    steps(harness, 2);
    after > before
}

/// Whether the text is a name that the user wrote, alone or with a sign: the names of [`window`] say so themselves.
fn is_of_the_user(text: &str) -> bool {
    text.split_whitespace().all(|word| word.contains("zz") || !word.chars().any(char::is_alphabetic))
}

/// What does not fit in the window as it is, each with what the message says of it.
fn defects(harness: &mut Harness<'_, State>) -> Vec<String> {
    let seen = look(harness);
    let (mut found, mut moved) = (Vec::new(), Moved::new());
    for (what, text) in named(&seen.texts) {
        let said: String = text.text.chars().take(60).collect::<String>().replace('\n', " ");
        let cut = text.rows.iter().filter_map(|row| past(*row, text.clip)).max_by(|a, b| a.0.total_cmp(&b.0));
        if text.elided {
            let row = text.rows.first().map_or(Rect::NOTHING, |row| row.intersect(text.clip));
            let control =
                row.is_positive() && seen.controls.iter().any(|control| control.kind == Kind::Control && control.rect.contains(row.center()));
            // The messages of `Problems` and of the status bar are cut where their line ends (ide.md 2 and 4), as the hint of a field is,
            // whole on hover: never what a dialog says, nor the name of a button.
            let in_status_bar = super::messages::in_bar(row, harness.ctx.content_rect().bottom());
            let never = !in_status_bar && (control || seen.dialog.is_some()) && !is_of_the_user(&text.text);
            // A line that a scroll shows in part is whole in the tall window.
            let in_part = text.rows.first().is_some_and(|whole| whole.height() - row.height() > 1.0);
            if never || !(in_part || whole_on_hover(harness, text)) {
                found
                    .push(format!("the text `{said}` is cut with `…`{}", if never { "" } else { ", and the pointer does not show the whole of it" }));
            }
        } else if let Some((by, side, towards)) = cut
            && !scrolls(harness, &mut moved, &what, text.clip, towards)
            && !(is_of_the_user(&text.text) && whole_on_hover(harness, text))
        {
            found.push(format!("the text `{said}` goes {by:.0} past the {side} edge, where no scroll reaches"));
        }
        if let (Some(dialog), None) = (seen.dialog, cut)
            && let Some((by, side, _)) = text.rows.iter().find_map(|row| past(*row, dialog))
        {
            found.push(format!("the text `{said}` goes {by:.0} past the {side} edge of its dialog"));
        }
    }
    for control in &seen.controls {
        // A label that shows in part has its rows, above.
        if control.kind == Kind::Label && control.seen.is_positive() {
            continue;
        }
        if let Some((by, side, towards)) = past(control.rect, control.seen)
            && !scrolls(harness, &mut moved, &What::Control(control.id), control.seen, towards)
        {
            found.push(format!("{} goes {by:.0} past the {side} edge, where no scroll reaches", control.name));
        } else if let Some(dialog) = seen.dialog
            && let Some((by, side, _)) = past(control.rect.intersect(control.seen), dialog)
        {
            found.push(format!("{} goes {by:.0} past the {side} edge of its dialog", control.name));
        }
    }
    let clicked: Vec<_> = seen.controls.iter().filter(|control| control.kind != Kind::Label).collect();
    for (at, one) in clicked.iter().enumerate() {
        for other in &clicked[at + 1..] {
            let (a, b) = (one.rect.intersect(one.seen), other.rect.intersect(other.seen));
            let both = a.intersect(b);
            // A button in a line that is clicked too is smaller than it.
            let inside = a.expand(1.0).contains_rect(b) || b.expand(1.0).contains_rect(a);
            let nested = inside && a.area().min(b.area()) < 0.8 * a.area().max(b.area());
            if one.layer == other.layer && both.width() > 2.0 && both.height() > 2.0 && !nested {
                found.push(format!("{} is over {}, by {:.0} x {:.0}", other.name, one.name, both.width(), both.height()));
            }
        }
    }
    // The height of a row has room above and under its letters.
    let letters = |text: &Text| text.rows.iter().map(|row| row.shrink2(vec2(1.0, 3.0)).intersect(text.clip)).collect();
    let rows: Vec<Vec<Rect>> = seen.texts.iter().map(letters).collect();
    for (at, one) in seen.texts.iter().enumerate() {
        for (next, other) in seen.texts.iter().enumerate().skip(at + 1) {
            let over = |a: &Rect| rows[next].iter().map(|b| a.intersect(*b)).find(|both| both.width() > 1.0 && both.height() > 1.0);
            if one.text != other.text
                && let Some(both) = rows[at].iter().find_map(over)
            {
                found.push(format!("the text `{}` is over `{}`, by {:.0} x {:.0}", other.text, one.text, both.width(), both.height()));
            }
        }
    }
    found
}

const NAMED: &str = "labcraft 1\n\nuse core\n\n/// Measures.\nfn zz_measure_the_voltage_of_the_first_supply(zz_level: f64[V] = 2.0 V) -> (zz_result: f64[V]) {\n    zz_result = core.mul(zz_level, 2.0)\n}\n";
const PANEL: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64 = 1.0) -> (y: f64) {\n    a = core.mul(x, 2.0)\n    y = core.add(a, 1.0)\n}\n\npanel {\n    control x: numeric\n    indicator y: numeric\n}\n";
const TYPE: &str = "labcraft 1\n\n/// A step.\ntype zz_Step = struct { zz_low: f64[V], zz_high: f64[V] }\n";

/// A library of another folder that the project uses, two that use a third one, two that are not there, and one whose name is taken.
const LINK: (&str, &str) = (
    "/p/labcraft.toml",
    "[dependencies]\nzz_readings_of_the_first_supply = { path = \"../zz_bench_a/zz_readings_of_the_first_supply\" }\nzz_gone = { path = \"../zz_gone\" }\nzz_lost = { path = \"../zz_lost\" }\nzz_meas = { path = \"../zz_bench_a/zz_limits\" }\nzz_low = { path = \"../zz_low\" }\nzz_high = { path = \"../zz_high\" }\n",
);
/// Those outside the project, `zz_limits` which it can add with them.
const LINKED: [(&str, &str); 8] = [
    (
        "/zz_bench_a/zz_readings_of_the_first_supply/labcraft.toml",
        "version = \"1.2.0\"\ndescription = \"zz_readings of the first supply, as zz_bench_a takes them at night\"\nprivate = [\"zz_own\"]\n",
    ),
    ("/zz_bench_a/zz_readings_of_the_first_supply/zz_own.lcf", "labcraft 1\n\nfn zz_own() -> () {}\n"),
    ("/zz_bench_a/zz_limits/zz_within.lcf", "labcraft 1\n\nuse core\n\nfn zz_within(x: f64) -> (y: f64) {\n    y = core.abs(x)\n}\n"),
    ("/zz_low/labcraft.toml", "[dependencies]\nzz_filters = { path = \"../zz_filters\" }\n"),
    ("/zz_low/zz_pass.lcf", "labcraft 1\n\nuse zz_filters\n\nfn zz_pass(x: f64) -> (y: f64) {\n    y = zz_filters.zz_gain(x)\n}\n"),
    ("/zz_high/labcraft.toml", "[dependencies]\nzz_filters = { path = \"../zz_filters\" }\n"),
    ("/zz_high/zz_pass.lcf", "labcraft 1\n\nuse zz_filters\n\nfn zz_pass(x: f64) -> (y: f64) {\n    y = zz_filters.zz_gain(x)\n}\n"),
    ("/zz_filters/zz_gain.lcf", "labcraft 1\n\nfn zz_gain(x: f64) -> (y: f64) {\n    y = x\n}\n"),
];
const LINKED_PAGE: &str = "<linked>/zz_readings_of_the_first_supply/labcraft.toml";

/// The dialog `Add library`, on this folder.
fn add_library(harness: &mut Harness<'_, State>, folder: &str) {
    harness.state_mut().ide.ask("library.add");
    steps(harness, 3);
    harness.input_mut().events.push(egui::Event::Text(folder.to_owned()));
    steps(harness, 12);
}

const LIBRARY: (&str, &str) = ("/p/zz_meas/labcraft.toml", "name = \"zz_meas\"\nversion = \"1.2.0\"\ndescription = \"zz_readings_of_each_supply\"\n");

/// The window at this size, with no margin around it, its words `by` times as wide, and what `more` shows over it. In the `column`,
/// every function has its window.
pub(super) fn window(size: Vec2, by: f32, column: bool, more: fn(&egui::Context)) -> Harness<'static, State> {
    let project = [("/p/zz_measure_the_voltage_of_the_first_supply.lcf", NAMED), ("/p/main.lcf", PANEL), ("/p/zz_Step.lct", TYPE), LIBRARY, LINK];
    let host = fake_with(&[&project[..], &LINKED].concat());
    let mut prefs = simulated(Prefs::default());
    let ctx = egui::Context::default();
    if column {
        prefs.settings.insert(labcraft_engine::settings::FUNCTIONS_IN_WINDOWS.to_owned(), json!(true));
        prefs.column.width = Some(size.x);
        host.session.borrow_mut().with_windows();
    }
    let fonts = UiFonts::new(&I18nScripts)
        .app_face("Inter", FontData::from_owned(wider(INTER, by)), &[FontRef::proportional()])
        .app_face("Hack", FontData::from_static(labcraft_editor::HACK), &[FontRef::monospace(), FontRef::named(labcraft_editor::FAMILY)])
        .family(Family::named(labcraft_editor::FAMILY).monospaced())
        .system_fonts(SystemFonts::Off);
    install_fonts(&ctx, None, &fonts);
    let mut ide = Ide::new(&ctx, prefs);
    ide.before_input(&ctx);
    let mut harness = harness_of(ctx, ide, host, size, move |ui, state| {
        // The harness keeps a margin around what it shows, which the window does not have.
        let whole = ui.ctx().content_rect();
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(whole));
        ui.set_clip_rect(whole);
        show(&mut ui, state);
        more(ui.ctx());
    });
    #[cfg(feature = "native-windows")]
    if column {
        super::detached::open_windows(&harness.ctx);
        // The system says where the window of the project is, which has the keyboard.
        let info = harness.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default();
        let place = Some(Rect::from_min_size(pos2(200.0, 100.0), size));
        (info.inner_rect, info.outer_rect, info.native_pixels_per_point, info.maximized) = (place, place, Some(1.0), Some(false));
    }
    steps(&mut harness, 8);
    let bar: Vec<_> = texts_in(&harness.output().shapes, Rect::EVERYTHING).into_iter().map(|text| text.text).collect();
    assert_eq!(bar.iter().any(|text| text.contains("window")), column, "the column alone says how many windows are open: {bar:?}");
    harness.ctx.all_styles_mut(|style| style.interaction.tooltip_delay = 0.0);
    harness
}

pub(super) type Open = Box<dyn Fn(&mut Harness<'_, State>)>;

/// A key pressed and released in one frame, which the window of the project has before those of the functions.
fn key(harness: &mut Harness<'_, State>, key: Key, modifiers: Modifiers) {
    let press = |pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
    harness.input_mut().events.extend([press(true), press(false)]);
    steps(harness, 6);
}

pub(super) fn panels(column: bool) -> Vec<(String, Open)> {
    let mut all: Vec<(String, Open)> = Vec::new();
    for (_, id, title) in labcraft_ide::pane::PANELS {
        // The column has no `Inspector` (ide.md 9).
        if column && *id == "inspector" {
            continue;
        }
        let open: Open = Box::new(move |harness| {
            // The windows of the functions have the keyboard first.
            #[cfg(feature = "native-windows")]
            if column {
                super::detached::focus(harness, Some("main"));
                super::detached::focus(harness, None);
            }
            key(harness, Key::F5, Modifiers::NONE);
            key(harness, Key::P, Modifiers::COMMAND | Modifiers::SHIFT);
            harness.input_mut().events.push(egui::Event::Text(format!("view.toggle_panel {{\"panel\": \"{id}\", \"on\": true}}")));
            steps(harness, 2);
            key(harness, Key::Enter, Modifiers::NONE);
            // The name of a view is in its header at a side, on its tab at the bottom, where the one in front is lit.
            let headed = look(harness).texts.iter().any(|text| text.text == *title);
            let lit = tab(harness, title).is_some_and(|tab| tab.accesskit_node().is_selected() == Some(true));
            assert!(headed || lit, "the panel {title}: shown");
        });
        all.push((format!("the panel {title}"), open));
    }
    if !column {
        let shown = |id: &'static str| {
            move |harness: &mut Harness<'_, State>| run_in_palette(harness, &format!("view.toggle_panel {{\"panel\": \"{id}\", \"on\": true}}"))
        };
        let (inspector, search) = (shown("inspector"), shown("search"));
        let node: Open = Box::new(move |harness| {
            inspector(harness);
            execute(harness, "view.select", &json!({ "function": "main", "nodes": ["a"] }));
            assert!(!selection(harness).nodes.is_empty(), "a node is selected");
        });
        let results: Open = Box::new(move |harness| {
            search(harness);
            // The field has the keyboard. The search is made a moment after the last letter.
            harness.input_mut().events.push(egui::Event::Text("zz".to_owned()));
            steps(harness, 12);
            assert!(harness.query_all_by_label_contains("result").next().is_some(), "the search has results");
        });
        all.extend([("the panel Inspector on a node".to_owned(), node), ("the panel Search with results".to_owned(), results)]);
    }
    all
}

pub(super) fn views() -> Vec<(String, Open)> {
    let mut all: Vec<(String, Open)> = Vec::new();
    for view in labcraft_engine::view::views_of(&Opened::Function(String::new())) {
        let view = view.as_str();
        let open: Open = Box::new(move |harness| execute(harness, "view.set_view", &json!({ "function": "main", "view": view })));
        all.push((format!("the view {view} of a function"), open));
    }
    for view in labcraft_engine::view::views_of(&Opened::Type(String::new())) {
        let view = view.as_str();
        let open: Open = Box::new(move |harness| {
            execute(harness, "view.show_file", &json!({ "file": "zz_Step.lct" }));
            execute(harness, "view.set_view", &json!({ "file": "zz_Step.lct", "view": view }));
        });
        all.push((format!("the view {view} of a type"), open));
    }
    for view in labcraft_engine::view::views_of(&Opened::Library(String::new())) {
        let view = view.as_str();
        let open: Open = Box::new(move |harness| {
            execute(harness, "view.show_file", &json!({ "file": "zz_meas/labcraft.toml" }));
            execute(harness, "view.set_view", &json!({ "file": "zz_meas/labcraft.toml", "view": view }));
        });
        all.push((format!("the view {view} of a library"), open));
    }
    for (name, file) in [("found", LINKED_PAGE), ("not found", "<linked>/zz_gone/labcraft.toml"), ("not linked", "<linked>/zz_meas/labcraft.toml")] {
        let open: Open = Box::new(move |harness| execute(harness, "view.show_file", &json!({ "file": file })));
        all.push((format!("the page of a library of another folder, {name}"), open));
    }
    all.push(("the start page".to_owned(), Box::new(|harness| harness.state_mut().ide.ask("ide.home"))));
    all
}

fn release() -> labcraft_ide::updates::Release {
    let notes = "Cases of the user in the palette, a slider for the zoom, and the first libraries of the project.".to_owned();
    labcraft_ide::updates::Release { version: "10.10.10".to_owned(), notes, page: "https://example.com".to_owned(), installs: true }
}

/// The dialog of a newer version, once `buttons` were clicked in it one after the other.
fn newer(harness: &mut Harness<'_, State>, buttons: &[&str]) {
    harness.state_mut().ide.set_checks_updates(true);
    harness.state_mut().ide.ask("ide.check_updates");
    steps(harness, 2);
    harness.state_mut().ide.update_found(labcraft_ide::updates::Found::Newer(release()), true);
    steps(harness, 2);
    for button in buttons {
        harness.get_by_label(button).click();
        steps(harness, 2);
    }
}

/// Every dialog, by the file that shows it, in each of the states that change what it holds.
pub(super) fn dialogs() -> Vec<(String, Open)> {
    use labcraft_engine::consent::{Asked, Reaches};
    use labcraft_ide::agents::Asks;
    let mut all: Vec<(String, Open)> = Vec::new();
    for (name, open, ..) in super::dialogs::DIALOGS {
        all.push((name.to_owned(), Box::new(open)));
    }
    let mut more = |name: &str, open: fn(&mut Harness<'_, State>)| all.push((name.to_owned(), Box::new(open)));
    more("Add library, a folder read", |harness| add_library(harness, "../zz_bench_a/zz_limits"));
    more("Add library, a folder refused", |harness| add_library(harness, "../zz_bench_a/zz_readings_of_the_first_supply"));
    more("Copy into the project, two together", |harness| {
        run_in_palette(harness, "library.copy_into_project {\"names\": [\"zz_low\"]}");
        steps(harness, 4);
    });
    more("the export", |harness| harness.state_mut().ide.ask("ide.export_diagram"));
    more("the command palette", palette_key);
    more("what has to move too", |harness| super::moving::stays_behind(harness, 1));
    more("what has to move too, many", |harness| super::moving::stays_behind(harness, 12));
    more("the first connection of an agent", |harness| agent_asks(harness, Asks::Connect));
    more("the question of the folder of an agent", |harness| agent_asks(harness, Asks::Project { folder: "/benches/zz_other_bench".to_owned() }));
    more("the question of consent on a folder", |harness| {
        let folder = PathBuf::from("/benches/zz_results_of_the_first_supply");
        let reaches = Reaches::Path { path: folder.join("zz_measures_of_the_night.csv"), folder };
        let project = Some(PathBuf::from("/benches/zz_bench"));
        let question = Asked { id: 1, run: "r1".to_owned(), client: "claude".to_owned(), project, reaches, seconds_left: 58 };
        harness.state_mut().ide.set_consent_questions(vec![question]);
    });
    more("the question of consent on a file", |harness| {
        let path = PathBuf::from("/benches/zz_results_of_the_first_supply/.zz_measures_of_the_night.csv");
        let reaches = Reaches::Path { path: path.clone(), folder: path };
        let project = Some(PathBuf::from("/benches/zz_bench"));
        let question = Asked { id: 1, run: "r1".to_owned(), client: "claude".to_owned(), project, reaches, seconds_left: 58 };
        harness.state_mut().ide.set_consent_questions(vec![question]);
    });
    more("Settings, of the project", |harness| {
        harness.get_by_label("Settings…").click();
        steps(harness, 4);
        let dialog = look(harness).dialog.expect("the dialog");
        let tab = harness.query_all_by_label("Project").map(|node| node.rect()).find(|rect| dialog.contains_rect(*rect)).expect("its tab");
        click_at(harness, tab.center(), Modifiers::NONE);
    });
    more("the question of Reset all", |harness| {
        // With each line that it can say.
        for (key, value) in [
            ("appearance.library_colors", json!({ "core": "#2563EB" })),
            ("ai.policies", json!({ "claude": { "/benches/zz_bench": "edits" } })),
            ("ai.enabled", json!(false)),
        ] {
            let set = json!({ "key": key, "value": value });
            harness.state().host.session.borrow_mut().execute("settings.set", &set).unwrap();
        }
        steps(harness, 2);
        harness.get_by_label("Settings…").click();
        steps(harness, 4);
        harness.get_by_label("Reset all…").click();
    });
    more("Settings, moved to a corner", |harness| {
        harness.get_by_label("Settings…").click();
        steps(harness, 4);
        let dialog = look(harness).dialog.expect("the dialog");
        // The line of its title.
        let from = dialog.min + vec2(200.0, 20.0);
        harness.drag_at(from);
        steps(harness, 2);
        harness.hover_at(from - vec2(3000.0, 3000.0));
        steps(harness, 2);
        harness.drop_at(from - vec2(3000.0, 3000.0));
        steps(harness, 2);
        let moved = look(harness);
        assert!(moved.dialog.expect("the dialog").min.to_vec2().length() < 1.5, "in the corner");
        assert!(moved.controls.iter().any(|control| control.name.contains("Close (Esc)")), "the cross is looked at");
    });
    more("Connect an AI agent, done", |harness| {
        harness.state_mut().ide.set_connects_agents(true);
        harness.state_mut().ide.ask("ide.connect_agent");
        steps(harness, 2);
        harness.state_mut().ide.connected_clients(vec![Said::message("Claude Code: connected, in its settings of the user".to_owned())]);
    });
    more("the update dialog, a newer version", |harness| newer(harness, &[]));
    more("the update dialog, to confirm", |harness| newer(harness, &["Install now"]));
    more("the update dialog, installing", |harness| newer(harness, &["Install now", "Install and close LabCraft"]));
    more("the update dialog, stopped", |harness| {
        newer(harness, &["Install now", "Install and close LabCraft"]);
        harness.state_mut().ide.update_failed(kit_i18n::says!("the installer is not the one that the release names"));
    });
    all
}

/// The dialogs that the code shows, by file: [`dialogs`] opens each of them.
const MODALS: [(&str, usize); 12] = [
    ("add_library.rs", 1),
    // The question of an agent, and that of consent.
    ("agents.rs", 2),
    ("card.rs", 1),
    ("connect.rs", 1),
    ("export.rs", 1),
    ("linking.rs", 1),
    ("moving.rs", 1),
    ("palette.rs", 1),
    // The form, and what holds the keys while it takes a picture, where nothing shows.
    ("report.rs", 2),
    // The dialog, and the question of `Reset all…`.
    ("settings_dialog.rs", 2),
    // What holds the window of the project while `Settings` is in its own, where nothing shows.
    ("settings_window.rs", 1),
    ("updates.rs", 1),
];

/// A new dialog is not in [`dialogs`] by itself: this fails until it is there. The panels and the views come from the code.
#[test]
fn every_dialog_of_the_code_is_tried() {
    let mut found = BTreeMap::new();
    let mut folders = ["src", "../../kit/kit-shell/src"].map(|folder| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(folder)).to_vec();
    while let Some(folder) = folders.pop() {
        for file in std::fs::read_dir(folder).unwrap() {
            let path = file.unwrap().path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else { continue };
            let count = text.split("#[cfg(test)]").next().unwrap_or_default().matches("Modal::new(").count();
            if count > 0 {
                found.insert(path.file_name().unwrap().to_string_lossy().into_owned(), count);
            }
        }
    }
    let known: BTreeMap<String, usize> = MODALS.into_iter().map(|(file, count)| (file.to_owned(), count)).collect();
    assert_eq!(found, known, "a dialog of the code is new or gone: open it in `dialogs`, then count it in `MODALS`");
    // Those opened are as many: a count alone does not try a dialog.
    let mut opened = BTreeSet::new();
    for (name, open) in dialogs() {
        let mut harness = window(vec2(1280.0, 720.0), 1.0, false, |_| {});
        open(&mut harness);
        steps(&mut harness, 6);
        opened.insert(harness.ctx.memory(egui::Memory::top_modal_layer).unwrap_or_else(|| panic!("{name}: open")).id.value());
    }
    assert_eq!(opened.len() + 2, MODALS.iter().map(|(_, count)| count).sum::<usize>(), "each but the two where nothing shows");
}

/// What does not fit and is known: what it is in, at which width, a part of what the test says of it, and the issue that will correct it. An entry that nothing
/// needs any more fails the test.
const EXCEPTIONS: &[(&str, u32, &str, u32)] = &[];

/// The large window, the smallest one, and the column of the mode where every function has its window (ide.md 2 and 9), which only
/// the app of the desktop has.
const WIDTHS: &[f32] = if cfg!(feature = "native-windows") { &[1280.0, 640.0, 280.0] } else { &[1280.0, 640.0] };

/// The words of today, those of a translation longer than any, and the French, each with how much wider it is drawn.
const WORDS: [(&str, f32); 3] = [("en", 1.0), ("en", 1.3), ("fr", 1.0)];

/// What a thread found: what does not fit, and how wide each dialog is, by its name, its window and its words.
#[derive(Default)]
struct Found {
    defects: BTreeSet<String>,
    dialogs: BTreeMap<(String, String), f32>,
}

/// Opens everything in a window of this width, at its height, then in a tall one, which shows what a scroll hides in the first.
fn tried(width: f32, (language, by): (&str, f32)) -> Found {
    let column = width < 640.0;
    let mut found = Found::default();
    let mut surfaces: Vec<_> = panels(column).into_iter().map(|surface| (surface, false)).collect();
    if !column {
        surfaces.extend(views().into_iter().map(|surface| (surface, false)));
        surfaces.extend(dialogs().into_iter().map(|surface| (surface, true)));
    }
    for ((name, open), is_dialog) in surfaces {
        for height in [if width > 640.0 { 720.0 } else { 400.0 }, 3000.0] {
            let mut harness = window(vec2(width, height), by, column, |_| {});
            open(&mut harness);
            steps(&mut harness, 6);
            // What opens a surface names it in English; what is open then follows the language.
            kit_i18n::set_language(kit_i18n::from_code(language).unwrap());
            steps(&mut harness, 4);
            let dialog = look(&harness).dialog;
            assert_eq!(dialog.is_some(), is_dialog, "{name}: open");
            let size = format!("{width} x {height}");
            if let Some(dialog) = dialog {
                found.dialogs.insert((name.clone(), size.clone()), dialog.width());
            }
            let words = if by > 1.0 { ", words 30% longer".to_owned() } else { format!(", {language}") };
            found.defects.extend(defects(&mut harness).into_iter().map(|defect| format!("{name}, {size}{words}: {defect}")));
            shot(&mut harness, &format!("w-{}-{width}-{height}-{language}-{by}", name.replace([' ', ','], "_")));
            kit_i18n::set_language(kit_i18n::Lang::EN);
        }
    }
    found
}

#[test]
fn everything_fits_at_every_width() {
    let (mut found, mut dialogs) = (BTreeSet::new(), BTreeMap::<_, Vec<f32>>::new());
    std::thread::scope(|scope| {
        let threads: Vec<_> = WIDTHS.iter().flat_map(|width| WORDS.map(|words| scope.spawn(move || tried(*width, words)))).collect();
        for thread in threads {
            let tried = thread.join().unwrap();
            found.extend(tried.defects);
            for (dialog, width) in tried.dialogs {
                dialogs.entry(dialog).or_default().push(width);
            }
        }
    });
    // A dialog has the width that it was given, whatever its words; the card alone has that of its words.
    for ((name, size), widths) in dialogs {
        let [today, others @ ..] = widths.as_slice() else { continue };
        for (width, (language, by)) in others.iter().zip(&WORDS[1..]) {
            if name != "the card About" && width - today > 1.5 {
                found.insert(format!("{name}, {size}, {language}, words {by} times as wide: a line pushes its dialog {:.0} wider", width - today));
            }
        }
    }
    let is = |defect: &String, (shown, width, said, _): &(&str, u32, &str, u32)| {
        defect.starts_with(shown) && defect.contains(&format!(", {width} x ")) && defect.contains(said)
    };
    let unused: Vec<_> = EXCEPTIONS.iter().filter(|known| !found.iter().any(|defect| is(defect, known))).collect();
    let new: Vec<_> = found.iter().filter(|defect| !EXCEPTIONS.iter().any(|known| is(defect, known))).cloned().collect();
    assert!(new.is_empty(), "{} do not fit:\n{}", new.len(), new.join("\n"));
    assert!(unused.is_empty(), "corrected: take them out of `EXCEPTIONS`: {unused:?}");
}

/// The dialog of [`the_defects_made_on_purpose_are_said`], 200 wide: a label too long for it, a button that goes out of it, two on each
/// other in part, two in the same place, and a label out of the window.
fn made_on_purpose(ctx: &egui::Context) {
    egui::Modal::new(egui::Id::unique("widths-on-purpose")).show(ctx, |ui| {
        ui.set_width(200.0);
        ui.add(egui::Label::new("A question that is much too long for the room it has").truncate());
        ui.allocate_space(vec2(200.0, 100.0));
        let (left, top) = (ui.min_rect().left(), ui.min_rect().top() + 40.0);
        // Out of the layout, which would make the dialog as wide as they need.
        let mut free = ui.new_child(egui::UiBuilder::new().max_rect(ui.max_rect()));
        for (name, x, y) in [("Export", 180.0, 0.0), ("Cancel", 0.0, 40.0), ("Refuse", 30.0, 40.0), ("Yes", 100.0, 40.0), ("Not", 100.0, 40.0)] {
            free.put(Rect::from_min_size(pos2(left + x, top + y), vec2(60.0, 24.0)), egui::Button::new(name));
        }
        free.put(Rect::from_min_size(pos2(700.0, 200.0), vec2(60.0, 24.0)), egui::Label::new("Lost"));
    });
}

#[test]
fn the_defects_made_on_purpose_are_said() {
    let mut harness = window(vec2(640.0, 400.0), 1.0, false, made_on_purpose);
    let found = defects(&mut harness);
    println!("{}", found.join("\n"));
    // The dialog has a margin of 6 and a line of 1 around its room: `Export` ends 40 after the room, 33 after the line.
    for said in [
        "the text `A question that is much too long for the room it has` is cut with `…`",
        "the Button `Export` goes 33 past the right edge of its dialog",
        "the Button `Refuse` is over the Button `Cancel`, by 30 x 24",
        "the Button `Not` is over the Button `Yes`, by 60 x 24",
        // From 700 to 760 at most, in a window of 640: as wide as its word, in the middle.
        "the Label `Lost` goes",
    ] {
        assert!(found.iter().any(|defect| defect.starts_with(said)), "not said: {said}\n{}", found.join("\n"));
    }
}
