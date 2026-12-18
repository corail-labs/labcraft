//! The list of the fields of a struct (notation 2.7, "A field of a struct"; #276): a wire of a struct ended on an input where
//! several of its fields fit, or a click on the pill of a field, opens it at the pointer. It shows the fields that fit,
//! `.voltage  f64[V]`, "Show all" at its bottom showing the others greyed with why; the one chosen is written by one
//! `wire.connect` from the path. The fields and their fit are the canvas's ([`labcraft_editor::paths`]). The list is that of
//! quick insertion.

use egui::{Align2, FontId, Key, Modifiers, Pos2, Rect, RichText, TextStyle, TextWrapMode, Vec2, WidgetText};
use labcraft_editor::Intent;
use labcraft_editor::paths::FieldOffer;

use crate::list::{self, MOST, Popup, ROW};

const WIDTH: f32 = 320.0;

/// The rows drawn at most *(proposed)*, as the other lists: the search narrows them.
const SHOWN: usize = 200;

/// The list, open on a function.
pub struct FieldList {
    pub function: String,
    /// The wire to write, from the value: the field chosen follows it.
    pub wire: Intent,
    /// The canvas that had the keyboard, which gets it back when the list closes.
    pub canvas: Option<egui::Id>,
    offers: Vec<FieldOffer>,
    /// The field that the pill shows, which a click on it chose; empty otherwise.
    current: String,
    /// "Show all": the fields that do not fit too, greyed.
    all: bool,
    query: String,
    chosen: usize,
    beside: Rect,
    focused: bool,
}

/// What the list says after a frame.
#[derive(Debug, PartialEq)]
pub enum Closed {
    Open,
    Cancelled,
    /// The path of the field chosen (`source.limit`).
    Picked(String),
}

impl FieldList {
    pub fn new(function: String, offers: Vec<FieldOffer>, wire: Intent, current: String, at: Pos2, canvas: Option<egui::Id>) -> FieldList {
        let mut list = FieldList {
            function,
            wire,
            canvas,
            offers,
            current,
            all: false,
            query: String::new(),
            chosen: 0,
            beside: Rect::from_min_size(at, Vec2::ZERO),
            focused: false,
        };
        // The field that the pill shows is the row chosen first; one that does not fit shows them all.
        if !list.current.is_empty() {
            list.all = list.offers.iter().any(|offer| offer.path == list.current && !offer.fits());
            list.chosen = list.rows().iter().position(|offer| offer.path == list.current).unwrap_or(0);
        }
        list
    }

    /// The fields that the search keeps, whatever its case, in their order: those that fit, and with "Show all" the others.
    fn rows(&self) -> Vec<&FieldOffer> {
        let query = self.query.trim().trim_start_matches('.').to_lowercase();
        self.offers.iter().filter(|offer| self.all || offer.fits()).filter(|offer| offer.path.to_lowercase().contains(&query)).take(SHOWN).collect()
    }

    /// Draws the list. The arrows move in it, Enter writes the field chosen, Escape or a click elsewhere closes it. A field
    /// that does not fit is greyed, and choosing it writes nothing.
    pub fn show(&mut self, ctx: &egui::Context) -> Closed {
        let key = |key: Key| ctx.input_mut(|input| input.consume_key(Modifiers::NONE, key));
        let (down, up, enter, escape) = (key(Key::ArrowDown), key(Key::ArrowUp), key(Key::Enter), key(Key::Escape));
        if escape {
            return Closed::Cancelled;
        }
        let hidden = self.offers.iter().filter(|offer| !offer.fits()).count();
        let rows: Vec<FieldOffer> = self.rows().into_iter().cloned().collect();
        // The rows, then "Show all" when it hides some.
        let foot = !self.all && hidden > 0;
        self.chosen = list::step(self.chosen, rows.len() + usize::from(foot), (down, up));
        let chosen = self.chosen;
        let height = (rows.len().max(1) as f32 * ROW).min(MOST);
        let label = format!("Show all ({hidden} more)");
        let popup = Popup {
            id: "labcraft-fields",
            beside: self.beside,
            width: WIDTH,
            least: height,
            most: height,
            hint: "A field of the value",
            foot: foot.then_some((label.as_str(), None, chosen == rows.len())),
            keys: "Enter wire   Esc close",
        };
        let current = self.current.clone();
        let mut clicked = None;
        let shown = popup.show(ctx, &mut self.query, &mut self.focused, |ui| {
            for (at, offer) in rows.iter().enumerate() {
                let response = line(ui, offer, at == chosen, offer.path == current);
                if at == chosen && (down || up) {
                    response.scroll_to_me(None);
                }
                if response.clicked() {
                    clicked = Some(at);
                }
            }
            if rows.is_empty() {
                ui.label(RichText::new("Nothing matches").weak());
            }
        });
        if shown.typed {
            self.chosen = 0;
        }
        if shown.foot {
            clicked = Some(rows.len());
        }
        match clicked.or(enter.then_some(chosen)) {
            Some(at) => match rows.get(at) {
                Some(offer) if offer.fits() => Closed::Picked(offer.path.clone()),
                // Greyed: the reason shows beside it, and nothing is written.
                Some(_) => Closed::Open,
                None => {
                    self.all = true;
                    Closed::Open
                }
            },
            None if shown.elsewhere => Closed::Cancelled,
            None => Closed::Open,
        }
    }
}

/// A row: the field and its type, `.voltage  f64[V]`, greyed with why when it does not fit; the field that the pill shows
/// is marked.
fn line(ui: &mut egui::Ui, offer: &FieldOffer, chosen: bool, current: bool) -> egui::Response {
    let (rect, response) = list::row(ui, chosen, &offer.path);
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let cut =
        |ui: &egui::Ui, text: RichText, room: f32| WidgetText::from(text).into_galley(ui, Some(TextWrapMode::Truncate), room, TextStyle::Monospace);
    let weak = ui.visuals().weak_text_color();
    let side = if offer.fits() { offer.ty.clone() } else { offer.why.clone() };
    let of = cut(ui, RichText::new(&side).font(FontId::proportional(11.0)), rect.width() * 0.55);
    let right = Align2::RIGHT_CENTER.anchor_size(Pos2::new(rect.max.x - 8.0, rect.center().y), of.size());
    let mark = if current { "• " } else { "" };
    let path = cut(ui, RichText::new(format!("{mark}.{}", offer.path)).monospace().size(13.0), right.min.x - rect.min.x - 20.0);
    let whole = path.elided || of.elided;
    let ink = if offer.fits() { ui.visuals().text_color() } else { weak };
    ui.painter().galley(right.min, of, weak);
    ui.painter().galley(Pos2::new(rect.min.x + 12.0, rect.center().y) - Vec2::new(0.0, path.size().y / 2.0), path, ink);
    if whole || !offer.fits() { response.on_hover_text(format!(".{}  {}", offer.path, side)) } else { response }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame of `list` in a window of 800 × 600, with these keys pressed.
    fn frame(ctx: &egui::Context, list: &mut FieldList, keys: &[Key]) -> Closed {
        let press = |&key: &Key| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE };
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
            events: keys.iter().map(press).collect(),
            ..Default::default()
        };
        let mut closed = Closed::Open;
        ctx.run_pass(input, |ctx| closed = list.show(ctx)).drop_without_applying_deltas();
        closed
    }

    /// The fields of a `Step` (examples/Step.lct) offered to an input of `f64[V]`: the three numbers fit, the two texts
    /// do not (acceptance-0.8.0.md, scenario 7).
    fn offers() -> Vec<FieldOffer> {
        let offer = |path: &str, ty: &str, why: &str| FieldOffer { path: path.to_owned(), ty: ty.to_owned(), why: why.to_owned() };
        let text = "`string` where `f64[V]` is expected";
        vec![
            offer("name", "string", text),
            offer("route", "string", text),
            offer("voltage", "f64[V]", ""),
            offer("low", "f64[V]", ""),
            offer("high", "f64[V]", ""),
        ]
    }

    fn list(current: &str) -> FieldList {
        let wire = Intent::Say(String::new());
        FieldList::new("main".to_owned(), offers(), wire, current.to_owned(), Pos2::new(100.0, 100.0), None)
    }

    /// The fields that fit, in their order; "Show all" adds the others, which choosing writes nothing.
    #[test]
    fn it_shows_the_fields_that_fit_then_all() {
        let mut fields = list("");
        assert_eq!(fields.rows().iter().map(|offer| offer.path.as_str()).collect::<Vec<_>>(), ["voltage", "low", "high"]);
        let ctx = egui::Context::default();
        frame(&ctx, &mut fields, &[]);
        // One key of a kind is read per frame.
        assert_eq!(frame(&ctx, &mut fields, &[Key::ArrowDown]), Closed::Open);
        assert_eq!(frame(&ctx, &mut fields, &[Key::ArrowDown, Key::Enter]), Closed::Picked("high".to_owned()));
        // Up from the first field is "Show all", at the bottom.
        let mut fields = list("");
        frame(&ctx, &mut fields, &[]);
        assert_eq!(frame(&ctx, &mut fields, &[Key::ArrowUp, Key::Enter]), Closed::Open);
        assert_eq!(fields.rows().len(), 5);
        fields.chosen = 0;
        assert_eq!(frame(&ctx, &mut fields, &[Key::Enter]), Closed::Open, "a field that does not fit writes nothing");
    }

    /// Opened from a pill, the field it shows is chosen first; the search reads the path, a dot before it or not.
    #[test]
    fn the_field_of_the_pill_is_chosen_and_the_search_reads_the_path() {
        let mut fields = list("low");
        assert_eq!(fields.chosen, 1);
        fields.query = ".HI".to_owned();
        assert_eq!(fields.rows().iter().map(|offer| offer.path.as_str()).collect::<Vec<_>>(), ["high"]);
    }
}
