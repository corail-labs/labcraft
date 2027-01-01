//! The panel of something to come (ide.md 6): its name marked Planned, what it will do, what does it today, with buttons
//! that work, a link to its issue, and a sketch, said to be one. It never promises a date.
//!
//! It is data: the host gives the texts, the buttons and the rows of the sketch, and turns what comes back into its own
//! commands. Nothing of a sketch can be clicked or has the keyboard: it is painted, and one sentence describes it to the
//! readers of the screen.

use egui::{Color32, Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind, Vec2, pos2, vec2};
use kit_i18n::{en, text, tf, tl};

use crate::icon::{self, Icon};
use crate::key::Hover;
use crate::prose;
use crate::start::cell;
use crate::theme::{RADIUS, Tokens};

/// A panel to come.
#[derive(Clone, Debug, PartialEq)]
pub struct Planned<'a> {
    pub icon: Icon,
    pub name: &'a str,
    /// What it will do, a sentence each.
    pub will: &'a [&'a str],
    /// What does it today, before the buttons; empty when they say it all.
    pub today: &'a str,
    pub ways: &'a [Way<'a>],
    /// Its issue on the web.
    pub link: &'a str,
    pub sketch: &'a Sketch<'a>,
}

/// A button for what works today.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Way<'a> {
    pub icon: Option<Icon>,
    pub name: &'a str,
    /// The key that does the same.
    pub key: Option<&'a str>,
    /// What it does, in a sentence.
    pub says: &'a str,
    /// Whether what it turns on and off is on; none for a button that only does something.
    pub on: Option<bool>,
    /// Why it cannot run now, for a button greyed.
    pub refused: Option<&'a str>,
}

/// What the panel will look like.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sketch<'a> {
    /// What the readers of the screen say of it.
    pub says: &'a str,
    pub rows: &'a [Row<'a>],
}

/// A row of a sketch. A width is a part of the row, from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Row<'a> {
    /// A field to type in, with its hint.
    Field(&'a str),
    /// A line of text, as wide as this.
    Line(f32),
    /// What someone said, at the end of the row, as wide as this.
    Said(f32),
    /// A dot, a name, and its value as a bar as wide as this.
    Value(&'a str, f32),
    /// A name over a detail, in a frame; `there` is false for one that is only possible.
    Card { name: &'a str, detail: &'a str, there: bool },
}

/// What the panel asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Asked {
    /// The button of this index of [`Planned::ways`], and where it is: a menu opens under it.
    Way(usize, Rect),
    /// Open [`Planned::link`] in the browser.
    Follow,
}

/// From this width, the sketch is beside the text.
const WIDE: f32 = 560.0;
/// Under this height, a panel has what works today beside what it will do, so that its buttons show without scrolling.
const LOW: f32 = 220.0;
/// From this width, a low panel has room for these two.
const WIDE_FOR_TWO: f32 = 420.0;
/// From this width, a low panel has the sketch beside the two.
const WIDE_FOR_THREE: f32 = 720.0;
/// The widest that the text and the sketch are, so that a sentence stays easy to read.
const WIDEST: f32 = 460.0;
/// The room between two columns.
const GAP: f32 = 24.0;
/// The room between the frame of a sketch and its rows.
const INSIDE: Vec2 = vec2(14.0, 18.0);
/// The room between two rows of a sketch.
const BETWEEN: f32 = 6.0;

/// Shows the panel in the whole of `ui`, whose margin is the host's.
pub fn show(ui: &mut egui::Ui, planned: &Planned<'_>) -> Option<Asked> {
    let mut asked = None;
    let low = ui.available_height() < LOW;
    egui::ScrollArea::vertical().id_salt(("kit-shell-planned", planned.link)).auto_shrink([false, false]).show(ui, |ui| {
        let width = ui.available_width();
        if width < if low { WIDE_FOR_TWO } else { WIDE } {
            will(ui, planned);
            ui.add_space(10.0);
            asked = today(ui, planned);
            ui.add_space(20.0);
            sketch(ui, planned.sketch, width.min(WIDEST));
            return;
        }
        let beside = !low || width >= WIDE_FOR_THREE;
        let columns = if low && beside { 3.0 } else { 2.0 };
        let wide = ((width - (columns - 1.0) * GAP) / columns).min(WIDEST);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            cell(ui, wide, |ui| {
                will(ui, planned);
                if !low {
                    ui.add_space(10.0);
                    asked = today(ui, planned);
                }
            });
            if low {
                cell(ui, wide, |ui| asked = today(ui, planned));
            }
            if beside {
                cell(ui, wide, |ui| {
                    // The pill of the sketch is on its frame.
                    ui.add_space(8.0);
                    sketch(ui, planned.sketch, wide);
                });
            }
        });
        if !beside {
            ui.add_space(20.0);
            sketch(ui, planned.sketch, width.min(WIDEST));
        }
    });
    asked
}

/// The name, and what the panel will do.
fn will(ui: &mut egui::Ui, planned: &Planned<'_>) {
    let tokens = Tokens::of(ui.ctx());
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
        icon::paint(ui, rect, planned.icon, tokens.text);
        ui.label(RichText::new(planned.name).heading().strong());
        pill(ui, tl!("Planned"));
    });
    ui.add_space(6.0);
    ui.label(tl!("What it will do:"));
    for will in planned.will {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let line = ui.text_style_height(&egui::TextStyle::Body);
            let (dot, _) = ui.allocate_exact_size(vec2(16.0, line), Sense::hover());
            ui.painter().circle_filled(pos2(dot.left() + 6.0, dot.center().y), 2.0, tokens.text);
            ui.add(egui::Label::new(*will).wrap());
        });
    }
}

/// What works today, its buttons, and the link.
fn today(ui: &mut egui::Ui, planned: &Planned<'_>) -> Option<Asked> {
    let mut asked = None;
    ui.label(RichText::new(tl!("Today")).strong());
    if !planned.today.is_empty() {
        ui.label(planned.today);
    }
    ui.add_space(2.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(6.0);
        for (at, way) in planned.ways.iter().enumerate() {
            asked = button(ui, way).map(|rect| Asked::Way(at, rect)).or(asked);
        }
    });
    ui.add_space(10.0);
    if prose::link(ui, tl!("Follow it on GitHub"), planned.link) {
        asked = Some(Asked::Follow);
    }
    asked
}

/// The button of what works today; where it is, when it was clicked.
fn button(ui: &mut egui::Ui, way: &Way<'_>) -> Option<Rect> {
    let image = way.icon.and_then(icon::image).map(|image| image.fit_to_exact_size(Vec2::splat(16.0)));
    let mut button = egui::Button::opt_image_and_text(image, Some(way.name.into())).image_tint_follows_text_color(true);
    if let Some(on) = way.on {
        button = button.selected(on);
    }
    let response = ui.add_enabled(way.refused.is_none(), button);
    match way.refused {
        Some(why) => {
            response.on_disabled_hover_text(why);
            None
        }
        None => {
            let response = Hover::new(way.name, way.key).says(way.says).on(response);
            response.clicked().then_some(response.rect)
        }
    }
}

/// A short word in a round frame.
fn pill(ui: &mut egui::Ui, word: &str) {
    let tokens = Tokens::of(ui.ctx());
    egui::Frame::new()
        .stroke(Stroke::new(1.0, tokens.border))
        .corner_radius(egui::CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(8, 1))
        .show(ui, |ui| ui.label(RichText::new(word).small().color(tokens.text_weak)));
}

/// The sketch, `width` wide: its rows in a dashed frame, and on the frame what it is.
fn sketch(ui: &mut egui::Ui, sketch: &Sketch<'_>, width: f32) {
    let tokens = Tokens::of(ui.ctx());
    let faint = tokens.text_weak.gamma_multiply(0.8);
    let title = ui.painter().layout_no_wrap(text(NOT_REAL).to_owned(), egui::TextStyle::Small.resolve(ui.style()), tokens.text_weak);
    let rows: f32 = sketch.rows.iter().map(|row| height(ui, row) + BETWEEN).sum();
    let size = vec2(width, title.size().y / 2.0 + 2.0 * INSIDE.y + rows - BETWEEN);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, tf!("A sketch, not the real panel: {says}", says = sketch.says)));
    if !ui.is_rect_visible(rect) {
        return;
    }
    dashed(ui, rect, 8.0, Stroke::new(1.5, tokens.border));
    let pill = title.size() + vec2(16.0, 4.0);
    // In the middle when the frame is hardly wider than it.
    let from = ((rect.width() - pill.x) / 2.0).clamp(0.0, INSIDE.x);
    let on_line = Rect::from_min_size(pos2(rect.left() + from, rect.top() - pill.y / 2.0), pill);
    ui.painter().rect(on_line, on_line.height() / 2.0, tokens.chrome, Stroke::new(1.0, tokens.border), StrokeKind::Inside);
    ui.painter().galley(on_line.center() - title.size() / 2.0, title.clone(), tokens.text_weak);
    let mut top = rect.top() + title.size().y / 2.0 + INSIDE.y;
    for (at, row) in sketch.rows.iter().enumerate() {
        let place = Rect::from_min_size(pos2(rect.left() + INSIDE.x, top), vec2(rect.width() - 2.0 * INSIDE.x, height(ui, row)));
        paint(ui, at, place, row, &tokens, faint);
        top = place.bottom() + BETWEEN;
    }
}

/// What a sketch says of itself.
const NOT_REAL: &str = en!("A sketch, not the real panel");
/// The height of a bar that stands for a text.
const BAR: f32 = 9.0;

fn height(ui: &egui::Ui, row: &Row<'_>) -> f32 {
    let of = |style: egui::TextStyle| ui.text_style_height(&style);
    match row {
        Row::Field(_) => of(egui::TextStyle::Body) + 10.0,
        Row::Line(_) => BAR + 4.0,
        Row::Said(_) => 2.0 * BAR + 6.0,
        Row::Value(..) => of(egui::TextStyle::Monospace) + 2.0,
        Row::Card { .. } => of(egui::TextStyle::Body) + of(egui::TextStyle::Small) + 14.0,
    }
}

/// Paints the row `at` of a sketch in `place`.
fn paint(ui: &egui::Ui, at: usize, place: Rect, row: &Row<'_>, tokens: &Tokens, faint: Color32) {
    let painter = ui.painter().with_clip_rect(place.intersect(ui.clip_rect()));
    let line = Stroke::new(1.0, tokens.border);
    let text = |at: Pos2, align: egui::Align2, text: &str, style: egui::TextStyle| {
        painter.text(at, align, text, style.resolve(ui.style()), faint);
    };
    let bar = |rect: Rect| {
        painter.rect_filled(rect, 3.0, tokens.border);
    };
    match *row {
        Row::Field(hint) => {
            painter.rect(place, f32::from(RADIUS), tokens.sunken, line, StrokeKind::Inside);
            text(place.left_center() + vec2(8.0, 0.0), egui::Align2::LEFT_CENTER, hint, egui::TextStyle::Body);
        }
        Row::Line(part) => bar(Rect::from_min_size(place.left_center() - vec2(0.0, BAR / 2.0), vec2(place.width() * part, BAR))),
        Row::Said(part) => bar(Rect::from_min_max(pos2(place.right() - place.width() * part, place.top()), place.max)),
        Row::Value(name, part) => {
            painter.circle_filled(place.left_center() + vec2(5.0, 0.0), 4.0, tokens.danger.gamma_multiply(0.6));
            text(place.left_center() + vec2(18.0, 0.0), egui::Align2::LEFT_CENTER, name, egui::TextStyle::Monospace);
            let wide = place.width() * part;
            bar(Rect::from_center_size(pos2(place.right() - wide / 2.0, place.center().y), vec2(wide, BAR)));
        }
        Row::Card { name, detail, there } => {
            if there {
                painter.rect_stroke(place, f32::from(RADIUS), line, StrokeKind::Inside);
            } else {
                dashed(ui, place.shrink(0.5), f32::from(RADIUS), line);
            }
            let laid = |text: &str, style: egui::TextStyle| {
                let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), style.resolve(ui.style()), faint);
                job.wrap = egui::text::TextWrapping::truncate_at_width(place.width() - 20.0);
                ui.painter().layout_job(job)
            };
            let (over, under) = (laid(name, egui::TextStyle::Body), laid(detail, egui::TextStyle::Small));
            if over.elided || under.elided {
                ui.interact(place, ui.scope_id().with(("card", at)), Sense::hover()).on_hover_text(format!("{name}\n{detail}"));
            }
            let lowest = place.bottom() - 6.0 - under.size().y;
            painter.galley(place.left_top() + vec2(10.0, 6.0), over, faint);
            painter.galley(pos2(place.left() + 10.0, lowest), under, faint);
        }
    }
}

/// A dashed frame with round corners.
fn dashed(ui: &egui::Ui, rect: Rect, radius: f32, stroke: Stroke) {
    const QUARTER: f32 = std::f32::consts::FRAC_PI_2;
    const STEPS: u8 = 4;
    let inside = rect.shrink(radius);
    // Clockwise from the left of the top line, each corner with the angle where its arc starts.
    let corners = [(inside.right_top(), 3.0), (inside.right_bottom(), 0.0), (inside.left_bottom(), 1.0), (inside.left_top(), 2.0)];
    let mut path: Vec<Pos2> = corners
        .into_iter()
        .flat_map(|(centre, quarters)| {
            let at = move |step: u8| centre + radius * Vec2::angled(QUARTER * (quarters + f32::from(step) / f32::from(STEPS)));
            (0..=STEPS).map(at)
        })
        .collect();
    path.extend(path.first().copied());
    ui.painter().extend(Shape::dashed_line(&path, stroke, 5.0, 4.0));
}
