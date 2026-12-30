//! A constant edited in its box (#778; notation 2.7, "Editing in its box"). What is expected is worked out by hand: a
//! text shows what is between its quotes, escapes kept, and the field writes the quotes back, a `"` typed escaped and a
//! line break written `\n`; the box of a text starts its text after its bar, 3.5, and the padding, 4 (2.7), and that of
//! a number after half its height, 6; both end with the padding.

use super::*;
use crate::fields::{self, Field, FieldKind, broken, pasted_path, path_as_value, path_between_quotes, quoted};

const SPLIT: &str = "labcraft 1\n\nuse core\nuse string\n\nfn main(x: string, v: f64) -> (p: [string], y: f64) {\n    \
                     p = string.split(x, \",\")\n    y = core.mul(v, 2.0)\n}\n";

/// The field that a double-click on the box of the input `name` opens, as the canvas makes it.
fn field_on(drawing: &Drawing, name: &str) -> Field {
    let port = drawing.ports.iter().find(|port| port.name == name && port.input).unwrap_or_else(|| panic!("no input {name}"));
    let (x, y, width, height) = port.constant.unwrap_or_else(|| panic!("no box on {name}"));
    let centre = Pos2::new((x + width / 2) as f32, (y + height / 2) as f32) / 100.0;
    let (kind, literal, at, _, boxed) =
        fields::input_under(drawing, port.placed.unwrap(), centre, Vec2::ZERO, fields::INPUT_REACH, &|_| true).unwrap();
    let ty = port.ty.and_then(|ty| drawing.types.get(ty)).cloned().unwrap_or_default();
    Field::constant(kind, &literal, &ty, at, port.placed, boxed)
}

/// The stroke of the closed shape in `pill.fill` whose corner is that of `area`, read from the drawing by itself.
fn stroke_at(drawing: &Drawing, area: Rect) -> Option<&'static str> {
    let corner = |x: i64, y: i64| (Pos2::new(x as f32, y as f32) / 100.0 - area.min).length() < 0.5;
    drawing.groups.iter().flat_map(|group| &group.shapes).find_map(|shape| match shape {
        labcraft_diagram::Shape::Rect { x, y, paint, .. } if paint.fill_token() == Some("pill.fill") && corner(*x, *y) => paint.stroke_token(),
        labcraft_diagram::Shape::Poly { points, paint, closed: true } if paint.fill_token() == Some("pill.fill") => {
            let x = points.iter().map(|point| point.0).min()?;
            let y = points.iter().map(|point| point.1).min()?;
            corner(x, y).then(|| paint.stroke_token()).flatten()
        }
        _ => None,
    })
}

#[test]
fn a_text_typed_is_written_with_its_quotes() {
    assert_eq!(quoted("{v} V"), "\"{v} V\"");
    assert_eq!(quoted("say \"hi\""), "\"say \\\"hi\\\"\"");
    assert_eq!(quoted("kept \\\" and \\n"), "\"kept \\\" and \\n\"");
    assert_eq!(quoted("end \\"), "\"end \\\\\"");
    assert_eq!(quoted(""), "\"\"");
    // A line break typed in a field of several lines, and a `\` just before one, which is of the text.
    assert_eq!(quoted("a\nb"), "\"a\\nb\"");
    assert_eq!(quoted("a\r\nb"), "\"a\\r\\nb\"");
    assert_eq!(quoted("end \\\nnext"), "\"end \\\\\\nnext\"");
}

/// #1353: a paste that is a path of Windows, whole, is written as that path, by the escapes of spec 14.1.
#[test]
fn a_path_of_windows_pasted_is_that_path() {
    for (pasted, written) in [
        (r"C:\Users\me\data.txt", r"C:\\Users\\me\\data.txt"),
        (r"C:\new\test.txt", r"C:\\new\\test.txt"),
        (r#""C:\data\test.txt""#, r"C:\\data\\test.txt"),
        ("  \"d:\\my files\\a.txt\" \r\n", r"d:\\my files\\a.txt"),
        (r"C:\data\", r"C:\\data\\"),
        (r"\\server\share\a.txt", r"\\\\server\\share\\a.txt"),
        (r#""\\server\share""#, r"\\\\server\\share"),
        (r"\\?\C:\new\a.txt", r"\\\\?\\C:\\new\\a.txt"),
        (r"\\.\COM10", r"\\\\.\\COM10"),
        // Its `\` all doubled already.
        (r"C:\\new\\test.txt", r"C:\\new\\test.txt"),
        (r#""C:\\new\\test.txt""#, r"C:\\new\\test.txt"),
        (r"\\\\server\\share\\a.txt", r"\\\\server\\share\\a.txt"),
        // Not all of them: each one is of the path.
        (r"C:\data\\new", r"C:\\data\\\\new"),
    ] {
        assert_eq!(pasted_path(pasted).as_deref(), Some(written), "{pasted}");
    }
}

/// #1353: any other text pasted stays as it is, an escape or a pattern whose `\` are doubled included.
#[test]
fn another_text_pasted_is_no_path() {
    for text in [
        "",
        "\"",
        r"\n",
        r"a\tb",
        "C:",
        "C:/data/a.txt",
        "/home/me/a.txt",
        r"data\a.txt",
        r"see C:\new\test.txt",
        "C:\\new\\a.txt\nC:\\new\\b.txt",
        r#""C:\a.txt" "C:\b.txt""#,
        r#""C:\new\test.txt"#,
        r"\\d+\\.\\d+",
        r"\\n",
        r"\\",
        // A label of one letter, then a tabulation: no name of a file holds a `:`.
        r"V:\t{v:.3}\tI:\t{i:.3}",
        // Copied from a field: a path, then a line break.
        r"C:\\data\\a.txt\n",
    ] {
        assert_eq!(pasted_path(text), None, "{text}");
    }
}

/// #1353: in a field with no escapes, only the quotes go, and one `\` stands for two when all are doubled.
#[test]
fn a_path_between_quotes_loses_them() {
    for (pasted, written) in [
        (r#""C:\new\test.txt""#, Some(r"C:\new\test.txt")),
        (r#""C:\\new\\test.txt""#, Some(r"C:\new\test.txt")),
        (r#""\\server\share\a.txt""#, Some(r"\\server\share\a.txt")),
        (r"C:\new\test.txt", None),
        (r#""Voltage""#, None),
    ] {
        assert_eq!(path_between_quotes(pasted).as_deref(), written, "{pasted}");
    }
}

/// #1353: in a field that holds a value of the language, the path is a text of it, with its quotes, unless it goes between
/// those of the field.
#[test]
fn a_path_pasted_as_a_value_is_a_text() {
    for pasted in [r"C:\new\test.txt", r#""C:\new\test.txt""#, r"C:\\new\\test.txt", r#""C:\\new\\test.txt""#] {
        assert_eq!(path_as_value(pasted, "").as_deref(), Some(r#""C:\\new\\test.txt""#), "{pasted}");
        assert_eq!(path_as_value(pasted, "\"").as_deref(), Some(r"C:\\new\\test.txt"), "{pasted}");
    }
    assert_eq!(path_as_value(r#""C:\data\""#, "").as_deref(), Some(r#""C:\\data\\""#));
    assert_eq!(path_as_value("2 V", ""), None);
    // In an array, after a text closed; in a text that holds a quote, which is open still.
    assert_eq!(path_as_value(r"C:\new", r#"["a", "#).as_deref(), Some(r#""C:\\new""#));
    assert_eq!(path_as_value(r"C:\new", r#""say \""#).as_deref(), Some(r"C:\\new"));
}

#[test]
fn a_field_of_several_lines_shows_each_line_break_as_a_line() {
    assert_eq!(broken("a\\nb"), "a\nb");
    // An escaped `\` then an `n` is no line break; another escape stays as written.
    assert_eq!(broken("a\\\\nb"), "a\\\\nb");
    assert_eq!(broken("tab\\t \\\" end\\"), "tab\\t \\\" end\\");
    for inner in ["a\\nb", "a\\\\nb", "say \\\"x\\\"\\n", "end \\\\"] {
        assert_eq!(quoted(&broken(inner)), format!("\"{inner}\""), "{inner}");
    }
}

/// Rule 2 of #778: the text `","` opens as `,`, in its box, which starts its text after its bar; the number `2.0` opens as
/// it is written, its text after half the height of its box.
#[test]
fn a_text_opens_without_its_quotes_in_its_box() {
    let drawn = drawing(SPLIT, &ViewState::default());
    let text = field_on(&drawn, "p.separator");
    assert_eq!((&text.kind, text.text.as_str()), (&FieldKind::Constant { to: "p.separator".to_owned(), arm: None, held: true }, ","));
    assert!(text.quotes && !text.lines());
    let boxed = text.boxed.expect("a box to edit in");
    let port = drawn.ports.iter().find(|port| port.name == "p.separator").unwrap();
    assert_eq!(Some(boxed.area), port.constant.map(fields::units));
    assert_eq!((boxed.bar, boxed.lead, boxed.trail), (3.5, 7.5, 4.0));
    assert_eq!(Some(boxed.token), stroke_at(&drawn, boxed.area));
    let number = field_on(&drawn, "y.b");
    assert_eq!(number.text, "2.0");
    assert!(!number.quotes && !number.lines());
    let boxed = number.boxed.expect("a box to edit in");
    assert_eq!((boxed.bar, boxed.lead, boxed.trail, boxed.right, boxed.rounded), (0.0, 6.0, 4.0, false, true));
    assert_eq!(Some(boxed.token), stroke_at(&drawn, boxed.area));
}

/// Rule 4 of #778: a named text in a box of two lines opens with its line break as a line.
#[test]
fn an_enlarged_text_opens_on_several_lines() {
    let text = "labcraft 1\n\nfn main() -> (t: string) {\n    greeting = \"hello\\nworld\"\n    t = greeting\n}\n\nlayout {\n    \
                node greeting at (40, 40) size (80, 32)\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let node = drawn.placed.iter().find(|node| node.name == "greeting").unwrap();
    let area = fields::units(node.constant.unwrap());
    let field = Field::constant(
        FieldKind::NamedConstant { constant: "greeting".to_owned() },
        &node.literal,
        "string",
        area.min,
        None,
        Some(fields::boxed(area, node.in_box)),
    );
    assert!(field.quotes && field.lines());
    assert_eq!(field.text, "hello\nworld");
    assert_eq!(quoted(&field.text), "\"hello\\nworld\"");
}

/// What has no constant yet: a hole is edited in its box, a text when its type is one; a dot in a box of one line, as
/// wide as two are high (12), its right edge 8 left of the centre of its terminal.
#[test]
fn a_hole_and_a_dot_open_a_box_where_the_constant_will_be() {
    let text = "labcraft 1\n\nuse core\nuse errors\n\nfn main(x: f64) -> (y: f64, b: error) {\n    y = core.add(x, ?)\n    \
                b = errors.make(io.timeout)\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let hole = field_on(&drawn, "y.b");
    assert_eq!(hole.text, "");
    assert!(!hole.quotes);
    let boxed = hole.boxed.expect("the box of the hole");
    assert_eq!((boxed.lead, boxed.trail, boxed.token), (4.0, 4.0, "ink.muted"));
    // The dot of the default `""` of `message`.
    let port = drawn.ports.iter().find(|port| port.name == "b.message" && port.input).unwrap();
    let centre = Pos2::new(port.x as f32, port.y as f32) / 100.0;
    let (kind, literal, at, _, boxed) =
        fields::input_under(&drawn, port.placed.unwrap(), centre, Vec2::ZERO, fields::INPUT_REACH, &|_| true).unwrap();
    let dot = Field::constant(kind, &literal, "string", at, port.placed, boxed);
    assert!(dot.quotes);
    assert_eq!(dot.text, "");
    let area = dot.boxed.expect("a box at the dot").area;
    assert_eq!((area.max.x, area.width(), area.height(), area.center().y), (centre.x - 8.0, 24.0, 12.0, centre.y));
}

/// An element of an enlarged array is edited on its line, its value after the column of the places, which is smaller
/// and muted (notation 2.7, "Size"); a number stands against the bracket on the right, where the drawing puts its text.
#[test]
fn an_element_is_edited_after_the_column_of_the_places() {
    let text =
        "labcraft 1\n\nfn main() -> (z: [f64]) {\n    k = [1.0, 2.0, 3.0]\n    z = k\n}\n\nlayout {\n    node k at (40, 40) size (80, 64)\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let array = drawn.placed.iter().find(|node| node.name == "k").and_then(|node| node.array.clone()).unwrap();
    let line = fields::units(array.elements[1].area);
    let boxed = fields::boxed(line, array.in_box);
    assert!(line.min.x + boxed.lead >= fields::units(array.places).max.x, "{boxed:?} after {:?}", array.places);
    // The text `2.0` as the drawing writes it: it ends where the field ends its text.
    let drawn_end = drawn.groups.iter().flat_map(|group| &group.shapes).find_map(|shape| match shape {
        labcraft_diagram::Shape::Text { x, y, width, runs, .. }
            if runs.iter().map(|run| run.text.as_str()).collect::<String>() == "2.0" && line.contains(Pos2::new(*x as f32, *y as f32) / 100.0) =>
        {
            Some((x + width) as f32 / 100.0)
        }
        _ => None,
    });
    assert!(boxed.right);
    assert!(drawn_end.is_some_and(|end| (end - (line.max.x - boxed.trail)).abs() < 0.01), "{drawn_end:?} {line:?} {boxed:?}");
}

/// #793: the template of a `string.format` is edited in its box as a text is, without its quotes, its text after its bar,
/// 3.5, and the padding, 4; on one line, since it is never enlarged (2.7, "What stays in its place"). A double-click opens
/// it there, and so does the field that quick insertion opens on the empty template of a new node. Another input that
/// takes no wire, an argument `2.0` given by its position, which no field names, is no template: it has no field, and its
/// box is not one.
#[test]
fn a_template_opens_in_its_box() {
    let text = "labcraft 1\n\nuse string\n\nfn main(x: f64) -> (t: string, u: string) {\n    t = string.format(\"say \\\"{v}\\\"\", v: x, 2.0)\n    \
                u = string.format(\"\")\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let template = field_on(&drawn, "t.template");
    assert_eq!((&template.kind, template.text.as_str()), (&FieldKind::Template { node: "t".to_owned() }, "say \\\"{v}\\\""));
    assert!(template.quotes && !template.lines());
    let boxed = template.boxed.expect("a box to edit in");
    let port = drawn.ports.iter().find(|port| port.name == "t.template").unwrap();
    assert_eq!(Some(boxed.area), port.constant.map(fields::units));
    assert_eq!((boxed.bar, boxed.lead, boxed.trail, boxed.right, boxed.rounded), (3.5, 7.5, 4.0, false, false));
    assert_eq!(Some(boxed.token), stroke_at(&drawn, boxed.area));
    let mut canvas = Canvas::new();
    canvas.set_drawing(drawn.clone(), false);
    assert!(canvas.edit_template("u"));
    let inserted = canvas.field.as_ref().unwrap();
    assert_eq!((&inserted.kind, inserted.text.as_str()), (&FieldKind::Template { node: "u".to_owned() }, ""));
    let port = drawn.ports.iter().find(|port| port.name == "u.template").unwrap();
    assert_eq!(inserted.boxed.map(|boxed| boxed.area), port.constant.map(fields::units), "in the box of its empty template");
    let t = drawn.placed.iter().position(|node| node.name == "t");
    let unnamed = drawn.ports.iter().find(|port| port.placed == t && port.input && port.name != "t.template" && !port.never.is_empty());
    let unnamed = unnamed.expect("an argument that no wire reaches");
    let centre = unnamed.constant.map(fields::units).expect("the box of `2.0`").center();
    let opened = fields::input_under(&drawn, unnamed.placed.unwrap(), centre, Vec2::ZERO, fields::INPUT_REACH, &|_| true);
    assert!(!opened.is_some_and(|(kind, ..)| matches!(kind, FieldKind::Template { .. })), "`2.0` is no template");
    assert_eq!(fields::template_under(&drawn, centre, &|_| true), None);
}

/// What the drawing lays out no box for keeps the field over it: an array on an input. The template of a
/// `string.format` is a text even when it is a hole, which has no type to say so.
#[test]
fn an_array_opens_over_its_box_and_a_template_is_a_text() {
    let text = "labcraft 1\n\nuse string\n\nfn main() -> (t: string) {\n    t = string.join([\"a\", \"b\"])\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let array = field_on(&drawn, "t.parts");
    assert_eq!(array.text, "[\"a\", \"b\"]");
    assert!(!array.quotes && array.boxed.is_none());
    let template = Field::constant(FieldKind::Template { node: "f".to_owned() }, "", "", Pos2::ZERO, None, None);
    assert!(template.quotes);
}

/// Enter on an input in focus opens its field; held down, its repeat closes the field and writes nothing. Released and
/// pressed again, it writes the empty text of a text that holds nothing (#741).
#[test]
fn the_enter_that_opens_a_field_held_down_writes_nothing() {
    let text = "labcraft 1\n\nuse string\n\nfn main(x: string) -> (p: [string]) {\n    p = string.split(x)\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let none = Shown::default();
    let enter = |pressed| egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE };
    let after_opening = |events: [Vec<egui::Event>; 2]| {
        let (ctx, mut canvas) = canvas_of(&drawn);
        click(&ctx, &mut canvas, centre_of(&drawn, "p"), 0.1);
        canvas.port_focus = drawn.ports.iter().position(|port| port.name == "p.separator" && port.input);
        frame_shown(&ctx, &mut canvas, 0.5, vec![enter(true)], &none);
        assert!(canvas.field.is_some(), "Enter opens the field");
        frame_shown(&ctx, &mut canvas, 0.6, Vec::new(), &none);
        let mut intents = Vec::new();
        for (at, events) in events.into_iter().enumerate() {
            intents.extend(frame_shown(&ctx, &mut canvas, 1.0 + at as f64 * 0.1, events, &none).2);
        }
        intents.into_iter().filter(|intent| matches!(intent, Intent::Field { .. })).collect::<Vec<_>>()
    };
    // egui tells a repeat by the key still down.
    assert_eq!(after_opening([vec![enter(true)], Vec::new()]), Vec::new());
    let kind = FieldKind::Constant { to: "p.separator".to_owned(), arm: None, held: false };
    assert_eq!(after_opening([vec![enter(false)], vec![enter(true)]]), vec![Intent::Field { kind, text: "\"\"".to_owned() }]);
}

/// `Save` enters the field open as Enter does (ide.md 2, #888): a text that holds nothing gets the text `""`, which a click
/// elsewhere does not write, and a field whose answer has not come is not sent again.
#[test]
fn save_enters_a_field_as_enter_does_and_once() {
    let text = "labcraft 1\n\nuse string\n\nfn main(x: string) -> (p: [string]) {\n    p = string.split(x)\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let none = Shown::default();
    let (ctx, mut canvas) = canvas_of(&drawn);
    canvas.enter_field(true);
    assert!(!canvas.entering(), "no field open");
    click(&ctx, &mut canvas, centre_of(&drawn, "p"), 0.1);
    canvas.port_focus = drawn.ports.iter().position(|port| port.name == "p.separator" && port.input);
    frame_shown(&ctx, &mut canvas, 0.5, vec![key(egui::Key::Enter, egui::Modifiers::NONE)], &none);
    frame_shown(&ctx, &mut canvas, 0.6, Vec::new(), &none);
    canvas.enter_field(true);
    canvas.enter_field(false);
    assert!(!canvas.entering(), "taken back");
    let written = |canvas: &mut Canvas, at: f64| {
        canvas.enter_field(true);
        let (_, _, intents) = frame_shown(&ctx, canvas, at, Vec::new(), &none);
        intents.into_iter().filter(|intent| matches!(intent, Intent::Field { .. })).collect::<Vec<_>>()
    };
    let kind = FieldKind::Constant { to: "p.separator".to_owned(), arm: None, held: false };
    assert_eq!(written(&mut canvas, 0.7), vec![Intent::Field { kind, text: "\"\"".to_owned() }]);
    assert_eq!(written(&mut canvas, 0.8), Vec::new(), "its answer has not come");
}
