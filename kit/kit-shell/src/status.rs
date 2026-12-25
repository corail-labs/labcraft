//! The status bar (ide.md 2): short segments on the left (the file shown, the last step), and on the right (where a run
//! would go, the colour by type, the zoom). A segment may be tinted with the warning colour of the theme. A segment with a command runs it when clicked; one with a menu opens it.

use egui::RichText;
use serde_json::Value;

/// A segment of the bar.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Segment {
    pub text: String,
    pub hover: Option<String>,
    /// What a click runs, by its id; none, the segment only says.
    pub command: Option<String>,
    /// Tinted with the warning colour of the theme, for what the user must not miss (the status bar only).
    pub warn: bool,
    /// In the top bar, a click opens a menu under the segment: the bar answers its command with where it is.
    pub opens: bool,
    /// In the status bar, a click opens these entries, in place of running `command`.
    pub menu: Vec<Entry>,
    /// The text is a line of gestures: the modifiers held have their caps (`Alt+drag: branch`; the status bar only).
    pub gestures: bool,
    /// In the top bar, a dot in the accent colour after the text: something new to see (a newer version, ide.md 2).
    pub dot: bool,
}

/// An entry of the menu of a segment: its text, its key, and the command it runs, with its parameters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub text: String,
    pub key: Option<String>,
    pub command: String,
    pub params: Value,
}

impl Entry {
    pub fn new(text: impl Into<String>, key: Option<String>, command: impl Into<String>, params: Value) -> Entry {
        Entry { text: text.into(), key, command: command.into(), params }
    }
}

impl Segment {
    pub fn new(text: impl Into<String>) -> Segment {
        Segment { text: text.into(), ..Segment::default() }
    }

    pub fn hover(mut self, hover: impl Into<String>) -> Segment {
        self.hover = Some(hover.into());
        self
    }

    pub fn command(mut self, id: impl Into<String>) -> Segment {
        self.command = Some(id.into());
        self
    }

    /// Tinted with the warning colour of the theme.
    pub fn warn(mut self) -> Segment {
        self.warn = true;
        self
    }

    /// A click opens a menu under it (the top bar).
    pub fn opens(mut self) -> Segment {
        self.opens = true;
        self
    }

    /// A dot in the accent colour after the text (the top bar).
    pub fn dot(mut self) -> Segment {
        self.dot = true;
        self
    }

    /// The text is a line of gestures (the status bar).
    pub fn gestures(mut self) -> Segment {
        self.gestures = true;
        self
    }

    /// A click opens these entries (the status bar).
    pub fn menu(mut self, entries: Vec<Entry>) -> Segment {
        self.menu = entries;
        self
    }
}

/// Shows the bar in `ui`, a bottom panel; the command of the segment or of the entry clicked, with its parameters
/// (`null` for a segment).
pub fn show(ui: &mut egui::Ui, left: &[Segment], right: &[Segment]) -> Option<(String, Value)> {
    let mut clicked = None;
    ui.horizontal(|ui| {
        // As high with nothing to say as with a segment to click: what is above does not move.
        ui.set_min_height(ui.spacing().interact_size.y);
        for (at, segment) in left.iter().enumerate() {
            if at > 0 {
                ui.separator();
            }
            clicked = clicked.take().or_else(|| one(ui, segment));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            for (at, segment) in right.iter().rev().enumerate() {
                if at > 0 {
                    ui.separator();
                }
                clicked = clicked.take().or_else(|| one(ui, segment));
            }
        });
    });
    clicked
}

fn one(ui: &mut egui::Ui, segment: &Segment) -> Option<(String, Value)> {
    let mut text = RichText::new(&segment.text).small();
    if segment.warn {
        text = text.color(ui.visuals().warn_fg_color);
    }
    let mut response = if segment.command.is_some() || !segment.menu.is_empty() {
        ui.add(egui::Button::new(text).frame(false))
    } else if segment.gestures {
        crate::key::gestures(ui, &segment.text)
    } else {
        ui.label(text)
    };
    if let Some(hover) = &segment.hover {
        response = response.on_hover_text(hover.as_str());
    }
    if segment.menu.is_empty() {
        return segment.command.clone().filter(|_| response.clicked()).map(|command| (command, Value::Null));
    }
    let mut chosen = None;
    egui::Popup::menu(&response).show(|ui| {
        for entry in &segment.menu {
            let mut button = egui::Button::new(entry.text.as_str());
            if let Some(key) = &entry.key {
                button = button.shortcut_text(key.as_str());
            }
            if ui.add(button).clicked() {
                chosen = Some((entry.command.clone(), entry.params.clone()));
            }
        }
    });
    chosen
}
