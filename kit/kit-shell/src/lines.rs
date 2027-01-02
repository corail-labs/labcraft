//! A line of a list or of a tree, lit over the whole width of its panel (ide.md 4): its chevron, its icon, its name and what
//! is around it; and what the arrows do from one. The host keeps the lines, says which are open, and draws those that
//! show ([`room`]).
//!
//! The look of a line and [`step`] are adapted from the tree of `CodeCraft` (`crates/codecraft/src/tree.rs`), copyright (c)
//! 2026 `DexWasTaken`, MIT: `kit/kit-shell/LICENSE-CodeCraft.txt`.

use std::ops::Range;
use std::sync::Arc;

use egui::accesskit::Action;
use egui::{EventFilter, Id, Key, Modifiers, Rect, Response, Role, Sense, Stroke, Vec2};

use crate::icon::{self, Icon};
use crate::theme::Tokens;

/// The height of a line; there is no space between two lines.
pub const HEIGHT: f32 = 24.0;
/// The corners of a line, and of a field in its place: less round than a button, which is neither so low nor so wide.
pub const RADIUS: u8 = 3;
/// How far a line is from the one that holds it.
const INDENT: f32 = 16.0;
/// Before the chevron of a line that nothing holds, and after the end of the text.
const MARGIN: f32 = 6.0;
/// The room of the chevron, and that of the icon.
const CHEVRON: f32 = 16.0;
const ICON: f32 = 20.0;

/// The colour of the text of a line and of its icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Plain,
    /// The text plain, the icon weak: a folder.
    Holder,
    /// All of it weak.
    Weak,
    /// In the colour of a warning.
    Warn,
    /// In that of an error: what the line names is not there.
    Error,
    /// The text plain, the icon in the colour of an error, or of a warning.
    ErrorIcon,
    WarningIcon,
}

/// What a line shows.
#[derive(Clone, Copy, Debug)]
pub struct Line<'a> {
    /// How many lines hold it.
    pub depth: usize,
    pub icon: Icon,
    /// Before the name, weak and in the font of code: in a list whose codes are as long as each other, the names start at one
    /// place.
    pub code: Option<&'a str>,
    /// Cut with "…" where the room ends.
    pub name: &'a str,
    /// What a search found in the name: where it starts and how long it is, in code points. It is marked, and shows whatever the room.
    pub found: Option<(usize, usize)>,
    /// After the name, never cut.
    pub note: Option<&'a str>,
    /// A weak icon after the name, and what it means, for the readers of the screen.
    pub badge: Option<(Icon, &'a str)>,
    /// Weak, after them, and cut before the name is.
    pub aside: Option<&'a str>,
    pub tone: Tone,
    pub strong: bool,
    /// Whether it is open, for a line that holds others.
    pub open: Option<bool>,
    /// It is what the window shows.
    pub shown: bool,
    /// A weak icon at the end of the line, and what it means, for the readers of the screen.
    pub mark: Option<(Icon, &'a str)>,
    /// A short weak text at the end of the line, never cut: a count, or the number of a line.
    pub tail: Option<&'a str>,
    /// What a reader of the screen says of it, for a line whose texts do not say it all.
    pub says: Option<&'a str>,
}

impl<'a> Line<'a> {
    /// A plain line that nothing holds.
    pub const fn new(icon: Icon, name: &'a str) -> Line<'a> {
        Line {
            depth: 0,
            icon,
            code: None,
            name,
            found: None,
            note: None,
            badge: None,
            aside: None,
            tone: Tone::Plain,
            strong: false,
            open: None,
            shown: false,
            mark: None,
            tail: None,
            says: None,
        }
    }
}

/// Where a line is in its tree, for [`step`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub depth: usize,
    pub open: Option<bool>,
    /// The keys stop on it: not on a title.
    pub stop: bool,
}

/// What a key does from a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// The keyboard goes to this line.
    Go(usize),
    /// The line it is on opens, or closes.
    Turn,
}

/// The keys of a list, and of a text field: they go to its lines or to its cursor, and not to egui, which would look for a
/// widget in that direction.
const KEYS: EventFilter = EventFilter { tab: false, horizontal_arrows: true, vertical_arrows: true, escape: false };

/// What `key` does from the line `at` of `lines`, `page` lines showing at once.
pub fn step(lines: &[Place], at: usize, key: Key, page: usize) -> Option<Step> {
    let here = lines.get(at)?;
    let stops = |range: Range<usize>| range.filter(|&line| lines.get(line).is_some_and(|line| line.stop));
    let after = || stops(at + 1..lines.len());
    let before = || stops(0..at);
    let page = page.max(1);
    let to = match key {
        Key::ArrowDown => after().next(),
        Key::ArrowUp => before().next_back(),
        // The farthest line of a page, or the last one.
        Key::PageDown => after().take(page).last(),
        Key::PageUp => before().rev().take(page).last(),
        Key::Home => before().next(),
        Key::End => after().next_back(),
        Key::ArrowRight if here.open == Some(false) => return Some(Step::Turn),
        // Into what it holds, never to the line after it.
        Key::ArrowRight if here.open == Some(true) => {
            after().next().filter(|&line| lines.get(at + 1..=line).is_some_and(|held| held.iter().all(|line| line.depth > here.depth)))
        }
        Key::ArrowLeft if here.open == Some(true) => return Some(Step::Turn),
        Key::ArrowLeft => before().rev().find(|&line| lines.get(line).is_some_and(|line| line.depth < here.depth && line.open.is_some())),
        _ => None,
    };
    to.map(Step::Go)
}

/// Takes the first key pressed in this frame among those of [`step`] and `also`, with its modifiers and whether it repeats, held. In a
/// slow frame there are several: each acts on the line that the one before it left.
pub fn next_key(ui: &egui::Ui, also: &[Key]) -> Option<(Key, Modifiers, bool)> {
    const ALL: [Key; 8] = [Key::ArrowDown, Key::ArrowUp, Key::ArrowRight, Key::ArrowLeft, Key::Home, Key::End, Key::PageDown, Key::PageUp];
    ui.input_mut(|input| {
        let of = |event: &egui::Event| match event {
            egui::Event::Key { key, pressed: true, repeat, modifiers, .. }
                if (ALL.contains(key) || also.contains(key)) && modifiers.matches_logically(Modifiers::NONE) =>
            {
                Some((*key, *modifiers, *repeat))
            }
            _ => None,
        };
        let (at, found) = input.events.iter().enumerate().find_map(|(at, event)| Some((at, of(event)?)))?;
        input.events.remove(at);
        Some(found)
    })
}

/// Gives the keyboard to `id`, a line or a text field, with its arrows from the next frame on.
pub fn focus(ui: &egui::Ui, id: Id) {
    ui.memory_mut(|memory| memory.request_focus_with_filter(id, KEYS));
}

/// Takes the room of `count` lines in `ui`: that room, and the lines of it that show. The others need not be drawn.
pub fn room(ui: &mut egui::Ui, count: usize) -> (Rect, Range<usize>) {
    let (_, room) = ui.allocate_space(Vec2::new(ui.available_width(), count as f32 * HEIGHT));
    let seen = room.intersect(ui.clip_rect());
    if !seen.is_positive() {
        return (room, 0..0);
    }
    let first = ((seen.top() - room.top()) / HEIGHT).floor().max(0.0) as usize;
    let last = ((seen.bottom() - room.top()) / HEIGHT).ceil().max(0.0) as usize;
    (room, first.min(count)..last.min(count))
}

/// Where the line `nth` of `room` is.
pub fn place(room: Rect, nth: usize) -> Rect {
    Rect::from_min_size(egui::pos2(room.left(), room.top() + nth as f32 * HEIGHT), Vec2::new(room.width(), HEIGHT))
}

/// Where the icon of a line held by `depth` others starts, for a field in the place of a line.
pub fn indent(depth: usize) -> f32 {
    MARGIN + depth as f32 * INDENT + CHEVRON
}

/// Draws `line` over the whole of `rect` as a title, which takes neither a click nor the keyboard.
pub fn title(ui: &mut egui::Ui, rect: Rect, line: &Line<'_>) -> Response {
    let response = ui.interact(rect, ui.next_auto_id(), Sense::hover());
    ui.skip_ahead_auto_ids(1);
    paint(ui, rect, line, false, false);
    response.widget_info(|| egui::WidgetInfo::labeled(Role::Label, true, line.name));
    response
}

/// Draws `line` over the whole of `rect`, as the widget `id`. A click anywhere on it is a click on it, and Space clicks the
/// one that has the keyboard. A line that has the keyboard out of the room that shows is still to be shown, or it loses it.
pub fn show(ui: &mut egui::Ui, id: Id, rect: Rect, line: &Line<'_>) -> Response {
    let mut response = ui.interact(rect, id, Sense::click());
    if response.has_focus() {
        ui.memory_mut(|memory| memory.set_focus_lock_filter(id, KEYS));
    }
    if ui.is_rect_visible(rect) {
        paint(ui, rect, line, response.hovered() || response.context_menu_opened(), response.has_focus());
    }
    response.widget_info(|| {
        let texts = || [line.note, line.aside, line.tail].into_iter().flatten().fold(line.name.to_owned(), |name, more| format!("{name}  {more}"));
        egui::WidgetInfo::labeled(Role::TreeItem, true, line.says.map_or_else(texts, str::to_owned))
    });
    ui.ctx().accesskit_node_builder(id, |node| {
        node.set_level(line.depth + 1);
        node.set_selected(line.shown);
        let means: Vec<&str> = [line.badge, line.mark].into_iter().flatten().map(|(_, means)| means).collect();
        if !means.is_empty() {
            node.set_description(means.join(". "));
        }
        if let Some(open) = line.open {
            node.set_expanded(open);
            node.add_action(if open { Action::Collapse } else { Action::Expand });
        }
    });
    // What a reader of the screen asks of a folder is a click on it.
    let asked = line.open.map(|open| if open { Action::Collapse } else { Action::Expand });
    if asked.is_some_and(|action| ui.input(|input| input.has_accesskit_action_request(id, action))) {
        response.flags |= egui::response::Flags::FAKE_PRIMARY_CLICKED;
    }
    response
}

/// The mark of what opens: down when it is `open`, else to the right.
pub(crate) fn chevron(painter: &egui::Painter, centre: egui::Pos2, open: bool, colour: egui::Color32) {
    let points = if open { [(-3.5, -1.75), (0.0, 1.75), (3.5, -1.75)] } else { [(-1.75, -3.5), (1.75, 0.0), (-1.75, 3.5)] };
    painter.line(points.into_iter().map(|(x, y)| centre + Vec2::new(x, y)).collect(), Stroke::new(1.25, colour));
}

/// What is behind a line: that of the one `shown`, or of the one `lit` under the pointer, and the ring of the one that has the
/// `keyboard`.
pub(crate) fn ground(painter: &egui::Painter, rect: Rect, (shown, lit, keyboard): (bool, bool, bool), tokens: &Tokens) {
    let radius = f32::from(RADIUS);
    if shown {
        painter.rect_filled(rect, radius, tokens.accent_soft);
    } else if lit {
        painter.rect_filled(rect, radius, tokens.hover);
    }
    if keyboard {
        painter.rect_stroke(rect, radius, Stroke::new(1.0, tokens.accent), egui::StrokeKind::Inside);
    }
}

fn paint(ui: &egui::Ui, rect: Rect, line: &Line<'_>, lit: bool, keyboard: bool) {
    let tokens = Tokens::of(ui.ctx());
    let painter = ui.painter();
    ground(painter, rect, (line.shown, lit, keyboard), &tokens);
    let (ink, icon_ink) = match line.tone {
        Tone::Plain => (tokens.text, tokens.text),
        Tone::Holder => (tokens.text, tokens.text_weak),
        Tone::Weak => (tokens.text_weak, tokens.text_weak),
        Tone::Warn => (tokens.warn, tokens.warn),
        Tone::Error => (tokens.danger, tokens.danger),
        Tone::ErrorIcon => (tokens.text, tokens.danger),
        Tone::WarningIcon => (tokens.text, tokens.warn),
    };
    let y = rect.center().y;
    let left = rect.left() + indent(line.depth) - CHEVRON;
    if let Some(open) = line.open {
        chevron(painter, egui::pos2(left + CHEVRON / 2.0 - 1.0, y), open, tokens.text_weak);
    }
    let left = left + CHEVRON;
    icon::paint(ui, Rect::from_center_size(egui::pos2(left + 7.0, y), Vec2::splat(14.0)), line.icon, icon_ink);
    let mut left = left + ICON;
    if let Some(code) = line.code {
        let code = egui::WidgetText::from(egui::RichText::new(code).color(tokens.text_weak).monospace());
        let code = code.into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Monospace);
        let width = code.size().x;
        painter.galley(egui::pos2(left, y - code.size().y / 2.0), code, tokens.text_weak);
        left += width + MARGIN;
    }
    let layout = |text: &str, ink: egui::Color32, width: f32| {
        let mut rich = egui::RichText::new(text).color(ink);
        if line.strong {
            rich = rich.strong();
        }
        egui::WidgetText::from(rich).into_galley(ui, Some(egui::TextWrapMode::Truncate), width, egui::TextStyle::Button)
    };
    let mut end = rect.right() - MARGIN;
    if let Some((mark, _)) = line.mark {
        icon::paint(ui, Rect::from_center_size(egui::pos2(end - 7.0, y), Vec2::splat(14.0)), mark, tokens.text_weak);
        end -= ICON;
    }
    if let Some(tail) = line.tail {
        let tail = egui::WidgetText::from(egui::RichText::new(tail).small().color(tokens.text_weak));
        let tail = tail.into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Small);
        end -= tail.size().x;
        painter.galley(egui::pos2(end, y - tail.size().y / 2.0), tail, tokens.text_weak);
        end -= MARGIN;
    }
    let note = line.note.map(|note| layout(note, ink, f32::INFINITY));
    let kept = note.as_ref().map_or(0.0, |note| note.size().x + MARGIN) + line.badge.map_or(0.0, |_| ICON);
    let room = (end - left - kept).max(0.0);
    let name =
        line.found.map_or_else(|| layout(line.name, ink, room), |found| marked(ui, line.name, found, (ink, tokens.found, tokens.on_found), room));
    let mut after = left + name.size().x + MARGIN;
    painter.galley(egui::pos2(left, y - name.size().y / 2.0), name, ink);
    if let Some((badge, _)) = line.badge {
        icon::paint(ui, Rect::from_center_size(egui::pos2(after + 7.0, y), Vec2::splat(13.0)), badge, tokens.text_weak);
        after += ICON;
    }
    if let Some(note) = note {
        let width = note.size().x;
        painter.galley(egui::pos2(after, y - note.size().y / 2.0), note, ink);
        after += width + MARGIN;
    }
    // Not a lone "…" once the name took the room.
    if let Some(aside) = line.aside.filter(|_| end - after > ICON) {
        let aside = layout(aside, tokens.text_weak, end - after);
        painter.galley(egui::pos2(after, y - aside.size().y / 2.0), aside, tokens.text_weak);
    }
}

/// `text` in `room`, with what was `found` in it on `ground`: when the room ends before it does, the start of the text gives way.
fn marked(ui: &egui::Ui, text: &str, found: (usize, usize), inks: (egui::Color32, egui::Color32, egui::Color32), room: f32) -> Arc<egui::Galley> {
    use egui::text::{LayoutJob, TextFormat, TextWrapping};
    const CUT: char = '\u{2026}';
    let (ink, ground, on_ground) = inks;
    let font = egui::TextStyle::Button.resolve(ui.style());
    let (start, end) = (found.0, found.0 + found.1);
    let whole = ui.painter().layout_no_wrap(text.to_owned(), font.clone(), ink);
    let glyphs = whole.rows.first().map(|row| row.glyphs.as_slice()).unwrap_or_default();
    let left_of = |at: usize| glyphs.get(at).map_or(whole.size().x, |glyph| glyph.pos.x);
    // The cut in front, and the one that can follow.
    let cuts = 2.0 * ui.painter().layout_no_wrap(CUT.to_string(), font.clone(), ink).size().x;
    let skipped = if left_of(end) + cuts <= room { 0 } else { (0..start).find(|at| left_of(end) - left_of(*at) + cuts <= room).unwrap_or(start) };
    let mut job = LayoutJob { wrap: TextWrapping::truncate_at_width(room), ..LayoutJob::default() };
    let plain = TextFormat::simple(font, ink);
    let part = |from: usize, to: usize| text.chars().skip(from).take(to.saturating_sub(from)).collect::<String>();
    if skipped > 0 {
        job.append(CUT.encode_utf8(&mut [0; 4]), 0.0, plain.clone());
    }
    job.append(&part(skipped, start), 0.0, plain.clone());
    job.append(&part(start, end), 0.0, TextFormat { color: on_ground, background: ground, ..plain.clone() });
    job.append(&part(end, usize::MAX), 0.0, plain);
    ui.painter().layout_job(job)
}

#[cfg(test)]
mod tests {
    use egui::accesskit::Role as NodeRole;
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT as _, Queryable as _};

    use super::*;

    const fn at(depth: usize, open: Option<bool>) -> Place {
        Place { depth, open, stop: true }
    }

    /// A root that holds a line, an open folder of a title and a line, and a closed folder; then another root, closed.
    const TREE: [Place; 7] = [
        at(0, Some(true)),
        at(1, None),
        at(1, Some(true)),
        Place { depth: 2, open: None, stop: false },
        at(3, None),
        at(1, Some(false)),
        at(0, Some(false)),
    ];

    #[test]
    fn the_keys_go_from_line_to_line() {
        let step = |at, key| step(&TREE, at, key, 2);
        for (from, key, expected) in [
            (0, Key::ArrowDown, Some(Step::Go(1))),
            (1, Key::ArrowUp, Some(Step::Go(0))),
            (0, Key::ArrowUp, None),
            (6, Key::ArrowDown, None),
            // A title is not stopped on.
            (2, Key::ArrowDown, Some(Step::Go(4))),
            (4, Key::ArrowUp, Some(Step::Go(2))),
            (4, Key::Home, Some(Step::Go(0))),
            (1, Key::End, Some(Step::Go(6))),
            // Two lines at a time here, or as many as there are.
            (0, Key::PageDown, Some(Step::Go(2))),
            (5, Key::PageDown, Some(Step::Go(6))),
            (6, Key::PageUp, Some(Step::Go(4))),
            (5, Key::ArrowRight, Some(Step::Turn)),
            (2, Key::ArrowRight, Some(Step::Go(4))),
            (1, Key::ArrowRight, None),
            (2, Key::ArrowLeft, Some(Step::Turn)),
            // To the folder that holds it, over the title.
            (4, Key::ArrowLeft, Some(Step::Go(2))),
            (5, Key::ArrowLeft, Some(Step::Go(0))),
            (6, Key::ArrowLeft, None),
            (1, Key::Enter, None),
            (7, Key::Home, None),
        ] {
            assert_eq!(step(from, key), expected, "{key:?} from {from}");
        }
    }

    /// An open folder that holds nothing: Right does not go to the line after it.
    #[test]
    fn right_stays_on_an_empty_folder() {
        assert_eq!(step(&[at(0, Some(true)), at(0, None)], 0, Key::ArrowRight, 9), None);
    }

    fn line(name: &str) -> Line<'_> {
        Line::new(Icon::Folder, name)
    }

    /// A thousand lines in a panel of 240 points: the ten or eleven that show are drawn, one under the other with no space, over
    /// the whole width, and a click at the right end of one is a click on it.
    #[test]
    fn the_lines_that_show_are_drawn_and_take_a_click_over_the_whole_width() {
        let mut harness = Harness::builder().with_size(Vec2::new(300.0, 240.0)).allow_missing_glyphs().build_ui_state(
            |ui, clicked: &mut Vec<usize>| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let (room, seen) = room(ui, 1000);
                    assert!(seen.len() <= 11, "{seen:?}");
                    for nth in seen {
                        if show(ui, Id::unique(nth), place(room, nth), &line(&format!("line {nth}"))).clicked() {
                            clicked.push(nth);
                        }
                    }
                });
            },
            Vec::new(),
        );
        harness.run();
        let (first, third) = (harness.get_by_label("line 0").rect(), harness.get_by_label("line 2").rect());
        assert_eq!((first.height(), third.top() - first.top()), (24.0, 48.0));
        assert!(first.width() > 280.0, "{first:?}");
        assert!(harness.query_by_label("line 20").is_none());
        let end = third.right_center() - Vec2::new(12.0, 0.0);
        harness.hover_at(end);
        for pressed in [true, false] {
            harness.event(egui::Event::PointerButton { pos: end, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
        }
        harness.run();
        assert_eq!(harness.state(), &[2]);
    }

    /// What a search found shows whatever the room: far in a long text, its start gives way; near its start, the end does.
    #[test]
    fn what_was_found_shows_in_a_long_text() {
        let long = "a message that is much longer than the line has room for, and that would take several rows";
        // `several`, then `message`: where they start is counted by hand.
        for (found, word, cut_in_front) in [((78, 7), "several", true), ((2, 7), "message", false)] {
            let mut harness = Harness::builder().with_size(Vec2::new(200.0, 40.0)).allow_missing_glyphs().build_ui(|ui| {
                let (room, _) = room(ui, 1);
                show(ui, Id::unique("line"), place(room, 0), &Line { found: Some(found), ..Line::new(Icon::Problems, long) });
            });
            harness.run();
            let drawn: Vec<String> = harness
                .output()
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::Shape::Text(text) => {
                        assert!(text.pos.x + text.galley.size().x <= 200.0);
                        Some(text.galley.rows.iter().flat_map(|row| row.glyphs.iter().map(|glyph| glyph.chr)).collect())
                    }
                    _ => None,
                })
                .collect();
            let name = drawn.iter().find(|text| text.contains(word)).unwrap_or_else(|| panic!("{drawn:?}"));
            assert_eq!((name.starts_with('\u{2026}'), name.ends_with('\u{2026}')), (cut_in_front, true), "{name}");
        }
    }

    /// A code and a long text in a narrow list: the text and what is after it are each on one row and inside the line, the end whole,
    /// and the texts of two lines start at one place.
    #[test]
    fn a_long_text_is_cut_before_the_end_of_its_line() {
        let long = "a message that is much longer than the line has room for, and that would take several rows";
        let mut harness = Harness::builder().with_size(Vec2::new(320.0, 80.0)).allow_missing_glyphs().build_ui(|ui| {
            let (room, _) = room(ui, 2);
            for (nth, name) in [long, "short"].into_iter().enumerate() {
                let line = Line { code: Some("LC2001"), aside: Some("folder"), tail: Some("12:34"), ..Line::new(Icon::Problems, name) };
                show(ui, Id::unique(nth), place(room, nth), &line);
            }
        });
        harness.run();
        let texts: Vec<(String, Rect, usize)> = harness
            .output()
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) => {
                    Some((text.galley.text().to_owned(), Rect::from_min_size(text.pos, text.galley.size()), text.galley.rows.len()))
                }
                _ => None,
            })
            // An image has no loader here: a sign stands for the icon.
            .filter(|(text, _, _)| !text.starts_with('⚠'))
            .collect();
        let names: Vec<&str> = texts.iter().map(|(text, _, _)| text.as_str()).collect();
        assert_eq!(names, ["LC2001", "12:34", long, "LC2001", "12:34", "short", "folder"]);
        let rects: Vec<Rect> = texts.iter().map(|(_, rect, _)| *rect).collect();
        let [_, place, cut, _, _, short, _] = rects[..] else { panic!("{rects:?}") };
        assert!(texts.iter().all(|(_, _, rows)| *rows == 1), "{texts:?}");
        assert!(cut.right() <= place.left() && place.right() <= 320.0, "{cut:?} {place:?}");
        assert_eq!(cut.left(), short.left());
    }

    /// A reader of the screen has the name of a line with its note, how deep it is and whether a folder is open, and opens it.
    #[test]
    fn a_reader_of_the_screen_knows_a_line() {
        let mut harness = Harness::builder().with_size(Vec2::new(120.0, 100.0)).allow_missing_glyphs().build_ui_state(
            |ui, open: &mut bool| {
                let (room, _) = room(ui, 2);
                let folder = Line { open: Some(*open), ..line("folder") };
                if show(ui, Id::unique("folder"), place(room, 0), &folder).clicked() {
                    *open = !*open;
                }
                let held = Line { depth: 1, note: Some("(2 errors)"), tail: Some("7"), shown: true, ..line("a_name_that_is_cut_by_the_edge") };
                show(ui, Id::unique("held"), place(room, 1), &held);
            },
            false,
        );
        harness.run();
        let said = |harness: &Harness<'_, bool>, name: &str| {
            let node = harness.get_by_label(name);
            let node = node.accesskit_node();
            (node.role(), node.data().level(), node.data().is_expanded())
        };
        assert_eq!(said(&harness, "folder"), (NodeRole::TreeItem, Some(1), Some(false)));
        assert_eq!(said(&harness, "a_name_that_is_cut_by_the_edge  (2 errors)  7"), (NodeRole::TreeItem, Some(2), None));
        harness.get_by_label("folder").click_accesskit();
        harness.run();
        assert_eq!(said(&harness, "folder").2, Some(true));
    }
}
