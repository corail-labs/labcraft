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
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &on_wire());
    (ctx, canvas, drawing)
}

fn tap(ctx: &egui::Context, canvas: &mut Canvas, at: Pos2, time: f64) -> Vec<Intent> {
    click_with(ctx, canvas, at, time, egui::Modifiers::NONE, &on_wire()).1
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
    assert_eq!(input.pills[0].path, "low");
    let (x, y, width, height) = input.pills[0].area;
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

/// The signature, the body, the input that has the pill, the field it shows, and the start of the wire picked or why there is none.
type PillRow = (&'static str, String, &'static str, &'static str, Result<&'static str, &'static str>);

const HIDDEN: &str = "`step` cannot be seen from there: a value of the same name hides it (R-3)";

/// What a click on the pill of the field `field` of the input `to` does in the function `main` of this signature and this body: the
/// start of the wire of the list that it opens, or what it says.
fn click_on_the_pill(signature: &str, body: &str, to: &str, field: &str) -> Result<String, String> {
    let bench = "labcraft 1\n\ntype Bench = struct { step: Step }\n";
    let ty = if signature.contains("xs") { "[bool]" } else { "bool" };
    let main = format!("labcraft 1\n\nuse core\n\nfn main({signature}) -> (over: {ty}) {{\n{body}}}\n");
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let view = ViewState { fields: true, ..ViewState::default() };
    let files = [("main.lcf", main.as_str()), ("Step.lct", STEP), ("Bench.lct", bench)];
    let (checked, _) = checked_of(&files);
    assert!(checked.report.diagnostics().is_empty(), "{main}{:?}", checked.report.diagnostics());
    let drawing = drawing_of(&files, &view);
    canvas.set_drawing(drawing.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &on_wire());
    let mut pills = drawing.ports.iter().filter(|port| port.input && port.name == to).flat_map(|port| &port.pills);
    let pill = pills.find(|pill| pill.path == field).ok_or_else(|| format!("no pill of `{field}` on `{to}`"))?;
    let (x, y, width, height) = pill.area;
    let intents = tap(&ctx, &mut canvas, Pos2::new((x + width / 2) as f32, (y + height / 2) as f32) / 100.0, 1.0);
    match intents.as_slice() {
        [Intent::Say(said)] => Err(said.to_string()),
        [Intent::ListFields { offers, wire, current }] if current == field && offers.iter().any(|offer| offer.path == field && offer.fits()) => {
            match &**wire {
                Intent::Wire { from, .. } if **wire == wiring_of(from, to, true) => Ok(from.clone()),
                other => Err(format!("{other:?}")),
            }
        }
        other => Err(format!("{other:?}")),
    }
}

/// Clicks on the pill of each row, and tells all those that do not give what the row says.
#[track_caller]
fn check_pills(rows: &[PillRow]) {
    let mut wrong = Vec::new();
    for (signature, body, to, field, expected) in rows {
        let found = click_on_the_pill(signature, body, to, field);
        if found.as_deref().map_err(String::as_str) != *expected {
            wrong.push(format!("({signature})\n{body}found {found:?}, expected {expected:?}\n"));
        }
    }
    assert!(wrong.is_empty(), "{} of {} rows:\n{}", wrong.len(), rows.len(), wrong.join("\n"));
}

/// Notation 2.7: the pill of a field that a line reads (`low = step.low`) opens the same list, on the fields of the value where the
/// wire starts, the field shown chosen by its path; the one picked is written at the reader, by the path from that value: inside a
/// structure, that of the notch. Where a loop binds the first name of that path for itself, it would read another value (R-3): the
/// click says so. It says too that no list opens before an edge, where only the line outside reads the field.
#[test]
fn a_click_on_the_pill_of_a_second_name_opens_the_fields_of_its_value() {
    let on_an_edge = "A line outside the structure reads this field: change it in the view `Text`";
    let one = |lines: &str, read: &str| format!("    {lines}\n    over = core.gt(volts, {read})\n");
    check_pills(&[
        ("step: Step, volts: f64[V]", one("low = step.low", "low"), "over.b", "low", Ok("step")),
        ("step: Step, volts: f64[V]", one("s = step", "s.low"), "over.b", "low", Ok("step")),
        ("bench: Bench, volts: f64[V]", one("s = bench.step", "s.low"), "over.b", "step.low", Ok("bench")),
        ("step: Step, xs: [f64[V]]", looped("", "x", "        low = step.low\n", "low"), "t.b", "low", Ok("step")),
        ("bench: Bench, xs: [f64[V]]", looped("    s = bench.step\n", "x", "", "s.low"), "t.b", "low", Ok("bench.step")),
        ("step: Step, xs: [f64[V]]", looped("    s = step\n", "step", "", "s.low"), "t.b", "low", Err(HIDDEN)),
        ("step: Step, xs: [f64[V]]", looped("    low = step.low\n", "x", "", "low"), "", "low", Err(on_an_edge)),
    ]);
}

/// A `for` that binds `bound` and compares it with `read`, after the lines `outside` of the function and `inside` of its body.
fn looped(outside: &str, bound: &str, inside: &str, read: &str) -> String {
    format!("{outside}    over = for {bound} in xs {{\n{inside}        t = core.gt({bound}, {read})\n        collect t\n    }}\n")
}

/// Spec R-3: a line that only gives a second name (`step = spare`) draws no node, and hides the outer value of that name in its body
/// and in those inside that body. There, a path from the outer value would read another value: the click on the pill says so, whether
/// the line is in the body of the reader or in one further out, and also when the line gives the same value again (`step = m`). A line
/// of another arm hides nothing, and a second name that the reader sees opens the fields of its value.
#[test]
fn a_click_on_the_pill_of_a_second_name_says_when_a_line_hides_its_value() {
    let one = "step: Step, spare: Step, on: bool, volts: f64[V]";
    let many = "step: Step, spare: Step, on: bool, volts: f64[V], was: [bool], xs: [f64[V]]";
    let arm = |inside: &str, read: &str, other: &str| {
        format!(
            "    m = step\n    over = match on {{\n        true => {{\n{inside}            t = core.gt(volts, {read})\n            yield t\n        }}\n        {other}\n    }}\n"
        )
    };
    let no = "false => yield false";
    let other_arm = "false => {\n            step = spare\n            u = core.lt(volts, step.low)\n            yield u\n        }";
    // The reader is in a `for` of the arm, after the lines `inside` of the arm and before those `after` it.
    let deep = |outside: &str, inside: &str, read: &str, after: &str| {
        format!(
            "{outside}    over = match on {{\n        true => {{\n{inside}            ts = for x in xs {{\n                t = core.gt(x, {read})\n                collect t\n            }}\n{after}            yield ts\n        }}\n        false => yield was\n    }}\n"
        )
    };
    let line = "            step = spare\n";
    let reads = |to: &str, name: &str| format!("            {to} = core.gt(volts, {name}.low)\n");
    let clause = "    m = step\n    over = for step in steps {\n        s = step\n        ts = for x in xs {\n            t = core.gt(x, s.low)\n            collect t\n        }\n        u = core.gt(volts, m.low)\n        collect u\n    }\n";
    let node = "            step = core.select(on, spare, spare)\n            s = step\n";
    check_pills(&[
        (one, arm(line, "m.low", no), "t.b", "low", Err(HIDDEN)),
        (many, looped("    m = step\n", "x", "        step = spare\n", "m.low"), "t.b", "low", Err(HIDDEN)),
        (many, deep("    m = step\n", line, "m.low", ""), "t.b", "low", Err(HIDDEN)),
        // The arm has two notches that show `step`, those of `m` and of `n`.
        (many, deep("    m = step\n    n = step\n", line, "m.low", &reads("u", "n")), "t.b", "low", Err(HIDDEN)),
        (one, arm("            step = m\n", "step.low", no), "t.b", "low", Err(HIDDEN)),
        // The `for` has a notch of `s`, which shows the `step` of the arm.
        (many, deep("    m = step\n", "            step = m\n            s = step\n", "s.low", &reads("u", "step")), "u.b", "low", Err(HIDDEN)),
        (one, arm("", "m.low", other_arm), "t.b", "low", Ok("step")),
        (one, arm(line, "step.low", no), "t.b", "low", Ok("spare")),
        // `s` reads the `step` of the arm, which its `for` sees, beside the notch of `m`, which shows the outer `step`.
        (many, deep("    m = step\n", "            step = spare\n            s = step\n", "s.low", &reads("u", "m")), "t.b", "low", Ok("step")),
        // The same with two notches that show `step` in each frame, those of `m` and `n` in the arm, those of `r` and `s` in the `for`:
        // its lines are `t = core.gt(x, s.low)` and `z = core.gt(x, r.low)`.
        (
            many,
            deep(
                "    m = step\n    n = step\n",
                "            step = spare\n            r = step\n            s = step\n",
                "s.low)\n                z = core.gt(x, r.low",
                &(reads("u", "m") + &reads("w", "n")),
            ),
            "t.b",
            "low",
            Ok("step"),
        ),
        // The same where a clause binds the `step` that `s` reads, and where a node does.
        ("step: Step, steps: [Step], volts: f64[V], xs: [f64[V]]", clause.to_owned(), "t.b", "low", Ok("step")),
        (many, deep("    m = step\n", node, "s.low", &reads("u", "m")), "t.b", "low", Ok("step")),
    ]);
}

/// Notation 2.7 and spec R-3: `t` reads the carry `n` by its own name, and the pill of its field opens the fields of the carry, also beside the
/// notch of `r`, which shows the `n` that the line `r = n` reads outside. The pill of `r` says that the carry hides that `n`; when the carry has
/// another name, that pill opens the fields of `n`.
#[test]
fn a_click_on_the_pill_of_a_carry_opens_its_fields_beside_a_notch_that_shows_its_name() {
    let signature = "step: Step, spare: Step, xs: [f64[V]]";
    let body = |carry: &str| {
        format!(
            "    n = spare\n    r = n\n    n2, over = for x in xs, carry {carry} = step {{\n        t = core.gt(x, {carry}.low)\n        ts = for z in xs {{\n            u = core.gt(z, r.low)\n            collect u\n        }}\n        next {carry} = {carry}\n        collect t\n    }}\n"
        )
    };
    check_pills(&[
        (signature, body("n"), "t.b", "low", Ok("n")),
        (signature, body("n"), "u.b", "low", Err("`n` cannot be seen from there: a value of the same name hides it (R-3)")),
        (signature, body("c"), "t.b", "low", Ok("c")),
        (signature, body("c"), "u.b", "low", Ok("n")),
    ]);
}

/// Notation 2.7: `yield`, `collect`, `last` and `until` take no field by a gesture, so the pill before one of them, by a path or by a second
/// name, opens no list: a click on the pill selects the wire under it, as beside the pill, and a double-click opens nothing.
#[test]
fn a_click_on_the_pill_before_the_right_edge_selects_its_wire() {
    let gate = "labcraft 1\n\ntype Gate = struct { low: f64[V], on: bool }\n";
    let arm = |inside: &str, read: &str| {
        format!("    y = match on {{\n        true => {{\n{inside}            yield {read}\n        }}\n        false => yield 0 V\n    }}\n")
    };
    let looped = |last: &str, until: &str| format!("    r = loop {{\n        last {last}\n        until {until}\n    }}\n    y = r\n");
    let each = "    r = for i in 0..3 {\n        collect s.low\n    }\n    y = r\n".to_owned();
    let mut wrong = Vec::new();
    for (ty, body, expected) in [
        ("f64[V]", arm("", "s.low"), "s -> y"),
        ("f64[V]", arm("            m = s.low\n", "m"), "m -> y"),
        ("f64[V]", looped("s.low", "on"), "s -> r"),
        ("f64[V]", looped("volts", "s.on"), "s -> r.until"),
        ("[f64[V]]", each, "s -> r"),
    ] {
        let main = format!("labcraft 1\n\nfn main(s: Gate, on: bool, volts: f64[V]) -> (y: {ty}) {{\n{body}}}\n");
        let files = [("main.lcf", main.as_str()), ("Gate.lct", gate)];
        let (checked, _) = checked_of(&files);
        assert!(checked.report.diagnostics().is_empty(), "{main}{:?}", checked.report.diagnostics());
        let drawing = drawing_of(&files, &ViewState { fields: true, ..ViewState::default() });
        let inside = drawing.groups.iter().filter(|group| group.wire.as_ref().is_some_and(|wire| wire.body > 0));
        let pills: Vec<Pos2> = inside
            .flat_map(|group| &group.shapes)
            .filter_map(|shape| match shape {
                labcraft_diagram::Shape::Rect { x, y, width, height, paint, .. } if paint.fill_token() == Some("pill.fill") => {
                    Some(Pos2::new((x + width / 2) as f32, (y + height / 2) as f32) / 100.0)
                }
                _ => None,
            })
            .collect();
        let [pill] = pills[..] else {
            wrong.push(format!("{} pills\n{body}", pills.len()));
            continue;
        };
        if drawing.ports.iter().any(|port| !port.pills.is_empty()) {
            wrong.push(format!("an input holds the pill\n{body}"));
        }
        let (ctx, mut canvas) = canvas_of(&drawing);
        let selected: Vec<Vec<String>> = tap(&ctx, &mut canvas, pill, 1.0)
            .iter()
            .map(|intent| match intent {
                Intent::Select(selection) => selection.wires.iter().map(|name| name.wire.clone()).collect(),
                other => vec![format!("{other:?}")],
            })
            .collect();
        if selected != [[expected]] {
            wrong.push(format!("a click selects {selected:?}, expected {expected}\n{body}"));
        }
        let twice = double_click(&ctx, &mut canvas, pill, 3.0);
        if canvas.field.is_some() || twice.iter().any(|intent| !matches!(intent, Intent::Select(_))) {
            wrong.push(format!("a double-click gives {twice:?}\n{body}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// `Ends`, whose fields are the bounds of the ranges and the elements of the arrays below.
const ENDS: &str = "labcraft 1\n\ntype Ends = struct { n: i32, k: i32 }\n";

/// The text of a pill, then what a click on it gives: the start of the wire of its list, its end and the field chosen, or what the click says;
/// and whether the hint offers to change the field.
type ClickedPill = (String, Result<(String, String, String), String>, bool);

/// A click on each pill of the wires of `main`, from the right one to the left one: `s` and `t` are each an `Ends`.
fn clicks_on_the_pills(body: &str) -> Vec<ClickedPill> {
    let same = "labcraft 1\n\nfn same(v: [i32]) -> (w: [i32]) {\n    w = v\n}\n";
    let main = format!("labcraft 1\n\nfn main(s: Ends, t: Ends, x: i32) -> (y: [i32]) {{\n{body}}}\n");
    let files = [("main.lcf", main.as_str()), ("Ends.lct", ENDS), ("same.lcf", same)];
    let (checked, _) = checked_of(&files);
    assert!(checked.report.diagnostics().is_empty(), "{main}{:?}", checked.report.diagnostics());
    let drawing = drawing_of(&files, &ViewState { fields: true, ..ViewState::default() });
    let mut pills: Vec<(i64, String, Pos2)> = Vec::new();
    for group in drawing.groups.iter().filter(|group| group.wire.is_some()) {
        for pair in group.shapes.windows(2) {
            if let (labcraft_diagram::Shape::Rect { x, y, width, height, paint, .. }, labcraft_diagram::Shape::Text { runs, .. }) =
                (&pair[0], &pair[1])
                && paint.fill_token() == Some("pill.fill")
            {
                let centre = Pos2::new((x + width / 2) as f32, (y + height / 2) as f32) / 100.0;
                pills.push((-(x + width), runs.iter().map(|run| run.text.as_str()).collect(), centre));
            }
        }
    }
    pills.sort_by_key(|(far, ..)| *far);
    pills
        .into_iter()
        .map(|(_, text, at)| {
            let (ctx, mut canvas) = canvas_of(&drawing);
            let shown = Shown { gesture_hints: true, ..on_wire() };
            frame_shown(&ctx, &mut canvas, 0.5, vec![egui::Event::PointerMoved(at)], &shown);
            let hinted = canvas.hint().is_some_and(|hint| hint.contains("change the field"));
            let given = match tap(&ctx, &mut canvas, at, 1.0).as_slice() {
                [Intent::Say(said)] => Err(said.to_string()),
                [Intent::ListFields { offers, wire, current }] => match &**wire {
                    Intent::Wire { from, to, .. } if **wire == wiring_of(from, to, true) && offers.iter().all(FieldFit::fits) => {
                        Ok((from.clone(), to.clone(), current.clone()))
                    }
                    other => Err(format!("{other:?}, {offers:?}")),
                },
                other => Err(format!("{other:?}")),
            };
            (text, given, hinted)
        })
        .collect()
}

/// A body of `main` and its pills, from the right one to the left one, each by the field it shows, then the start and the end of the wire that its
/// list writes.
type PillsOf<'a> = (&'a str, &'a [(&'a str, &'a str, &'a str)]);

/// Clicks on the pills of each program, and tells all those that do not give what the row says.
#[track_caller]
fn check_the_pills(rows: &[PillsOf<'_>]) {
    let mut wrong = Vec::new();
    for (body, expected) in rows {
        let expected: Vec<ClickedPill> =
            expected.iter().map(|&(field, from, to)| (format!(".{field}"), Ok((from.to_owned(), to.to_owned(), field.to_owned())), true)).collect();
        // Several times: which pill an input keeps must not come from the order of a map.
        for _ in 0..4 {
            let found = clicks_on_the_pills(body);
            if found != expected {
                wrong.push(format!("{body}found {found:?}, expected {expected:?}\n"));
                break;
            }
        }
    }
    assert!(wrong.is_empty(), "{} of {} rows:\n{}", wrong.len(), rows.len(), wrong.join("\n"));
}

/// Notation 2.7 and 3.3, commands.md 9.2: each bound of a range has its own pill, and a click on it opens the list of the fields of its own
/// value, its own field chosen, for a wire that replaces this bound: `y.i` is the start, `y.i.1` the end, wired beside a constant too.
#[test]
fn a_click_on_the_pill_of_a_bound_replaces_that_bound() {
    let walked = |lines: &str, bounds: &str| format!("{lines}    y = for i in {bounds} {{\n        collect i\n    }}\n");
    let named = walked("    a = s.n\n    b = s.k\n", "a..b");
    let two = walked("    a = s.n\n    b = t.k\n", "a..b");
    check_the_pills(&[
        (&named, &[("n", "s", "y.i"), ("k", "s", "y.i.1")]),
        (&two, &[("n", "s", "y.i"), ("k", "t", "y.i.1")]),
        (&walked("", "s.n..s.k"), &[("n", "s", "y.i"), ("k", "s", "y.i.1")]),
        (&walked("", "s.n..s.n"), &[("n", "s", "y.i"), ("n", "s", "y.i.1")]),
        (&walked("", "t.k..s.n"), &[("k", "t", "y.i"), ("n", "s", "y.i.1")]),
        (&walked("", "0..s.n"), &[("n", "s", "y.i.1")]),
        (&walked("", "x..s.n"), &[("n", "s", "y.i.1")]),
        (&walked("", "s.n..9"), &[("n", "s", "y.i")]),
        (&walked("", "s.n..x"), &[("n", "s", "y.i")]),
        // The elements of an array on its own line are inputs of its node, each with a name.
        ("    y = [s.n, t.k]\n", &[("n", "s", "y.0"), ("k", "t", "y.1")]),
    ]);
}

/// Notation 2.7: no command names an element of an array written where it is read, in a call or in a clause, so the pill of one opens no list and
/// its hint offers none: a wire there would replace the whole array. The click says why.
#[test]
fn a_click_on_the_pill_of_an_element_written_in_a_call_opens_no_list() {
    let why = "This field is in an array written in place: change it in the view `Text`";
    for (body, pills) in [
        ("    y = same([s.n, s.k])\n", &[".n", ".k"][..]),
        ("    y = same([s.n, t.k])\n", &[".n", ".k"]),
        ("    y = for i in [s.n, t.k] {\n        collect i\n    }\n", &[".n", ".k"]),
        ("    y = same([s.n])\n", &[".n"]),
        ("    y = same([x, s.k])\n", &[".k"]),
    ] {
        let expected: Vec<ClickedPill> = pills.iter().map(|text| ((*text).to_owned(), Err(why.to_owned()), false)).collect();
        assert_eq!(clicks_on_the_pills(body), expected, "{body}");
    }
}
