//! A key of the keyboard as the window shows it (ide.md 2): each of its keys with its own cap (`Ctrl` + `Shift` + `P`), in the
//! field of the command palette, the status bar, the hovers and the panels. The menus keep it as a text.
//!
//! A key is given by its English name, which is how the code knows it; its cap has its name in the language of the window.

use egui::{FontId, Galley, Response, Sense, TextStyle, Vec2};
use std::sync::Arc;

use crate::theme::Tokens;

/// What a hover says: a text, the key that does the same, if there is one, and under them a sentence, if there is one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hover<'a> {
    pub text: &'a str,
    pub key: Option<&'a str>,
    pub says: Option<&'a str>,
}

impl<'a> Hover<'a> {
    pub fn new(text: &'a str, key: Option<&'a str>) -> Hover<'a> {
        Hover { text, key, says: None }
    }

    /// The sentence that says what the thing named does.
    pub fn says(self, says: &'a str) -> Hover<'a> {
        Hover { says: Some(says), ..self }
    }

    /// Shows it when the pointer rests on `response`.
    pub fn on(self, response: Response) -> Response {
        if self.key.is_none() && self.says.is_none() {
            return if self.text.is_empty() { response } else { response.on_hover_text(self.text) };
        }
        response.on_hover_ui(|ui| {
            ui.horizontal(|ui| {
                if !self.text.is_empty() {
                    ui.label(self.text);
                }
                if let Some(key) = self.key {
                    show(ui, key);
                }
            });
            if let Some(says) = self.says {
                ui.label(egui::RichText::new(says).weak());
            }
        })
    }

    /// The key alone, for what already says what it does.
    pub fn of_key(key: Option<&'a str>) -> Hover<'a> {
        Hover::new("", key)
    }
}

impl<'a> From<&'a str> for Hover<'a> {
    fn from(text: &'a str) -> Hover<'a> {
        Hover::new(text, None)
    }
}

impl<'a> From<&'a String> for Hover<'a> {
    fn from(text: &'a String) -> Hover<'a> {
        Hover::new(text, None)
    }
}

/// A part of a line: plain text, or a key with its cap.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Part {
    Text(String),
    Cap(String),
}

impl Part {
    fn text(&self) -> &str {
        match self {
            Part::Text(text) | Part::Cap(text) => text,
        }
    }
}

/// The modifiers of macOS, which are written together with no sign between them (`⇧⌘P`).
const GLYPHS: [char; 4] = ['⌃', '⌥', '⇧', '⌘'];
/// The modifiers that have a cap where they are written before a gesture (`Alt+drag`).
pub const MODIFIERS: [&str; 5] = ["Ctrl", "Alt", "Shift", "Cmd", "Option"];

/// The parts as a text, each key by its name in the language of the window.
fn written(parts: &[Part]) -> String {
    parts.iter().map(|part| if let Part::Cap(key) = part { kit_i18n::key(key) } else { part.text() }).collect()
}

/// A key in a sentence, by the names of its keys in the language of the window: `Ctrl+Shift+P`.
pub fn name(key: &str) -> String {
    written(&of_key(key))
}

/// The parts of a key as the platform writes it: `Ctrl+Shift+P`, or `⇧⌘P`.
fn of_key(key: &str) -> Vec<Part> {
    let cap = |text: &str| Part::Cap(text.to_owned());
    if key.starts_with(GLYPHS) {
        let rest = key.trim_start_matches(GLYPHS);
        let held = key.chars().take_while(|sign| GLYPHS.contains(sign)).map(|sign| Part::Cap(sign.to_string()));
        return held.chain((!rest.is_empty()).then(|| cap(rest))).collect();
    }
    let mut names: Vec<&str> = key.split('+').filter(|name| !name.is_empty()).collect();
    if key.ends_with('+') {
        names.push("+");
    }
    let mut parts = Vec::new();
    for name in names {
        if !parts.is_empty() {
            parts.push(Part::Text("+".to_owned()));
        }
        parts.push(cap(name));
    }
    parts
}

/// The parts of a line of gestures, `Alt+drag: branch · click: select`: the modifiers held have their caps.
fn of_gestures(line: &str) -> Vec<Part> {
    let mut parts = Vec::new();
    let mut text = String::new();
    for (at, gesture) in line.split(" · ").enumerate() {
        if at > 0 {
            text.push_str(" · ");
        }
        let mut rest = gesture;
        while let Some((held, after)) = rest.split_once('+').filter(|(held, _)| MODIFIERS.contains(held)) {
            if !text.is_empty() {
                parts.push(Part::Text(std::mem::take(&mut text)));
            }
            parts.push(Part::Cap(held.to_owned()));
            text.push('+');
            rest = after;
        }
        text.push_str(rest);
    }
    if !text.is_empty() {
        parts.push(Part::Text(text));
    }
    parts
}

/// The space between two parts, on each side of the text in a cap, and above and under it.
const GAP: f32 = 4.0;
const PAD: Vec2 = Vec2::new(5.0, 1.0);

/// The parts laid out, and the width of each with its cap.
fn lay_out(ui: &egui::Ui, parts: &[Part]) -> Vec<(bool, Arc<Galley>, f32)> {
    let tokens = Tokens::of(ui.ctx());
    let font: FontId = TextStyle::Small.resolve(ui.style());
    let one = |part: &Part| {
        let (capped, text, colour) = match part {
            Part::Text(text) => (false, text.as_str(), tokens.text_weak),
            Part::Cap(key) => (true, kit_i18n::key(key), tokens.text),
        };
        let galley = ui.painter().layout_no_wrap(text.to_owned(), font.clone(), colour);
        let height = galley.size().y + 2.0 * PAD.y;
        // A cap is never narrower than it is high.
        let width = if capped { (galley.size().x + 2.0 * PAD.x).max(height) } else { galley.size().x };
        (capped, galley, width)
    };
    parts.iter().map(one).collect()
}

fn width_of(laid: &[(bool, Arc<Galley>, f32)]) -> f32 {
    laid.iter().map(|(_, _, width)| width).sum::<f32>() + GAP * laid.len().saturating_sub(1) as f32
}

/// The parts as one widget, named `name` for the readers of the screen; none when `ui` has not the room for them.
fn draw(ui: &mut egui::Ui, parts: &[Part], name: &str) -> Option<Response> {
    let laid = lay_out(ui, parts);
    let width = width_of(&laid);
    if width > ui.available_width() {
        return None;
    }
    let height = laid.iter().map(|(_, galley, _)| galley.size().y).fold(0.0, f32::max) + 2.0 * PAD.y;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    paint(ui, &laid, rect);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, name));
    Some(response)
}

fn paint(ui: &egui::Ui, laid: &[(bool, Arc<Galley>, f32)], rect: egui::Rect) {
    let tokens = Tokens::of(ui.ctx());
    let mut at = rect.left();
    for (capped, galley, width) in laid {
        let size = Vec2::new(*width, galley.size().y + 2.0 * PAD.y);
        let place = egui::Rect::from_min_size(egui::pos2(at, rect.center().y - size.y / 2.0), size);
        if *capped {
            ui.painter().rect(place, 3.0, tokens.raised, egui::Stroke::new(1.0, tokens.border), egui::StrokeKind::Inside);
        }
        ui.painter().galley(place.center() - galley.size() / 2.0, Arc::clone(galley), tokens.text);
        at += width + GAP;
    }
}

/// Shows a key, each of its keys with its own cap.
pub fn show(ui: &mut egui::Ui, key: &str) {
    let parts = of_key(key);
    let name = written(&parts);
    if draw(ui, &parts, &name).is_none() {
        ui.weak(name);
    }
}

/// The width that [`show`] takes for a key.
pub fn width(ui: &egui::Ui, key: &str) -> f32 {
    width_of(&lay_out(ui, &of_key(key)))
}

/// Paints a key at the right end of `rect`, and gives the width that it takes: none is painted that is wider than `most`.
pub fn paint_at_end(ui: &egui::Ui, key: &str, rect: egui::Rect, most: f32) -> f32 {
    let laid = lay_out(ui, &of_key(key));
    let width = width_of(&laid);
    if width > most {
        return 0.0;
    }
    paint(ui, &laid, egui::Rect::from_min_max(egui::pos2(rect.right() - width, rect.top()), rect.max));
    width
}

/// Shows a line of gestures (`Alt+drag: branch · click: select`), the modifiers held with their caps; as plain text, cut,
/// where there is not the room.
pub fn gestures(ui: &mut egui::Ui, line: &str) -> Response {
    let parts = of_gestures(line);
    let line = written(&parts);
    match draw(ui, &parts, &line) {
        Some(response) => response,
        None => ui.add(egui::Label::new(egui::RichText::new(line).small()).truncate().show_tooltip_when_elided(false)),
    }
}

/// The width that [`gestures`] takes for a line where there is the room.
pub fn gestures_width(ui: &egui::Ui, line: &str) -> f32 {
    width_of(&lay_out(ui, &of_gestures(line)))
}

/// Shows what keys do, each a key and what it does (`Enter`, `insert`).
pub fn legend(ui: &mut egui::Ui, does: &[(&str, &str)]) {
    let mut parts = Vec::new();
    for (key, what) in does {
        parts.extend(of_key(key));
        parts.push(Part::Text((*what).to_owned()));
    }
    let said = does.iter().map(|(key, what)| format!("{} {what}", name(key))).collect::<Vec<_>>().join("   ");
    if draw(ui, &parts, &said).is_none() {
        ui.label(egui::RichText::new(said).small().weak());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_caps(parts: &[Part]) -> String {
        let one = |part: &Part| match part {
            Part::Text(text) => text.clone(),
            Part::Cap(text) => format!("[{text}]"),
        };
        parts.iter().map(one).collect()
    }

    #[test]
    fn each_key_has_its_own_cap() {
        for (key, caps) in [
            ("Ctrl+Shift+P", "[Ctrl]+[Shift]+[P]"),
            ("F5", "[F5]"),
            ("Ctrl++", "[Ctrl]+[+]"),
            ("+", "[+]"),
            ("⇧⌘P", "[⇧][⌘][P]"),
            ("⌥⌘B", "[⌥][⌘][B]"),
            ("Shift+Alt+Left", "[Shift]+[Alt]+[Left]"),
        ] {
            assert_eq!(with_caps(&of_key(key)), caps, "{key}");
            assert_eq!(name(key), key, "its English, whole");
        }
    }

    #[test]
    fn a_gesture_keeps_its_words_and_caps_the_keys_held() {
        for (line, caps) in [
            ("drag: move a segment · Alt+drag: branch", "drag: move a segment · [Alt]+drag: branch"),
            ("Shift+Alt+drag: branch · Shift+click: add", "[Shift]+[Alt]+drag: branch · [Shift]+click: add"),
            ("click the first point, then the second", "click the first point, then the second"),
        ] {
            assert_eq!(with_caps(&of_gestures(line)), caps, "{line}");
            assert_eq!(written(&of_gestures(line)), line, "its English, whole");
        }
    }
}
