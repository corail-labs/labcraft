//! The list of the values of a constant (notation 2.7): a double-click on a box with an arrow, an enumeration, an error
//! category, `none` or a function reference, opens it at the pointer. The search narrows it, the arrows choose a row, and
//! Enter or a click writes the one chosen, one step, as the field of the constant would write it; Escape or a click
//! elsewhere writes nothing.

use egui::{Align2, FontId, Key, Rect, RichText, Vec2};
use kit_i18n::{tf, tl};
use labcraft_editor::FieldKind;
use labcraft_editor::insertion::{Catalog, EntryKind};
use labcraft_editor::sources::take_key;

use crate::list::{self, MOST, Popup, ROW};

/// The rows the list shows at most *(proposed)*, as quick insertion's: the search narrows them.
const SHOWN: usize = 200;
/// Its width.
const WIDTH: f32 = 280.0;
/// The id of the area of the list.
const AREA: &str = "labcraft-constant-values";

/// The list, open on a function.
pub struct PickList {
    pub function: String,
    pub file: String,
    /// What the value picked writes, as a field of the canvas writes it.
    pub kind: FieldKind,
    values: Vec<String>,
    /// Each value in lower case, which the search reads.
    lower: Vec<String>,
    current: String,
    query: String,
    chosen: usize,
    beside: Rect,
    /// The canvas that had the keyboard, which gets it back when the list closes.
    pub canvas: Option<egui::Id>,
    focused: bool,
}

/// What the list says after a frame.
pub enum Picked {
    Open,
    Cancelled,
    Value(String),
}

/// The values of a constant of the type `ty`, as the drawing writes it, or of an error category when `category`, as a
/// file of `library` writes them, what is of that library without it: the variants of an enumeration that hold no
/// value, `Mode.Fast`; the categories that the functions of the catalog make; the functions, for a function type
/// (`fn(f64) -> f64`), the command judging the one picked; `none` for an error; `false` and `true` for a boolean, which
/// the `+` of an enlarged array asks for (notation 2.7, "Size"). None other is known: the search writes what is typed.
pub fn values(catalog: &Catalog, categories: &[String], ty: &str, category: bool, library: &str) -> Vec<String> {
    let written = |name: &str| match name.rsplit_once('.') {
        Some((of, own)) if of == library => own.to_owned(),
        _ => name.to_owned(),
    };
    if category {
        return categories.to_vec();
    }
    if let Some(found) = catalog.enumeration(ty, library) {
        let path = written(&found.name);
        return found.variants.iter().filter(|variant| variant.values.is_empty()).map(|variant| format!("{path}.{}", variant.name)).collect();
    }
    if ty.starts_with("fn(") {
        return catalog.entries.iter().filter(|entry| entry.kind == EntryKind::Function).map(|entry| written(&entry.call)).collect();
    }
    if ty == "error" {
        return vec!["none".to_owned()];
    }
    if ty == "bool" {
        return vec!["false".to_owned(), "true".to_owned()];
    }
    Vec::new()
}

impl PickList {
    /// Opened at `at`, on the screen.
    pub fn new(
        (function, file): (String, String),
        kind: FieldKind,
        values: Vec<String>,
        current: String,
        at: egui::Pos2,
        canvas: Option<egui::Id>,
    ) -> Self {
        // The value it holds is the row chosen first.
        let chosen = values.iter().position(|value| *value == current).unwrap_or(0);
        let lower = values.iter().map(|value| value.to_lowercase()).collect();
        let beside = Rect::from_min_size(at, Vec2::ZERO);
        PickList { function, file, kind, values, lower, current, query: String::new(), chosen, beside, canvas, focused: false }
    }

    /// The rows for the search, by their index in `values`, at most [`SHOWN`]; then, when the search is no value of the
    /// list, the search itself (`None`), as it is typed: a category of the project, a value of a list that the catalog
    /// does not hold whole. The command judges it.
    fn rows(&self) -> Vec<Option<usize>> {
        let query = self.query.trim().to_lowercase();
        let mut rows: Vec<Option<usize>> =
            (0..self.values.len()).filter(|&index| self.lower.get(index).is_some_and(|value| value.contains(&query))).take(SHOWN).map(Some).collect();
        if !query.is_empty() && !self.lower.contains(&query) {
            rows.push(None);
        }
        rows
    }

    /// What a row writes.
    fn text_of(&self, row: Option<usize>) -> Option<String> {
        match row {
            Some(index) => self.values.get(index).cloned(),
            None => Some(self.query.trim().to_owned()),
        }
    }

    /// Draws the list. The arrows move in it, Enter or a click writes the row chosen, Escape or a click elsewhere closes
    /// it.
    pub fn show(&mut self, ctx: &egui::Context) -> Picked {
        let key = |key: Key| take_key(ctx, AREA, key);
        let (down, up, enter, escape) = (key(Key::ArrowDown), key(Key::ArrowUp), key(Key::Enter), key(Key::Escape));
        if escape {
            return Picked::Cancelled;
        }
        let rows = self.rows();
        self.chosen = list::step(self.chosen, rows.len(), (down, up));
        let chosen = self.chosen;
        let height = (rows.len().max(1) as f32 * ROW).min(MOST);
        let popup = Popup {
            id: AREA,
            beside: self.beside,
            width: WIDTH,
            least: height,
            most: height,
            hint: tl!("Search"),
            foot: None,
            keys: &[("Enter", tl!("write")), ("Esc", tl!("close"))],
        };
        let mut clicked = None;
        let (values, current, typed) = (&self.values, &self.current, self.query.trim().to_owned());
        let shown = popup.show(ctx, &mut self.query, &mut self.focused, |ui| {
            for (at, row) in rows.iter().enumerate() {
                let value = match row {
                    Some(index) => match values.get(*index) {
                        Some(value) => value.clone(),
                        None => continue,
                    },
                    None => tf!("Write {value}", value = typed),
                };
                let (rect, response) = list::row(ui, at == chosen, &value);
                // The value it holds, in bold.
                let font = FontId::monospace(13.0);
                let color = if value == *current { ui.visuals().strong_text_color() } else { ui.visuals().text_color() };
                ui.painter().text(rect.left_center() + Vec2::new(6.0, 0.0), Align2::LEFT_CENTER, &value, font, color);
                if at == chosen && (down || up) {
                    response.scroll_to_me(None);
                }
                if response.clicked() {
                    clicked = Some(at);
                }
            }
            if rows.is_empty() {
                ui.label(RichText::new(tl!("Type a value")).weak());
            }
        });
        if shown.typed {
            self.chosen = 0;
        }
        match clicked.or(enter.then_some(chosen)).and_then(|at| rows.get(at)).and_then(|&row| self.text_of(row)) {
            // The value it holds already writes nothing.
            Some(value) if value == self.current => Picked::Cancelled,
            Some(value) => Picked::Value(value),
            None if shown.elsewhere => Picked::Cancelled,
            None => Picked::Open,
        }
    }
}

#[cfg(test)]
mod tests {
    use labcraft_editor::insertion::Listed;
    use serde_json::json;

    use super::*;

    /// `Mode`, an enumeration of the project, and two functions, as `functions.list` gives them.
    fn catalog() -> Catalog {
        let listed = |library: &str, name: &str, kind: &str, typed: serde_json::Value| Listed {
            name: name.to_owned(),
            library: library.to_owned(),
            kind: kind.to_owned(),
            signature: String::new(),
            file: None,
            typed: serde_json::from_value(typed).unwrap(),
        };
        Catalog::new(&[
            listed(
                "",
                "Mode",
                "type",
                json!({ "variants": [{ "name": "Fast" }, { "name": "Slow" }, { "name": "At", "values": [{ "name": "", "type": "f64" }] }] }),
            ),
            listed("sub", "sub.Gear", "type", json!({ "variants": [{ "name": "Low" }] })),
            listed("sub", "sub.shift", "function", json!({})),
            listed("", "measure", "function", json!({})),
            listed("core", "core.add", "function", json!({})),
        ])
    }

    /// Notation 2.7: the values of each box with an arrow, worked out from the catalog by hand: no variant that holds a
    /// value (`Mode.At`), which is a node; a type or a function of the library of the file without its library, which
    /// it would otherwise use (`LC2021`); a type that the catalog does not know, nothing.
    #[test]
    fn each_list_offers_the_values_of_its_type() {
        let (catalog, categories) = (catalog(), vec!["io.timeout".to_owned(), "visa.closed".to_owned()]);
        assert_eq!(values(&catalog, &categories, "", true, ""), categories);
        assert_eq!(values(&catalog, &categories, "Mode", false, ""), ["Mode.Fast", "Mode.Slow"]);
        assert_eq!(values(&catalog, &categories, "sub.Gear", false, ""), ["sub.Gear.Low"]);
        assert_eq!(values(&catalog, &categories, "sub.Gear", false, "sub"), ["Gear.Low"]);
        assert_eq!(values(&catalog, &categories, "fn(f64) -> f64", false, "sub"), ["core.add", "measure", "shift"]);
        assert!(values(&catalog, &categories, "Unknown", false, "").is_empty());
        // In the order of the catalog, by name.
        assert_eq!(values(&catalog, &categories, "fn(f64) -> f64", false, ""), ["core.add", "measure", "sub.shift"]);
        assert_eq!(values(&catalog, &categories, "error", false, ""), ["none"]);
        assert_eq!(values(&catalog, &categories, "bool", false, ""), ["false", "true"]);
    }
}
