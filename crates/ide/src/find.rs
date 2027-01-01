//! `Find…` (ide.md 3): the field over the canvas, or over the view `Text`, that finds a text in the function shown. On the canvas it is
//! `project.search` on the file of the function, which gives the nodes and the terminals to mark; in the view `Text` the field itself is
//! searched, whatever was typed in it since it was written, compared the same way ([`labcraft_engine::places`]).

use std::ops::Range;

use egui::{Id, Key, Modifiers, RichText};
use kit_i18n::{Said, says, tf, tl, tn};
use kit_shell::icon::{self, Icon};
use kit_shell::theme::Tokens;
use labcraft_engine::view::Opened;
use serde_json::json;

use crate::host::{Host, Reply};
use crate::search::{self, MOST, Part, TYPING_SECONDS, Use};

/// The most places marked in a text *(proposed)*.
const MOST_PLACES: usize = 10_000;
/// The size of the field, and its distance from the corner of its view, in points *(proposed)*.
const SIZE: egui::Vec2 = egui::vec2(380.0, 32.0);
const MARGIN: f32 = 8.0;
/// The room that a text leaves it at its top: its first lines cannot scroll from under it.
pub(crate) const ROOM: f32 = SIZE.y + 1.5 * MARGIN;

/// A node or a terminal found, and the arm of it that says the text, as [`Use::select`] and [`Use::arm`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Stop {
    pub select: (Part, String),
    pub arm: Option<usize>,
}

/// What the field asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Asked {
    Close,
    Next,
    Previous,
}

/// The field, over one view of one tab.
pub(crate) struct Find {
    pub tab: Opened,
    pub file: String,
    /// Over the view `Text`, else over the canvas.
    pub in_text: bool,
    text: String,
    match_case: bool,
    whole_word: bool,
    takes_field: bool,
    /// When what is typed is to be looked for.
    due: Option<f64>,
    /// The first result is gone to once it is found: the text was typed, and not only searched again.
    goes: bool,
    /// Enter, pressed while the search made again after a change was still to come: it steps once that is there.
    then: Option<Asked>,
    reply: Option<Reply>,
    /// The check of the project that the canvas was searched at, or the revision of the text.
    of: Option<u64>,
    stops: Vec<Stop>,
    places: Vec<Range<usize>>,
    /// There are more.
    cut: bool,
    failure: Option<Said>,
    at: Option<usize>,
    /// Where it was drawn, on the screen.
    pub place: Option<egui::Rect>,
}

impl Find {
    /// The field over a view, with the keyboard: `before` if it is there already, else with the text and the options of `before`.
    pub fn open(before: Option<Find>, tab: Opened, file: String, in_text: bool) -> Find {
        match before {
            Some(before) if before.tab == tab && before.in_text == in_text && before.file == file => Find { takes_field: true, ..before },
            before => {
                let (text, match_case, whole_word) = before.map(|before| (before.text, before.match_case, before.whole_word)).unwrap_or_default();
                Find {
                    tab,
                    file,
                    in_text,
                    due: (!text.is_empty()).then_some(0.0),
                    text,
                    match_case,
                    whole_word,
                    takes_field: true,
                    goes: false,
                    then: None,
                    reply: None,
                    of: None,
                    stops: Vec::new(),
                    places: Vec::new(),
                    cut: false,
                    failure: None,
                    at: None,
                    place: None,
                }
            }
        }
    }

    /// Whether it finds a text on the canvas of `function`.
    pub fn is_over(&self, function: &str) -> bool {
        !self.in_text && !self.text.is_empty() && self.tab.function() == Some(function)
    }

    fn count(&self) -> usize {
        if self.in_text { self.places.len() } else { self.stops.len() }
    }

    fn clear(&mut self) {
        self.stops.clear();
        self.places.clear();
        (self.cut, self.failure, self.at) = (false, None, None);
    }

    /// Once a frame, over a canvas: the answer that came, then the search typed, one at a time; again after a check of the project. The
    /// node to go to, and whether something is still to come.
    pub fn follow(&mut self, host: &dyn Host, checks: u64, now: f64) -> (Option<Stop>, bool) {
        if self.in_text {
            return (None, false);
        }
        let mut to = None;
        if let Some(answer) = self.reply.as_ref().and_then(Reply::take) {
            self.reply = None;
            // With another one to be asked, it is no longer that of the field.
            if self.due.is_none() && !self.text.is_empty() {
                let was = self.at.and_then(|at| self.stops.get(at)).cloned();
                self.clear();
                match answer {
                    Ok(answer) => {
                        self.stops = stops_of(&answer);
                        // The canvas keeps the drawing of before: what it shows is not what the file says.
                        let unread = answer.get("unread").and_then(serde_json::Value::as_array).is_some_and(|unread| !unread.is_empty());
                        self.failure = unread.then(|| says!("{file} does not read", file = &self.file));
                        self.cut = ["truncated", "timed_out"].iter().any(|key| answer.get(key).and_then(serde_json::Value::as_bool) == Some(true));
                    }
                    Err(error) => self.failure = Some(Said::as_it_is(error.message)),
                }
                self.at = was.and_then(|was| self.stops.iter().position(|stop| stop.select == was.select));
                if std::mem::take(&mut self.goes) {
                    self.at = self.at.or((!self.stops.is_empty()).then_some(0));
                    to = self.at.and_then(|at| self.stops.get(at)).cloned();
                } else if let Some(asked) = self.then.take() {
                    self.step(asked == Asked::Next);
                    to = self.at.and_then(|at| self.stops.get(at)).cloned();
                }
            }
        }
        if self.of.is_some_and(|of| of != checks) && self.due.is_none() && !self.text.is_empty() {
            self.due = Some(now);
            // `@8` is the line 8 of what was searched: another node can be there now.
            let was = self.at.and_then(|at| self.stops.get(at)).cloned();
            self.stops.retain(|stop| !stop.select.1.starts_with('@'));
            self.at = was.and_then(|was| self.stops.iter().position(|stop| *stop == was));
        }
        if self.reply.is_none() && self.due.is_some_and(|due| now >= due) {
            self.due = None;
            self.of = Some(checks);
            let params = json!({ "text": self.text, "match_case": self.match_case, "whole_word": self.whole_word, "file": self.file, "limit": MOST });
            self.reply = Some(host.send("project.search", params));
        }
        (to, self.reply.is_some() || self.due.is_some())
    }

    /// Once a frame, over the view `Text` of `field`: what is typed, looked for in it as it is now; again after a change. The place to
    /// go to.
    pub fn follow_text(&mut self, field: &kit_text::Field, now: f64) -> Option<Range<usize>> {
        if self.text.is_empty() || self.due.is_some_and(|due| now < due) || (self.due.is_none() && self.of == Some(field.revision())) {
            return None;
        }
        (self.due, self.of) = (None, Some(field.revision()));
        self.clear();
        self.places = labcraft_engine::places(&field.text(), &self.text, self.match_case, self.whole_word, MOST_PLACES);
        self.cut = self.places.len() >= MOST_PLACES;
        if !std::mem::take(&mut self.goes) {
            let selected = field.selection().range();
            self.at = self.places.iter().position(|place| *place == selected);
            return None;
        }
        // The first from where the selection starts, so that one more letter stays where the last one went.
        let from = field.selection().range().start;
        self.at = (self.places.iter().position(|place| place.start >= from)).or((!self.places.is_empty()).then_some(0));
        self.at.and_then(|at| self.places.get(at)).cloned()
    }

    /// To the next result or to the one before, round again after the last. From none, the first, or the last.
    fn step(&mut self, forward: bool) {
        let count = self.count();
        self.at = match self.at {
            _ if count == 0 => None,
            None => Some(if forward { 0 } else { count - 1 }),
            Some(at) if forward => Some((at + 1) % count),
            Some(at) => Some((at + count - 1) % count),
        };
    }

    /// Whether what was typed is still to be looked for: it is then looked for at once, and its first result gone to.
    fn hurries(&mut self) -> bool {
        if self.goes && self.due.is_some() {
            self.due = Some(0.0);
        }
        self.goes && (self.due.is_some() || self.reply.is_some())
    }

    /// The node that Enter goes to, or none while the search is still to come.
    pub fn go(&mut self, asked: Asked) -> Option<Stop> {
        if self.hurries() {
            return None;
        }
        if self.due.is_some() || self.reply.is_some() {
            self.then = Some(asked);
            return None;
        }
        self.step(asked == Asked::Next);
        self.stops.get(self.at?).cloned()
    }

    /// The place of the text that Enter goes to: the next one from `cursor`, or the one before it, round again. What was just typed is
    /// looked for first.
    pub fn go_in_text(&mut self, asked: Asked, cursor: usize) -> Option<Range<usize>> {
        if self.hurries() {
            return None;
        }
        let after = self.places.partition_point(|place| place.start < cursor);
        let last = self.places.len().checked_sub(1)?;
        self.at = Some(match asked {
            Asked::Previous => after.checked_sub(1).unwrap_or(last),
            _ if after > last => 0,
            _ => after,
        });
        self.places.get(self.at?).cloned()
    }

    /// What is marked on the canvas.
    pub fn stops(&self) -> &[Stop] {
        &self.stops
    }

    /// What is marked in the text.
    pub fn places(&self) -> &[Range<usize>] {
        &self.places
    }

    /// Where the field says it is: `1 of 3`.
    fn says(&self) -> String {
        let count = self.count();
        match self.at {
            _ if self.failure.is_some() => tl!("Not searched").to_owned(),
            _ if self.text.is_empty() => String::new(),
            _ if count == 0 && (self.reply.is_some() || self.due.is_some()) => String::new(),
            _ if count == 0 => tl!("No result").to_owned(),
            Some(at) if self.cut => tf!("{at} of {count}+", at = at + 1, count),
            Some(at) => tf!("{at} of {count}", at = at + 1, count),
            None if self.cut => tn!(count, "{n}+ results", "{n}+ results"),
            None => tn!(count, "{n} result", "{n} results"),
        }
    }

    /// Draws the field at the top right of `area`, its view, over it. `under`: how far from the top.
    pub fn show(&mut self, ui: &mut egui::Ui, area: egui::Rect, under: f32, now: f64) -> Option<Asked> {
        let tokens = Tokens::of(ui.ctx());
        let width = SIZE.x.min(area.width() - 2.0 * MARGIN).max(0.0);
        let place = egui::Rect::from_min_size(egui::pos2(area.right() - MARGIN - width, area.top() + under + MARGIN), egui::vec2(width, SIZE.y));
        self.place = Some(place);
        let id = Id::unique("find-field");
        // The view under it takes no press there.
        ui.interact(place, id.with("ground"), egui::Sense::click_and_drag());
        let focused = ui.memory(|memory| memory.has_focus(id));
        let mut asked = None;
        if focused {
            for (modifiers, asks) in [(Modifiers::SHIFT, Asked::Previous), (Modifiers::NONE, Asked::Next)] {
                if ui.input_mut(|input| input.consume_key(modifiers, Key::Enter)) {
                    asked = Some(asks);
                }
            }
        }
        let radius = egui::CornerRadius::same(kit_shell::theme::RADIUS);
        let edge = if focused { tokens.accent } else { tokens.border };
        ui.painter().rect(place, radius, tokens.raised, egui::Stroke::new(1.0, edge), egui::StrokeKind::Inside);
        let inner = place.shrink2(egui::vec2(6.0, 3.0));
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        ui.scope_builder(egui::UiBuilder::new().max_rect(inner).layout(layout), |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            if icon::button(ui, Icon::Close, true, tl!("Close (Esc)")).clicked() {
                asked = Some(Asked::Close);
            }
            let some = self.count() > 0;
            for (icon, hover, asks) in
                [(Icon::Next, tl!("Next result (Enter)"), Asked::Next), (Icon::Previous, tl!("Previous result (Shift+Enter)"), Asked::Previous)]
            {
                if icon::button(ui, icon, some, hover).clicked() {
                    asked = Some(asks);
                }
            }
            let mut changed = false;
            for (icon, on, hover) in
                [(Icon::WholeWord, &mut self.whole_word, tl!("Whole word")), (Icon::MatchCase, &mut self.match_case, tl!("Match case"))]
            {
                if icon::toggle(ui, icon, *on, true, hover).clicked() {
                    *on = !*on;
                    changed = true;
                }
            }
            let said = ui.label(RichText::new(self.says()).small().color(tokens.text_weak));
            if let Some(why) = &self.failure {
                said.on_hover_text(why.to_string());
            }
            let before = self.text.clone();
            let field = search::line(ui, id, &mut self.text, tl!("Find"), std::mem::take(&mut self.takes_field));
            if field.lost_focus() && ui.input(|input| input.key_pressed(Key::Escape)) {
                asked = Some(Asked::Close);
            }
            // A click on a button of the field leaves it the keyboard.
            if changed || (asked.is_some() && !focused) {
                field.request_focus();
            }
            let typed = self.text != before;
            if typed || changed {
                self.due = Some(if typed { now + TYPING_SECONDS } else { now });
                (self.goes, self.then) = (true, None);
                if self.text.is_empty() {
                    (self.due, self.goes) = (None, false);
                    self.clear();
                }
            }
        });
        // Asked on each frame: another frame before that time takes the place of one asked once.
        if let Some(due) = self.due {
            ui.ctx().request_repaint_after_secs((due - now).max(0.0) as f32);
        }
        asked
    }
}

/// The nodes and the terminals of an answer, each once, in the order of the file; what draws nothing is left out.
fn stops_of(answer: &serde_json::Value) -> Vec<Stop> {
    let mut found: Vec<Use> = answer.get("results").and_then(serde_json::Value::as_array).into_iter().flatten().filter_map(Use::read).collect();
    found.sort_by_key(|found| found.line);
    let mut stops: Vec<Stop> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for found in found {
        if let Some(select) = found.select.filter(|(part, _)| *part != Part::Element)
            && seen.insert(select.clone())
        {
            stops.push(Stop { select, arm: found.arm });
        }
    }
    stops
}

#[cfg(test)]
mod tests {
    use super::*;

    fn over_text(text: &str) -> Find {
        let mut find = Find::open(None, Opened::Type("Step.lct".to_owned()), "Step.lct".to_owned(), true);
        find.text = text.to_owned();
        find.due = Some(0.0);
        find
    }

    /// One node that a name and a constant give is one stop; an element of the panel and the function itself are none.
    #[test]
    fn a_node_is_one_stop_and_what_draws_nothing_is_none() {
        let result = |line: u32, holder: &str, name: &str| json!({ "function": "f", "file": "f.lcf", "line": line, "kind": "name", "text": "volt", "match": [0, 4], holder: name });
        let answer = json!({ "results": [
            result(9, "node", "volt"),
            result(9, "node", "volt"),
            result(4, "terminal", "input volt"),
            result(12, "element", "volt"),
            { "function": "f", "file": "f.lcf", "line": 2, "kind": "documentation", "text": "volt", "match": [0, 4] },
        ] });
        let stops: Vec<(Part, String)> = stops_of(&answer).into_iter().map(|stop| stop.select).collect();
        assert_eq!(stops, [(Part::Terminal, "input volt".to_owned()), (Part::Node, "volt".to_owned())]);
    }

    /// `volt` starts at 0, 5 and 10.
    #[test]
    fn enter_goes_round_the_places_of_a_text_from_the_cursor() {
        let mut field = kit_text::Field::new("volt volt volt");
        let mut find = over_text("volt");
        assert_eq!(find.follow_text(&field, 1.0), None, "not typed: it stays where it is");
        assert_eq!(find.says(), "3 results");
        assert_eq!(find.go_in_text(Asked::Next, 3), Some(5..9));
        assert_eq!(find.go_in_text(Asked::Next, 9), Some(10..14));
        assert_eq!((find.go_in_text(Asked::Next, 14), find.says()), (Some(0..4), "1 of 3".to_owned()));
        assert_eq!(find.go_in_text(Asked::Previous, 0), Some(10..14));
        assert_eq!(find.go_in_text(Asked::Next, 5), Some(5..9), "from the cursor, wherever the last one was");
        field.replace_all("volt");
        assert_eq!(find.follow_text(&field, 1.0), None);
        assert_eq!((find.places().len(), find.places().first()), (1, Some(&(0..4))), "searched again once the text changed");
        // Typed: the first from the selection, else the first of all.
        (find.goes, find.due) = (true, Some(2.0));
        assert_eq!((find.follow_text(&field, 1.0), find.follow_text(&field, 2.0)), (None, Some(0..4)));
        // Enter before that time looks at once, and goes to the first, not to the next.
        (find.goes, find.due) = (true, Some(9.0));
        assert_eq!((find.go_in_text(Asked::Next, 4), find.follow_text(&field, 3.0)), (None, Some(0..4)));
    }
}
