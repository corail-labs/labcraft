//! The view `Block` of a tab (ide.md 3; decisions of the owner, 2026-11-20): the block of the function as its callers see
//! it, enlarged, where a drag moves a terminal or an edge; under it, the block at its real size in the light and the dark
//! theme, and the warnings of `check` on the block; beside it, what the commands of the block change (commands.md 9.4),
//! each value said to come from the mask of the library when the function does not write its own (spec 11.3). No command
//! of its own: each gesture sends one of `block.*`, one step of undo.

use std::sync::Arc;

use egui::{Color32, RichText};
use kit_i18n::{Said, en, tc, text, tf, tl, tn};
use kit_shell::behind::{self, Behind};
use kit_shell::lines;
use labcraft_diagram::{BlockFields, Drawing, MAX_PLACES, OutlineChoice, OwnBlock, style};
use labcraft_editor::sources::{clicked_elsewhere, in_front};
use labcraft_editor::{BlockIntent, BlockView, Theme, swatch};
use labcraft_types::{Diagnostic, Severity};
use serde_json::{Value, json};

/// The codes of `check` that speak of the block of a function (spec 11.1 to 11.4).
pub const BLOCK_CODES: [&str; 9] = ["LC5008", "LC5009", "LC5014", "LC5015", "LC5016", "LC5017", "LC5018", "LC5019", "LC0107"];

/// At most this many warnings under the block; the others are in `Problems`.
const MAX_SHOWN: usize = 8;

/// The width of the fields beside the block, and the least width of the view that holds both side by side.
const FIELDS_WIDTH: f32 = 250.0;
const SIDE_BY_SIDE: f32 = 560.0;

/// A colour of the block (spec 11.2), as its command names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    Color,
    Fill,
    Stroke,
}

impl Role {
    const ALL: [Role; 3] = [Role::Color, Role::Fill, Role::Stroke];

    fn word(self) -> &'static str {
        match self {
            Role::Color => "color",
            Role::Fill => "fill",
            Role::Stroke => "stroke",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Role::Color => en!("Colour"),
            Role::Fill => en!("Fill"),
            Role::Stroke => en!("Stroke"),
        }
    }

    fn command(self) -> &'static str {
        match self {
            Role::Color => "block.set_color",
            Role::Fill => "block.set_fill",
            Role::Stroke => "block.set_stroke",
        }
    }

    fn of(self, fields: &BlockFields) -> Option<&String> {
        match self {
            Role::Color => fields.color.as_ref(),
            Role::Fill => fields.fill.as_ref(),
            Role::Stroke => fields.stroke.as_ref(),
        }
    }
}

/// A colour being chosen: written when its picker closes, so that a drag in the picker is one step of undo.
struct Picking {
    role: Role,
    colour: Color32,
    changed: bool,
}

impl BlockPane {
    /// A size or a colour is being typed, dragged or picked, and not written yet (the gesture lock, architecture 12.5).
    pub fn typing(&self) -> bool {
        self.top.value.is_some() || self.left.value.is_some() || self.picking.as_ref().is_some_and(|picking| picking.changed)
    }

    /// After each pass of the window: a view that something else replaced drops the size and the colour that it held, which no
    /// field shows any more (ide.md 2). One pass without it is not enough: the dock can lay out and draw no pane.
    pub fn drop_unseen(&mut self) {
        if self.unseen > 1 {
            (self.top, self.left, self.picking) = (Sizing::default(), Sizing::default(), None);
        }
        self.unseen = self.unseen.saturating_add(1);
    }
}

/// What the view of a function keeps between two frames.
#[derive(Default)]
pub struct BlockPane {
    view: BlockView,
    picking: Option<Picking>,
    top: Sizing,
    left: Sizing,
    /// The passes of the window since the one that drew the view last.
    unseen: u8,
}

/// A size in its field.
#[derive(Default)]
struct Sizing {
    /// Being typed or dragged: sent when the field lets go.
    value: Option<u32>,
    /// A dialog took the keyboard from the field, which has it again once the dialog is closed (ide.md 2).
    shut_out: bool,
    /// As the block was last drawn.
    shown: Option<u32>,
}

/// What the view asks for: a command of the block, without its `file`, which the host adds; or what to say.
pub enum Asked {
    Command(&'static str, Value),
    Say(Said),
}

pub(crate) fn hex(colour: Color32) -> String {
    style::written(u32::from_be_bytes([0, colour.r(), colour.g(), colour.b()]))
}

/// The warnings of the block, of its file and of the manifest of its library.
pub fn diagnostics_of<'a>(all: &'a [Diagnostic], file: &str, manifest: &str) -> Vec<&'a Diagnostic> {
    all.iter()
        .filter(|diagnostic| BLOCK_CODES.contains(&diagnostic.code().as_str()))
        .filter(|diagnostic| diagnostic.file == file || diagnostic.file == manifest)
        .collect()
}

impl BlockPane {
    /// The view, in the room of `ui`: the block of `drawing` ([`Drawing::block`]) and its sizes, its colours and its
    /// warnings.
    pub fn show(&mut self, ui: &mut egui::Ui, drawing: &Arc<Drawing>, theme: Theme, diagnostics: &[&Diagnostic]) -> Vec<Asked> {
        let mut asked = Vec::new();
        let Some(own) = drawing.block.as_deref() else { return asked };
        self.unseen = 0;
        if ui.available_width() >= SIDE_BY_SIDE {
            ui.horizontal_top(|ui| {
                let height = ui.available_height();
                let width = ui.available_width() - FIELDS_WIDTH - 16.0;
                ui.allocate_ui(egui::vec2(width, height), |ui| {
                    ui.vertical(|ui| self.preview(ui, drawing, own, theme, diagnostics, &mut asked));
                });
                ui.separator();
                ui.allocate_ui(egui::vec2(FIELDS_WIDTH, height), |ui| {
                    ui.vertical(|ui| {
                        egui::ScrollArea::vertical().id_salt("ide-block-fields").show(ui, |ui| self.fields(ui, own, &mut asked));
                    });
                });
            });
        } else {
            egui::ScrollArea::vertical().id_salt("ide-block-narrow").auto_shrink([false, false]).show(ui, |ui| {
                let room = (ui.available_height() * 0.5).max(160.0);
                ui.allocate_ui(egui::vec2(ui.available_width(), room + 120.0), |ui| {
                    ui.vertical(|ui| self.preview(ui, drawing, own, theme, diagnostics, &mut asked));
                });
                ui.separator();
                self.fields(ui, own, &mut asked);
            });
        }
        asked
    }

    /// The block as the canvas paints it (`appearance.whole_pixels`).
    pub fn set_whole_pixels(&mut self, on: bool) {
        self.view.set_whole_pixels(on);
    }

    /// The block enlarged, then at its real size in both themes, then its warnings.
    fn preview(
        &mut self,
        ui: &mut egui::Ui,
        drawing: &Arc<Drawing>,
        own: &OwnBlock,
        theme: Theme,
        diagnostics: &[&Diagnostic],
        asked: &mut Vec<Asked>,
    ) {
        let real = own.drawing.height as f32 / 100.0 + 28.0;
        let warnings = (diagnostics.len().min(MAX_SHOWN) as f32 + 1.0) * 18.0;
        let room = (ui.available_height() - real - warnings).max(80.0);
        ui.allocate_ui(egui::vec2(ui.available_width(), room), |ui| {
            for intent in self.view.show(ui, drawing, theme, own.fixed.is_empty()) {
                asked.push(match intent {
                    BlockIntent::Terminal { terminal, side, place } => {
                        Asked::Command("block.set_terminal", json!({ "terminal": terminal, "side": side, "place": place }))
                    }
                    BlockIntent::Size { top, left } => {
                        let mut params = serde_json::Map::new();
                        if let Some(top) = top {
                            params.insert("top".to_owned(), json!(top));
                        }
                        if let Some(left) = left {
                            params.insert("left".to_owned(), json!(left));
                        }
                        Asked::Command("block.set_size", Value::Object(params))
                    }
                    BlockIntent::Say(text) => Asked::Say(text),
                });
            }
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new(tl!("Real size")).weak());
            for (theme, name) in [(Theme::Light, tl!("Light theme")), (Theme::Dark, tl!("Dark theme"))] {
                ui.add_space(12.0);
                if let Some(response) = self.view.real_size(ui, drawing, theme) {
                    response.on_hover_text(name);
                }
            }
        });
        for diagnostic in diagnostics.iter().take(MAX_SHOWN) {
            let colour = if diagnostic.severity() == Severity::Error { ui.visuals().error_fg_color } else { ui.visuals().warn_fg_color };
            ui.label(
                RichText::new(format!("{} {}  {}", diagnostic.severity().as_str(), diagnostic.code().as_str(), diagnostic.message)).color(colour),
            );
        }
        if diagnostics.len() > MAX_SHOWN {
            let more = tn!(diagnostics.len() - MAX_SHOWN, "{n} more in {problems}", "{n} more in {problems}", problems = tl!("Problems"));
            ui.label(RichText::new(more).weak());
        }
    }

    /// What the commands of the block change, each value with where it comes from.
    fn fields(&mut self, ui: &mut egui::Ui, own: &OwnBlock, asked: &mut Vec<Asked>) {
        let (written, mask) = (&own.written, &own.mask);
        let from_mask = if own.library.is_empty() {
            tl!("from the mask of its library").to_owned()
        } else {
            tf!("from the mask of {library}", library = own.library)
        };
        if !own.fixed.is_empty() {
            ui.label(RichText::new(kit_i18n::message(&own.fixed)).color(ui.visuals().warn_fg_color));
            ui.add_space(6.0);
        }
        ui.add_enabled_ui(own.fixed.is_empty(), |ui| {
            egui::Grid::new("ide-block-grid").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                self.outline_row(ui, written, mask, asked);
                ui.end_row();
                band_row(ui, own, asked);
                ui.end_row();
                if let Some(top) = size_row(ui, (tl!("Top"), &mut self.top), own.top, written.top, own.least.0.max(1)) {
                    asked.push(Asked::Command("block.set_size", json!({ "top": top })));
                }
                ui.end_row();
                if let Some(left) = size_row(ui, (tl!("Left"), &mut self.left), own.left, written.left, own.least.1) {
                    asked.push(Asked::Command("block.set_size", json!({ "left": left })));
                }
                ui.end_row();
                for role in Role::ALL {
                    self.colour_row(ui, role, (written, mask), asked);
                    ui.end_row();
                }
            });
            // Where an inherited value comes from, once for the fields that say "mask".
            let inherits = (written.band.is_none() && mask.band.is_some())
                || (written.outline.is_none() && mask.outline.is_some())
                || Role::ALL.iter().any(|role| role.of(written).is_none() && role.of(mask).is_some());
            if inherits {
                ui.label(RichText::new(format!("\u{2022} {from_mask}")).weak());
            }
            ui.add_space(8.0);
            let removes = tl!("Removes the `terminals` and `outline` sections (block.reset)");
            if ui.button(tl!("Reset the block")).on_hover_text(removes).clicked() {
                asked.push(Asked::Command("block.reset", json!({})));
            }
        });
    }

    fn outline_row(&mut self, ui: &mut egui::Ui, written: &BlockFields, mask: &BlockFields, asked: &mut Vec<Asked>) {
        ui.label(tl!("Outline"));
        let follow = if mask.outline.is_some() { tl!("\u{2022} Mask") } else { tl!("Ordinary") };
        let shown = match &written.outline {
            None => follow.to_owned(),
            Some(OutlineChoice::Template(name)) if name == "d" => "D".to_owned(),
            Some(OutlineChoice::Template(name)) if name == "primitive" => tl!("Primitive").to_owned(),
            Some(OutlineChoice::Template(name)) if name == "block" => tl!("Ordinary").to_owned(),
            Some(OutlineChoice::Template(name)) => format!("template {name}"),
            Some(OutlineChoice::Path) => tl!("Drawn in the text").to_owned(),
        };
        let mut chosen: Option<Option<&str>> = None;
        egui::ComboBox::from_id_salt("ide-block-outline").selected_text(shown).width(150.0).show_ui(ui, |ui| {
            if ui.selectable_label(written.outline.is_none(), follow).clicked() {
                chosen = Some(None);
            }
            // Under a mask with an outline, the ordinary block is written as `template block` (11.4).
            if mask.outline.is_some()
                && ui.selectable_label(written.outline == Some(OutlineChoice::Template("block".to_owned())), tl!("Ordinary")).clicked()
            {
                chosen = Some(Some("template block"));
            }
            if ui.selectable_label(written.outline == Some(OutlineChoice::Template("d".to_owned())), "D").clicked() {
                chosen = Some(Some("template d"));
            }
            if ui.selectable_label(written.outline == Some(OutlineChoice::Template("primitive".to_owned())), tl!("Primitive")).clicked() {
                chosen = Some(Some("template primitive"));
            }
            if written.outline == Some(OutlineChoice::Path) {
                ui.add_enabled(false, egui::Button::selectable(true, tl!("Drawn in the text")));
            }
        });
        if let Some(outline) = chosen {
            asked.push(Asked::Command("block.set_outline", json!({ "outline": outline })));
        }
    }

    /// A colour: a swatch of the one in force, which opens a picker; "None" removes the line.
    fn colour_row(&mut self, ui: &mut egui::Ui, role: Role, (written, mask): (&BlockFields, &BlockFields), asked: &mut Vec<Asked>) {
        ui.label(text(role.label()));
        let own = role.of(written);
        let inherited = role.of(mask).filter(|_| own.is_none());
        let shown = own.or(inherited);
        let picking = self.picking.as_ref().filter(|picking| picking.role == role);
        let colour = picking.map(|picking| picking.colour).or_else(|| shown.and_then(|hex| swatch(hex)));
        let response = ui
            .horizontal(|ui| {
                let response = swatch_of(ui, colour);
                let text = match (own, inherited) {
                    (Some(hex), _) => RichText::new(hex),
                    (None, Some(hex)) => RichText::new(format!("{hex} \u{2022}")).weak(),
                    (None, None) => RichText::new(tl!("none")).weak(),
                };
                ui.label(text);
                response
            })
            .inner
            .on_hover_text(tf!("`{role}` of the `terminals` section (spec 11.2)", role = role.word()));
        let open = self.picking.as_ref().is_some_and(|picking| picking.role == role);
        if response.clicked() && !open {
            if let Some(before) = self.picking.take().filter(|before| before.changed) {
                asked.push(Asked::Command(before.role.command(), json!({ before.role.word(): hex(before.colour) })));
            }
            self.picking = Some(Picking { role, colour: colour.unwrap_or(FIRST_COLOUR), changed: false });
        }
        let Some(picking) = self.picking.as_mut().filter(|picking| picking.role == role) else { return };
        let id = ui.make_persistent_id(("ide-block-picker", role.word()));
        let removes = own.map(|_| if role.of(mask).is_some() { tl!("Follow the mask") } else { tc!("a mask", "None") });
        if let Picked::Closed(chosen) = picker(ui, id, &response, open, (&mut picking.colour, &mut picking.changed), removes) {
            if let Some(colour) = chosen {
                asked.push(Asked::Command(role.command(), json!({ role.word(): colour })));
            }
            self.picking = None;
        }
    }
}

/// The colour that a picker starts from, where none is written.
pub(crate) const FIRST_COLOUR: Color32 = Color32::from_rgb(0x64, 0x74, 0x8B);

/// A swatch of `colour`, crossed when there is none: a click opens its [`picker`].
pub(crate) fn swatch_of(ui: &mut egui::Ui, colour: Option<Color32>) -> egui::Response {
    let (area, response) = ui.allocate_exact_size(egui::vec2(36.0, 18.0), egui::Sense::click());
    let stroke = ui.visuals().widgets.inactive.fg_stroke;
    match colour {
        Some(colour) => {
            ui.painter().rect_filled(area, 3.0, colour);
        }
        None => {
            ui.painter().line_segment([area.left_bottom(), area.right_top()], stroke);
        }
    }
    ui.painter().rect_stroke(area, 3.0, stroke, egui::StrokeKind::Inside);
    response
}

/// What a [`picker`] did in this frame.
pub(crate) enum Picked {
    Open,
    /// It closes: with the colour to write, none to remove it; with nothing when nothing changed.
    Closed(Option<Option<String>>),
}

/// The picker of a colour, under its `swatch`, `was_open` before this frame: what it changes is written when it closes, and Escape
/// leaves it as it was. `removes`: the button that takes the colour out, when one is written.
pub(crate) fn picker(
    ui: &egui::Ui,
    id: egui::Id,
    swatch: &egui::Response,
    was_open: bool,
    (colour, changed): (&mut Color32, &mut bool),
    removes: Option<&str>,
) -> Picked {
    let mut close = false;
    let mut remove = false;
    let area = egui::Area::new(id).order(egui::Order::Foreground).fixed_pos(swatch.rect.left_bottom() + egui::vec2(0.0, 4.0)).show(ui.ctx(), |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            if egui::color_picker::color_picker_color32(ui, colour, egui::color_picker::Alpha::Opaque) {
                *changed = true;
            }
            ui.horizontal(|ui| {
                ui.label(hex(*colour));
                if ui.button(tl!("Done")).clicked() {
                    close = true;
                }
                if let Some(removes) = removes
                    && ui.button(removes).clicked()
                {
                    remove = true;
                }
            });
        });
    });
    let swatch_again = was_open && swatch.clicked();
    let on_the_swatch = ui.ctx().input(|input| input.pointer.interact_pos().is_some_and(|at| swatch.rect.contains(at)));
    let elsewhere = clicked_elsewhere(ui.ctx(), &area.response) && !on_the_swatch;
    // Behind a dialog, Escape is the dialog's.
    let escape = in_front(ui.ctx(), area.response.layer_id) && ui.ctx().input(|input| input.key_pressed(egui::Key::Escape));
    if remove {
        Picked::Closed(Some(None))
    } else if close || swatch_again || elsewhere || escape {
        Picked::Closed((*changed && !escape).then(|| Some(hex(*colour))))
    } else {
        Picked::Open
    }
}

/// The band: its place, or the mask's; none for the root library, whose functions have no band (11.2).
fn band_row(ui: &mut egui::Ui, own: &OwnBlock, asked: &mut Vec<Asked>) {
    ui.label(tl!("Band"));
    let (written, mask) = (&own.written, &own.mask);
    let follow = match &mask.band {
        Some(place) => format!("\u{2022} {}", band_name(place)),
        None => tl!("Default (inside)").to_owned(),
    };
    let shown = written.band.as_deref().map_or_else(|| follow.clone(), band_name);
    let mut chosen: Option<Option<&str>> = None;
    ui.add_enabled_ui(!own.library.is_empty(), |ui| {
        egui::ComboBox::from_id_salt("ide-block-band").selected_text(shown).width(150.0).show_ui(ui, |ui| {
            if ui.selectable_label(written.band.is_none(), &follow).clicked() {
                chosen = Some(None);
            }
            for place in ["hidden", "inside", "above"] {
                if ui.selectable_label(written.band.as_deref() == Some(place), band_name(place)).clicked() {
                    chosen = Some(Some(place));
                }
            }
        })
    })
    .response
    .on_disabled_hover_text(tl!("A function of the root library, or of a library of primitives, has no band (spec 11.2)"));
    if let Some(band) = chosen {
        asked.push(Asked::Command("block.set_band", json!({ "band": band })));
    }
}

/// A place of the band, as the list names it.
fn band_name(place: &str) -> String {
    match place {
        "hidden" => tl!("Hidden").to_owned(),
        "inside" => tl!("Inside").to_owned(),
        "above" => tl!("Above").to_owned(),
        other => capital(other),
    }
}

pub(crate) fn capital(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

/// A size: its value as drawn, written or not, sent when its field lets go; "Auto" removes it.
fn size_row(ui: &mut egui::Ui, (label, editing): (&str, &mut Sizing), shown: u32, written: Option<u32>, least: u32) -> Option<Option<u32>> {
    ui.label(label);
    let mut sent = None;
    ui.horizontal(|ui| {
        let mut value = editing.value.unwrap_or(shown);
        // The id that egui gives the field.
        let id = ui.next_auto_id();
        // A number left as it was takes a new one by itself, but keeps the selection of the old one, which may be shorter.
        if editing.shown.replace(shown).is_some_and(|before| before != shown) && editing.value.is_none() {
            Behind::default().select_all(ui, id, &shown.to_string());
        }
        let field = egui::DragValue::new(&mut value).range(least..=MAX_PLACES).suffix(tl!(" places"));
        let mut let_go = false;
        if editing.shut_out {
            // Drawn without the keyboard, the field would drop its text and its selection: another one shows its number
            // meanwhile.
            ui.push_id("behind a dialog", |ui| ui.add(field));
            if in_front(ui.ctx(), ui.layer_id()) {
                editing.shut_out = false;
                let_go = behind::taken(ui);
                if !let_go {
                    lines::focus(ui, id);
                }
            }
        } else {
            let response = ui.add(field);
            if response.changed() {
                editing.value = Some(value);
            }
            editing.shut_out = behind::shut_out(ui, response.id);
            if response.lost_focus() && !editing.shut_out && ui.input(|input| input.key_pressed(egui::Key::Escape)) {
                editing.value = None;
            }
            let ended = response.drag_stopped() || response.lost_focus() || (response.changed() && !response.dragged() && !response.has_focus());
            let_go = ended && !editing.shut_out;
        }
        if let_go && let Some(value) = editing.value.take().filter(|value| *value != shown || written.is_none()) {
            sent = Some(Some(value));
        }
        match written {
            Some(_) => {
                let removes = tl!("Removes the size: the block takes the size of notation 3.2");
                if ui.small_button(tl!("Auto")).on_hover_text(removes).clicked() {
                    sent = Some(None);
                }
            }
            None => {
                ui.label(RichText::new(tl!("auto")).weak());
            }
        }
    });
    sent
}
