//! The list of the fields of a struct (notation 2.7, "A field of a struct"; #276): a wire of a struct ended on an input where
//! several of its fields fit, or a click on the pill of a field, opens it at the pointer. It shows the fields that fit,
//! `.voltage  f64[V]`, "Show all" at its bottom showing the others greyed with why; the one chosen is written by one
//! `wire.connect` from the path. The fields and their fit are the drawing's (`labcraft_diagram::fields_for`). The list is
//! that of quick insertion.

use egui::{Key, Pos2, Rect, RichText, Vec2};
use kit_i18n::{tl, tn};
use labcraft_diagram::FieldFit;
use labcraft_editor::Intent;
use labcraft_editor::sources::take_key;

use crate::list::{self, MOST, Popup, ROW};

const WIDTH: f32 = 320.0;
/// The id of the area of the list.
const AREA: &str = "labcraft-fields";

/// The rows drawn at most *(proposed)*, as the other lists: the search narrows them.
const SHOWN: usize = 200;

/// The list, open on a function.
pub struct FieldList {
    pub function: String,
    /// The wire to write, from the value: the field chosen follows it.
    pub wire: Intent,
    /// The canvas that had the keyboard, which gets it back when the list closes.
    pub canvas: Option<egui::Id>,
    offers: Vec<FieldFit>,
    /// The path of each offer in lower case, which the search reads.
    lower: Vec<String>,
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
    pub fn new(function: String, offers: Vec<FieldFit>, wire: Intent, current: String, at: Pos2, canvas: Option<egui::Id>) -> FieldList {
        let lower = offers.iter().map(|offer| offer.path.to_lowercase()).collect();
        let mut list = FieldList {
            function,
            wire,
            canvas,
            offers,
            lower,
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
            list.chosen = list.rows().into_iter().position(|at| list.offers.get(at).is_some_and(|offer| offer.path == list.current)).unwrap_or(0);
        }
        list
    }

    /// The offers that the search keeps, whatever its case, by their index, in their order: those that fit, and with "Show
    /// all" the others.
    fn rows(&self) -> Vec<usize> {
        let query = self.query.trim().trim_start_matches('.').to_lowercase();
        (0..self.offers.len())
            .filter(|&at| self.all || self.offers.get(at).is_some_and(FieldFit::fits))
            .filter(|&at| self.lower.get(at).is_some_and(|path| path.contains(&query)))
            .take(SHOWN)
            .collect()
    }

    /// Draws the list. The arrows move in it, Enter writes the field chosen, Escape or a click elsewhere closes it. A field
    /// that does not fit is greyed, and choosing it writes nothing.
    pub fn show(&mut self, ctx: &egui::Context) -> Closed {
        let key = |key: Key| take_key(ctx, AREA, key);
        let (down, up, enter, escape) = (key(Key::ArrowDown), key(Key::ArrowUp), key(Key::Enter), key(Key::Escape));
        if escape {
            return Closed::Cancelled;
        }
        let hidden = self.offers.iter().filter(|offer| !offer.fits()).count();
        let rows = self.rows();
        // The rows, then "Show all" when it hides some.
        let foot = !self.all && hidden > 0;
        self.chosen = list::step(self.chosen, rows.len() + usize::from(foot), (down, up));
        let chosen = self.chosen;
        let height = (rows.len().max(1) as f32 * ROW).min(MOST);
        let label = tn!(hidden, "Show all ({n} more)", "Show all ({n} more)");
        let popup = Popup {
            id: AREA,
            beside: self.beside,
            width: WIDTH,
            least: height,
            most: height,
            hint: tl!("A field of the value"),
            foot: foot.then_some((label.as_str(), None, chosen == rows.len())),
            keys: &[("Enter", tl!("wire")), ("Esc", tl!("close"))],
        };
        let (offers, current) = (&self.offers, &self.current);
        let mut clicked = None;
        let shown = popup.show(ctx, &mut self.query, &mut self.focused, |ui| {
            for (row, offer) in rows.iter().filter_map(|&at| offers.get(at)).enumerate() {
                let response = line(ui, offer, row == chosen, offer.path == *current);
                if row == chosen && (down || up) {
                    response.scroll_to_me(None);
                }
                if response.clicked() {
                    clicked = Some(row);
                }
            }
            if rows.is_empty() {
                ui.label(RichText::new(tl!("Nothing matches")).weak());
            }
        });
        if shown.typed {
            self.chosen = 0;
        }
        if shown.foot {
            clicked = Some(rows.len());
        }
        match clicked.or(enter.then_some(chosen)) {
            Some(row) => match rows.get(row).and_then(|&at| self.offers.get(at)) {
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
fn line(ui: &mut egui::Ui, offer: &FieldFit, chosen: bool, current: bool) -> egui::Response {
    let mark = if current { "• " } else { "" };
    let main = format!("{mark}.{}", offer.path);
    let why;
    let (side, ink) = if offer.fits() {
        (offer.ty.as_str(), ui.visuals().text_color())
    } else {
        why = kit_i18n::message(offer.why());
        (why.as_str(), ui.visuals().weak_text_color())
    };
    list::two_columns(ui, chosen, (&main, side), ink, !offer.fits())
}

#[cfg(test)]
mod tests {
    use egui::Modifiers;
    use kit_i18n::Said;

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
    fn offers() -> Vec<FieldFit> {
        let offer = |path: &str, ty: &str, why: &str| FieldFit {
            path: path.to_owned(),
            ty: ty.to_owned(),
            refusal: (!why.is_empty()).then(|| labcraft_diagram::Refusal { code: "wire.type_mismatch", message: why.to_owned() }),
        };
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
        let wire = Intent::Say(Said::as_it_is(String::new()));
        FieldList::new("main".to_owned(), offers(), wire, current.to_owned(), Pos2::new(100.0, 100.0), None)
    }

    /// The fields that fit, in their order; "Show all" adds the others, which choosing writes nothing.
    #[test]
    fn it_shows_the_fields_that_fit_then_all() {
        let mut fields = list("");
        assert_eq!(
            fields.rows().iter().map(|&at| fields.offers.get(at).map_or("", |offer| offer.path.as_str())).collect::<Vec<_>>(),
            ["voltage", "low", "high"]
        );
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
        assert_eq!(fields.rows().iter().map(|&at| fields.offers.get(at).map_or("", |offer| offer.path.as_str())).collect::<Vec<_>>(), ["high"]);
    }
}
