//! A field of a struct (notation 2.7, "A field of a struct"; acceptance-0.8.0.md, scenario 7; #276). The struct is the
//! `Step` of `examples/Step.lct`, whose three `f64[V]` fit an input of `f64[V]` and whose two texts do not (spec 3.3); the
//! `Limit` of these tests has one `f64[V]`. What is expected is worked out by hand from notation 2.7: several fields
//! that fit open the list, one is wired at once from its path, a click on the pill of a field opens the list again with
//! `replace` and no route, so that the route is kept; "Take a field ▸" starts a wire judged by the type of the field.

use super::*;
use labcraft_diagram::{FieldFit, Refusal};

const STEP: &str =
    "labcraft 1\n\ntype Step = struct {\n    name: string,\n    route: string,\n    voltage: f64[V],\n    low: f64[V],\n    high: f64[V],\n}\n";

const LIMIT: &str = "labcraft 1\n\ntype Limit = struct {\n    name: string,\n    high: f64[V],\n}\n";

const MAIN: &str = "labcraft 1\n\nuse core\n\nfn main(step: Step, limit: Limit, volts: f64[V]) -> (under: bool, over: bool) {\n    \
                    under = core.lt(volts, ?)\n    over = core.gt(volts, step.low)\n}\n";

fn canvas() -> (egui::Context, Canvas, Arc<Drawing>) {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let view = ViewState { fields: true, ..ViewState::default() };
    let drawing = drawing_of(&[("main.lcf", MAIN), ("Step.lct", STEP), ("Limit.lct", LIMIT)], &view);
    canvas.set_drawing(drawing.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &Shown::default());
    (ctx, canvas, drawing)
}

fn tap(ctx: &egui::Context, canvas: &mut Canvas, at: Pos2, time: f64) -> Vec<Intent> {
    click_with(ctx, canvas, at, time, egui::Modifiers::NONE, &Shown::default()).1
}

fn offer(path: &str, ty: &str, why: &str) -> FieldFit {
    let refusal = (!why.is_empty()).then(|| Refusal { code: "wire.type_mismatch", message: why.to_owned() });
    FieldFit { path: path.to_owned(), ty: ty.to_owned(), refusal }
}

/// The fields of a `Step` offered to an input of `f64[V]`, those that do not fit refused with `why`.
fn step_offers(why: &str) -> Vec<FieldFit> {
    vec![
        offer("name", "string", why),
        offer("route", "string", why),
        offer("voltage", "f64[V]", ""),
        offer("low", "f64[V]", ""),
        offer("high", "f64[V]", ""),
    ]
}

/// Scenario 7, 1: a wire of `step` on an input of `f64[V]` offers `.voltage`, `.low` and `.high`, the list of the fields
/// with the wire from the value; nothing is written yet.
#[test]
fn a_struct_on_an_input_where_several_fields_fit_opens_the_list() {
    let (ctx, mut canvas, drawing) = canvas();
    tap(&ctx, &mut canvas, port_of(&drawing, "step", false), 1.0);
    let intents = tap(&ctx, &mut canvas, port_of(&drawing, "under.b", true), 2.0);
    // `under.b` takes the type of `volts`, which settles the variable of `core.lt`: the refusal names it.
    let offers = step_offers("`string` where `f64[V]` is expected");
    let expected = Intent::ListFields { offers: offers.clone(), wire: Box::new(wiring_of("step", "under.b", false)), current: String::new() };
    assert_eq!(intents, vec![expected]);
    assert_eq!(offers.iter().filter(|offer| offer.fits()).map(|offer| offer.path.as_str()).collect::<Vec<_>>(), ["voltage", "low", "high"]);
}

/// When one field alone fits, it is written with no list: `wire.connect` from `limit.high`.
#[test]
fn one_field_that_fits_is_wired_at_once() {
    let (ctx, mut canvas, drawing) = canvas();
    tap(&ctx, &mut canvas, port_of(&drawing, "limit", false), 1.0);
    let intents = tap(&ctx, &mut canvas, port_of(&drawing, "under.b", true), 2.0);
    assert_eq!(intents, vec![wiring_of("limit.high", "under.b", false)]);
}

/// Scenario 7, 3: a click on the pill `.low` opens the list again, `.low` chosen; the field picked replaces it, with no
/// route, so that the entry of the wire stays (commands.md 9.11).
#[test]
fn a_click_on_the_pill_of_a_field_opens_the_list_again() {
    let (ctx, mut canvas, drawing) = canvas();
    let input = drawing.ports.iter().find(|port| port.input && port.name == "over.b").unwrap();
    assert_eq!(input.field, "low");
    let (x, y, width, height) = input.pill.unwrap();
    let pill = Pos2::new((x + width / 2) as f32, (y + height / 2) as f32) / 100.0;
    let intents = tap(&ctx, &mut canvas, pill, 1.0);
    let offers = step_offers("`string` where `f64[V]` is expected");
    let expected = Intent::ListFields { offers, wire: Box::new(wiring_of("step", "over.b", true)), current: "low".to_owned() };
    assert_eq!(intents, vec![expected]);
    assert_eq!(crate::paths::with_field(wiring_of("step", "over.b", true), "high"), wiring_of("step.high", "over.b", true));
}

/// "Take a field ▸": a wire from `.high` of `step`, which an input of `f64[V]` takes, and which writes the path; one from
/// `.name` is refused there, as a text is.
#[test]
fn a_wire_from_a_field_is_judged_by_its_type() {
    let (_, _, drawing) = canvas();
    let from = drawing.ports.iter().position(|port| !port.input && port.name == "step").unwrap();
    let to = drawing.ports.iter().position(|port| port.input && port.name == "under.b").unwrap();
    let fields = crate::paths::of_value(&drawing, from);
    assert_eq!(
        fields.iter().map(|field| crate::paths::shown(field, &drawing)).collect::<Vec<_>>(),
        [".name  string", ".route  string", ".voltage  f64[V]", ".low  f64[V]", ".high  f64[V]"]
    );
    let high = crate::wiring::Wiring::field(&drawing, from, fields[4].clone(), Pos2::ZERO).unwrap();
    assert_eq!(
        high.drop_on(&drawing, to, crate::wiring::Rules::default()),
        Some(crate::wiring::Drop::Wire { replace: false, accept_mismatch: false, through: Vec::new() })
    );
    assert_eq!(high.intent(&drawing, to, false, false, Vec::new()), Some(wiring_of("step.high", "under.b", false)));
    let name = crate::wiring::Wiring::field(&drawing, from, fields[0].clone(), Pos2::ZERO).unwrap();
    assert!(matches!(name.drop_on(&drawing, to, crate::wiring::Rules::default()), Some(crate::wiring::Drop::Refused(_))));
}
