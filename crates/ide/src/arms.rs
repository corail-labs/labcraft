//! The arms of an `events` from a list (notation 2.7): what "Add arm…" and the `+` after its tabs open. The controls, the
//! element parameters and the notifiers that have no arm yet, then `timeout 1 s`, each the arm it writes, worked out by the
//! canvas ([`labcraft_editor::sources`]); then "Type it…", the field of notation 2.6. The list is that of quick insertion.

use egui::{Align2, FontId, Key, Modifiers, Pos2, Rect, RichText, TextStyle, TextWrapMode, Vec2, WidgetText};
use labcraft_editor::Theme;
use labcraft_editor::sources::{Group, Offer, bare};

use crate::list::{self, MOST, Popup, ROW, TITLE};

const WIDTH: f32 = 320.0;

/// The rows drawn at most *(proposed)*, as the other lists: the search narrows them.
const SHOWN: usize = 200;

/// The list, open on the `events` `structure` of a function.
pub struct ArmList {
    pub function: String,
    pub structure: String,
    /// The canvas that had the keyboard, which gets it back when the list closes.
    pub canvas: Option<egui::Id>,
    /// The `+` that it opens beside, on the screen.
    beside: Rect,
    offers: Vec<Offer>,
    query: String,
    /// The line chosen: an offer among those that the search keeps, then "Type it…".
    chosen: usize,
    focused: bool,
}

/// What the list says after a frame.
#[derive(Debug, PartialEq)]
pub enum Closed {
    Open,
    Cancelled,
    /// The arm chosen, as `structure.add_arm` takes it.
    Picked(String),
    /// "Type it…": the field opens with what was searched.
    Typed(String),
}

/// The title of a group of the list, at rest.
fn title_of(group: Group) -> &'static str {
    match group {
        Group::Control => "Controls",
        Group::Parameter => "Element parameters",
        Group::Notifier => "Notifiers",
        Group::Timeout => "Time",
    }
}

impl ArmList {
    pub fn new(function: String, structure: String, offers: Vec<Offer>, beside: Rect, canvas: Option<egui::Id>) -> ArmList {
        ArmList { function, structure, canvas, beside, offers, query: String::new(), chosen: 0, focused: false }
    }

    /// The offers whose source has in its name that of the source searched, whatever its case, in their order.
    fn rows(&self) -> Vec<Offer> {
        let query = self.query.to_lowercase();
        self.offers.iter().filter(|offer| bare(&offer.arm).to_lowercase().contains(bare(&query))).take(SHOWN).cloned().collect()
    }

    /// The line that a search chooses: the first; but "Type it…" when it says more than a source, as `quit(asked)` or
    /// `timeout 5 s` do, and no line writes that arm.
    fn first(&self) -> usize {
        let (query, rows) = (self.query.trim(), self.rows());
        if bare(query) == query || rows.is_empty() { 0 } else { rows.iter().position(|offer| offer.arm == query).unwrap_or(rows.len()) }
    }

    /// How high its rows are at rest.
    fn height(&self) -> f32 {
        let titles = self.offers.chunk_by(|a, b| a.group == b.group).count();
        (self.offers.len().max(1) as f32 * ROW + titles as f32 * TITLE).min(MOST)
    }

    /// Draws the list. The arrows move in it, Enter adds the arm, Escape or a click elsewhere closes it.
    pub fn show(&mut self, ctx: &egui::Context, theme: Theme) -> Closed {
        let key = |key: Key| ctx.input_mut(|input| input.consume_key(Modifiers::NONE, key));
        let (down, up, enter, escape) = (key(Key::ArrowDown), key(Key::ArrowUp), key(Key::Enter), key(Key::Escape));
        if escape {
            return Closed::Cancelled;
        }
        let rows = self.rows();
        self.chosen = list::step(self.chosen, rows.len() + 1, (down, up));
        let (chosen, rest) = (self.chosen, self.query.trim().is_empty());
        let height = self.height();
        let popup = Popup {
            id: "labcraft-events-arms",
            beside: self.beside,
            width: WIDTH,
            least: height,
            most: height,
            hint: "What the arm waits on",
            foot: Some(("Type it…", None, chosen == rows.len())),
            keys: "Enter add   Esc close",
        };
        let mut clicked = None;
        let shown = popup.show(ctx, &mut self.query, &mut self.focused, |ui| {
            let mut group = None;
            for (at, offer) in rows.iter().enumerate() {
                if rest && group.replace(offer.group) != Some(offer.group) {
                    list::title(ui, title_of(offer.group));
                }
                let response = line(ui, offer, at == chosen, theme);
                if at == chosen && (down || up) {
                    response.scroll_to_me(None);
                }
                if response.clicked() {
                    clicked = Some(at);
                }
            }
            if rows.is_empty() {
                let text = if rest { "No control or notifier without an arm" } else { "Nothing matches" };
                ui.label(RichText::new(text).weak());
            }
        });
        if shown.typed {
            self.chosen = self.first();
        }
        if shown.foot {
            clicked = Some(rows.len());
        }
        match clicked.or(enter.then_some(chosen)) {
            Some(at) => match rows.get(at) {
                Some(offer) => Closed::Picked(offer.arm.clone()),
                None => Closed::Typed(self.query.trim().to_owned()),
            },
            None if shown.elsewhere => Closed::Cancelled,
            None => Closed::Open,
        }
    }
}

/// A row: the arm, a notifier in the colour of channels, as its tab (notation 5.3), and what its source is.
fn line(ui: &mut egui::Ui, offer: &Offer, chosen: bool, theme: Theme) -> egui::Response {
    let (rect, response) = list::row(ui, chosen, &offer.arm);
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let cut =
        |ui: &egui::Ui, text: RichText, room: f32| WidgetText::from(text).into_galley(ui, Some(TextWrapMode::Truncate), room, TextStyle::Monospace);
    let of = cut(ui, RichText::new(&offer.of).font(FontId::proportional(11.0)), rect.width() * 0.5);
    let right = Align2::RIGHT_CENTER.anchor_size(Pos2::new(rect.max.x - 8.0, rect.center().y), of.size());
    let arm = cut(ui, RichText::new(&offer.arm).monospace().size(13.0), right.min.x - rect.min.x - 20.0);
    let colour = if offer.group == Group::Notifier && !chosen { theme.color("wire.channel") } else { ui.visuals().text_color() };
    let whole = arm.elided || of.elided;
    ui.painter().galley(right.min, of, ui.visuals().weak_text_color());
    ui.painter().galley(Pos2::new(rect.min.x + 12.0, rect.center().y) - Vec2::new(0.0, arm.size().y / 2.0), arm, colour);
    if whole { response.on_hover_text(format!("{}  {}", offer.arm, offer.of)) } else { response }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame of `list` in a window of 800 × 600, with these keys pressed: what it says, and where it is.
    fn frame(ctx: &egui::Context, list: &mut ArmList, keys: &[Key]) -> (Closed, egui::Rect) {
        let press = |&key: &Key| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE };
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
            events: keys.iter().map(press).collect(),
            ..Default::default()
        };
        let mut closed = Closed::Open;
        ctx.run_pass(input, |ctx| closed = list.show(ctx, Theme::Light)).drop_without_applying_deltas();
        let area = ctx.memory(|memory| memory.area_rect(egui::Id::unique("labcraft-events-arms")));
        (closed, area.expect("the list is drawn"))
    }

    /// A list beside a button whose corner is at `corner`.
    fn list(corner: Pos2) -> ArmList {
        let offer = |arm: &str, group| Offer { arm: arm.to_owned(), group, of: String::new() };
        let offers = vec![offer("stop", Group::Control), offer("timeout 1 s", Group::Timeout)];
        ArmList::new("main".to_owned(), "seen".to_owned(), offers, Rect::from_min_size(corner, Vec2::splat(18.0)), None)
    }

    /// An arrow on the frame after the one that opened it goes down the list, and the search keeps the keyboard (#667).
    #[test]
    fn the_arrows_work_from_the_frame_after_it_opens() {
        let (ctx, mut list) = (egui::Context::default(), list(Pos2::new(100.0, 100.0)));
        frame(&ctx, &mut list, &[]);
        let field = ctx.memory(|memory| memory.focused());
        assert_eq!(frame(&ctx, &mut list, &[Key::ArrowDown, Key::Enter]).0, Closed::Picked("timeout 1 s".to_owned()));
        assert!(field.is_some() && ctx.memory(|memory| memory.focused()) == field);
        assert_eq!(frame(&ctx, &mut list, &[Key::ArrowDown, Key::Enter]).0, Closed::Typed(String::new()));
        assert_eq!(frame(&ctx, &mut list, &[Key::Escape]).0, Closed::Cancelled);
    }

    /// Under its button when its lines hold there, else over it, never on it, no higher than they need.
    #[test]
    fn it_opens_upward_near_the_bottom_at_the_height_of_its_lines() {
        for (y, upward) in [(100.0, false), (560.0, true)] {
            let (ctx, mut list) = (egui::Context::default(), list(Pos2::new(100.0, y)));
            let mut area = egui::Rect::NOTHING;
            for _ in 0..3 {
                area = frame(&ctx, &mut list, &[]).1;
            }
            assert!(area.height() < 200.0, "{area:?}");
            assert!(if upward { area.max.y <= y } else { area.min.y >= y + 18.0 }, "{area:?} from {y}");
        }
    }

    /// The search reads the name of the source alone: neither the value that a line binds nor the one typed. More than a
    /// name typed goes to "Type it…", unless a line writes that arm.
    #[test]
    fn the_search_matches_the_name_of_the_source() {
        let offers = ["gain(x)", "exit(x)", "stop", "timeout 1 s"].map(|arm| Offer { arm: arm.to_owned(), group: Group::Control, of: String::new() });
        let mut list = ArmList::new("main".to_owned(), "seen".to_owned(), offers.into(), Rect::ZERO, None);
        let mut search = |query: &str| {
            query.clone_into(&mut list.query);
            (list.rows().into_iter().map(|offer| offer.arm).collect::<Vec<_>>().join(", "), list.first())
        };
        assert_eq!(search("x"), ("exit(x)".to_owned(), 0));
        assert_eq!(search("GA"), ("gain(x)".to_owned(), 0));
        assert_eq!(search("gain(volts)"), ("gain(x)".to_owned(), 1));
        assert_eq!(search("gain(x)"), ("gain(x)".to_owned(), 0));
        assert_eq!(search("time"), ("timeout 1 s".to_owned(), 0));
        assert_eq!(search("timeout 5 s"), ("timeout 1 s".to_owned(), 1));
        assert_eq!(search("nothing"), (String::new(), 0));
    }
}
