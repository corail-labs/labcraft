//! Pass 5, on small programs: what each code says, and what must stay silent.

use std::borrow::Cow;

use labcraft_types::{Diagnostic, Interner, Limits};

use crate::{Content, Found, Libraries, LibrarySource, Origin, SourceFile, check};

/// `visa` and `console`, as the shipped libraries declare them: `session` is a resource.
struct Shipped;

const WRITE_LINE: &str = "extern rust(crate: \"c\", function: \"w\")\nfn write_line(text: string, err: error = none) -> (err: error)";
const CONSOLE: &str = "name = \"console\"\nversion = \"1\"\nalways = [\"write_line\"]\n";

fn file(shown: &str, text: &str) -> SourceFile {
    let text = format!("labcraft 1\n\n{text}\n");
    SourceFile { shown: shown.to_owned(), content: Content::Bytes(Cow::Owned(text.into_bytes())) }
}

impl Libraries for Shipped {
    fn find(&self, name: &str, _: Origin) -> Found {
        if name == "console" {
            let mut source = LibrarySource::new("console".to_owned(), "console".to_owned(), Origin::Shipped);
            source.manifest = Some(Ok(CONSOLE.to_owned()));
            source.files = vec![file("write_line.lcf", WRITE_LINE)];
            return Found::Library(Box::new(source));
        }
        if name != "visa" {
            return Found::NotFound;
        }
        let mut source = LibrarySource::new("visa".to_owned(), "visa".to_owned(), Origin::Shipped);
        source.manifest = Some(Ok("name = \"visa\"\nversion = \"1\"\nresources = [\"Session\", \"link\"]\n".to_owned()));
        source.files = vec![
            file("Session.lct", "type Session = opaque"),
            file(
                "query.lcf",
                "extern rust(crate: \"c\", function: \"q\")\nfn query(session: Session, command: string, err: error = none) -> (value: f64, session: Session, err: error)",
            ),
            file("close.lcf", "extern rust(crate: \"c\", function: \"c\")\nfn close(session: Session, err: error = none) -> (err: error)"),
            file(
                "open.lcf",
                "extern rust(crate: \"c\", function: \"o\")\nfn open(resource: string, err: error = none) -> (session: Session, err: error)",
            ),
            file("link.lct", "type link = opaque"),
            file("hand.lcf", "extern rust(crate: \"c\", function: \"h\")\nfn hand(s: Session, err: error = none) -> (h: link, err: error)"),
            file("press.lcf", "extern rust(crate: \"c\", function: \"p\")\nfn press(h: link, err: error = none) -> (err: error)"),
            file(
                "renamed.lcf",
                "extern rust(crate: \"c\", function: \"r\")\nfn renamed(s: Session, err: error = none) -> (other: Session, err: error)",
            ),
        ];
        Found::Library(Box::new(source))
    }
}

fn diagnostics(files: &[(&str, &str)]) -> Vec<Diagnostic> {
    let mut names = Interner::new();
    let files = files.iter().map(|(shown, text)| file(shown, text)).collect();
    let source = LibrarySource { files, ..LibrarySource::new(String::new(), String::new(), Origin::Project) };
    let mut report = check(source, &Shipped, &mut names, &Limits::default()).report;
    report.finish();
    report.diagnostics().to_vec()
}

const USES: &str = "use core\nuse errors\nuse ui\nuse visa\n";

fn judged_with(extra: &[(&str, &str)], inputs: &str, outputs: &str, body: &str) -> Vec<&'static str> {
    let text = format!("{USES}\nfn f({inputs}) -> ({outputs}) {{\n{body}\n}}");
    let mut files = vec![("f.lcf", text.as_str())];
    files.extend_from_slice(extra);
    diagnostics(&files).iter().map(|diagnostic| diagnostic.code().as_str()).collect()
}

fn judged(inputs: &str, outputs: &str, body: &str) -> Vec<&'static str> {
    judged_with(&[], inputs, outputs, body)
}

fn messages(inputs: &str, outputs: &str, body: &str) -> Vec<String> {
    let text = format!("{USES}\nfn f({inputs}) -> ({outputs}) {{\n{body}\n}}");
    diagnostics(&[("f.lcf", text.as_str())]).iter().map(|diagnostic| diagnostic.message.clone()).collect()
}

/// A body with a panel section after it.
fn judged_panel(outputs: &str, body: &str, panel: &str) -> Vec<&'static str> {
    let text = format!("{USES}\nfn f(a: f64 = 1.0) -> ({outputs}) {{\n{body}\n}}\n\npanel {{\n{panel}\n}}");
    diagnostics(&[("f.lcf", text.as_str())]).iter().map(|diagnostic| diagnostic.code().as_str()).collect()
}

const NOTHING: [&str; 0] = [];

#[test]
fn a_cycle_is_said_once_and_what_waits_for_it_is_silent() {
    let body = "a = core.add(x, b)\nb = core.mul(a, 2.0)\nc = core.add(a, 1.0)\ny = c";
    assert_eq!(judged("x: f64", "y: f64", body), ["LC4001"]);
    assert_eq!(messages("x: f64", "y: f64", body), ["cycle: `a`, `b` wait for each other: a value can be fed back only through a carry (5.2)"]);
}

#[test]
fn a_line_can_wait_for_itself() {
    assert_eq!(
        messages("x: f64", "y: f64", "y = core.add(y, x)"),
        ["cycle: `y` waits for itself: a value can be fed back only through a carry (5.2)"]
    );
}

/// 5.2: "The inputs of a line are the names it reads", `[x]` reading `x` "whether it turns out to be a unit or an array", so that a unit
/// or a category can close a cycle that no value does, and so can an element of the panel, which `ui.get` names (R-1). Each result is read off the names of the lines, by hand.
const BY_NAME: &str = "a line waits for each name it reads, that of a unit, a category or an element too (5.2)";

#[test]
fn a_unit_closes_a_cycle() {
    let body = "V = core.abs(v)\nv = core.with_unit(raw, [V])\ny = v";
    assert_eq!(messages("raw: f64", "y: f64[V]", body), [format!("cycle: `V`, `v` wait for each other: {BY_NAME}")]);
    // Each line waits only for the one before it, and a line that reads its own name waits for no other.
    assert_eq!(judged("raw: f64", "y: f64[V]", "v = core.with_unit(raw, [V])\ny = core.abs(v)"), NOTHING);
    assert_eq!(judged("raw: f64", "y: f64[V]", "V = core.with_unit(raw, [V])\ny = V"), NOTHING);
    // `V` of an arm is not the one outside it (R-3): the arm reads `V` of its own line.
    let hidden = "V = core.abs(v)\nv = match s {\n    true => {\n        V = core.with_unit(raw, [V])\n        yield V\n    }\n    false => yield 0.0 V\n}\ny = V";
    assert_eq!(judged("raw: f64, s: bool", "y: f64[V]", hidden), NOTHING);
}

#[test]
fn a_category_closes_a_cycle() {
    let body = "e = errors.raise_if(late, io.timeout)\nio = e\ny = io";
    assert_eq!(messages("late: bool", "y: error", body), [format!("cycle: `e`, `io` wait for each other: {BY_NAME}")]);
}

#[test]
fn a_unit_closes_a_cycle_inside_a_structure_or_through_it() {
    let inner = "y = match s {\n    true => {\n        V = core.abs(v)\n        v = core.with_unit(raw, [V])\n        yield v\n    }\n    false => yield 0.0 V\n}";
    assert_eq!(messages("raw: f64, s: bool", "y: f64[V]", inner), [format!("cycle: `V`, `v` wait for each other: {BY_NAME}")]);
    let of_a_loop = "y = for i in 0..3 {\n    V = core.abs(v)\n    v = core.with_unit(raw, [V])\n    last v\n}";
    assert_eq!(judged("raw: f64", "y: f64[V]", of_a_loop), ["LC4001"]);
    // The arm reads the unit, so the line of the `match` waits for `V`.
    let through = "V = core.abs(v)\nv = match s {\n    true => {\n        w = core.with_unit(raw, [V])\n        yield w\n    }\n    false => yield 0.0 V\n}\ny = v";
    assert_eq!(messages("raw: f64, s: bool", "y: f64[V]", through), [format!("cycle: `V`, `v` wait for each other: {BY_NAME}")]);
}

#[test]
fn each_cycle_is_said_once_whatever_closes_it() {
    let two = "A = core.abs(a)\nV = core.abs(v)\na = core.with_unit(raw, [A])\nv = core.with_unit(raw, [V])\ny = v";
    assert_eq!(judged("raw: f64", "y: f64[V]", two), ["LC4001", "LC4001"]);
    // A cycle of values is said first, and what the names close once it is gone.
    let apart = "V = core.abs(v)\na = core.add(b, 1.0)\nb = core.mul(a, 2.0)\nv = core.with_unit(raw, [V])\ny = v";
    let of_values = "cycle: `a`, `b` wait for each other: a value can be fed back only through a carry (5.2)";
    assert_eq!(messages("raw: f64", "y: f64[V]", apart), [of_values]);
    let joined = "V = core.abs(v)\na = core.unitless(v, [V])\nv = core.with_unit(a, [V])\ny = v";
    assert_eq!(
        messages("raw: f64", "y: f64[V]", joined),
        ["cycle: `a`, `v` wait for each other: a value can be fed back only through a carry (5.2)"]
    );
}

#[test]
fn an_element_closes_a_cycle() {
    let get = "old = ui.get(level)\nlevel = core.add(old, a)";
    assert_eq!(judged_panel("level: f64", get, "indicator level: numeric"), ["LC4001"]);
    let set = "#s: ui.set(level, a)\nlevel = core.add(a, 1.0, after: #s)";
    assert_eq!(judged_panel("level: f64", set, "indicator level: numeric"), ["LC4001"]);
}

/// "One error, one diagnostic" (cli.md 3): the line that hides a carry or an input has its own error, and giving it its right name
/// takes the cycle of names away.
#[test]
fn a_cycle_that_another_error_closes_is_not_said() {
    let forgotten = "y = loop carry n = 0.0 {\n    m = core.add(n, x)\n    n = m\n    done = core.ge(m, 9.0)\n    until done\n}";
    let input = "z = core.mul(x, 2.0)\nx = core.add(z, 1.0)\ny = z";
    let unit = "foo = core.abs(v)\nv = core.with_unit(x, [foo])\ny = core.unitless(foo, [V])";
    // An error that has nothing to do with the cycle: the cycle is said once it is fixed.
    let other = "V = core.abs(v)\nbad = core.add(x, true)\nv = core.with_unit(x, [V])\ny = core.unitless(v, [V])";
    assert_eq!(judged("x: f64", "y: f64", &other.replace("true", "1.0")), ["LC4001"]);
    for body in [forgotten, input, unit, other] {
        let codes = judged("x: f64", "y: f64", body);
        assert!(!codes.is_empty() && !codes.contains(&"LC4001"), "{codes:?}\n{body}");
    }
}

#[test]
fn an_order_wire_counts_in_a_cycle() {
    let body = "#a: u = core.add(x, 1.0, after: #b)\n#b: v = core.add(x, 2.0, after: #a)\ny = core.add(u, v)";
    assert_eq!(judged("x: f64", "y: f64", body), ["LC4001"]);
}

#[test]
fn a_cycle_passes_through_a_structure_and_through_an_output() {
    let arm = "y = match s {\n    true => {\n        z = core.add(y, 1.0)\n        yield z\n    }\n    false => yield 0.0\n}";
    assert_eq!(judged("s: bool", "y: f64", arm), ["LC4001"]);
    assert_eq!(judged("x: f64", "y: f64", "a = core.add(y, x)\ny = core.mul(a, 2.0)"), ["LC4001"], "an output can be read back (R-2)");
}

#[test]
fn an_input_and_an_output_of_one_name_make_no_cycle() {
    assert_eq!(judged("err: error = none", "err: error", "err = err"), NOTHING, "reading it designates the input (R-2)");
}

#[test]
fn a_carry_is_how_a_value_comes_back() {
    let body = "y = loop carry p = 0.0 {\n    s = core.add(x, p)\n    done = core.ge(s, 10.0)\n    next p = s\n    until done\n}";
    assert_eq!(judged("x: f64", "y: f64", body), NOTHING);
}

#[test]
fn many_cycles_name_a_few_of_their_lines() {
    let lines: String = (0..7).map(|i| format!("a{i} = core.add(a{}, x)\n", (i + 1) % 7)).collect();
    let got = messages("x: f64", "y: f64", &format!("{lines}y = a0"));
    assert_eq!(got, ["cycle: `a0`, `a1`, `a2`, `a3`, `a4` and 2 more wait for each other: a value can be fed back only through a carry (5.2)"]);
}

#[test]
fn an_output_is_bound_once() {
    assert_eq!(judged("x: f64", "y: f64, z: f64", "y = x"), ["LC4002"]);
    assert_eq!(messages("x: f64", "y: f64, z: f64", "y = x"), ["the output `z` is never bound (R-2)"]);
    assert_eq!(judged("x: f64", "y: f64", "y = x\ny = 1.0"), ["LC4002"]);
    assert_eq!(judged("x: f64", "y: f64", "y = x\ny = 1.0\ny = 2.0"), ["LC4002"], "once per output");
}

#[test]
fn a_line_of_a_sub_body_binds_no_output() {
    let body = "a = match s {\n    true => {\n        y = 1.0\n        yield y\n    }\n    false => yield 0.0\n}\ny = a";
    assert_eq!(judged("s: bool", "y: f64", body), NOTHING, "R-3");
}

#[test]
fn a_carry_has_one_next() {
    let without = "y = loop carry p = 0.0 {\n    done = core.ge(p, 1.0)\n    until done\n}";
    assert_eq!(judged("", "y: f64", without), ["LC4003"]);
    assert_eq!(messages("", "y: f64", without), ["the carry `p` has no `next` (R-6)"]);
    let twice = "y = loop carry p = 0.0 {\n    done = core.ge(p, 1.0)\n    next p = 1.0\n    next p = 2.0\n    until done\n}";
    assert_eq!(judged("", "y: f64", twice), ["LC4003"]);
}

/// `docs/cli.md` 4.2: a carry stands on the line of its loop, which is then the node, also of a loop inside another structure, one that
/// nothing names, and one whose clauses are on lines of their own. The span stays on the declaration of the carry (5).
#[test]
fn a_mistake_of_a_carry_names_its_loop() {
    let said = |inputs: &str, body: &str| {
        let text = format!("{USES}\nfn f({inputs}) -> (y: f64) {{\n{body}\n}}");
        let found = diagnostics(&[("f.lcf", text.as_str())]);
        let [only] = found.as_slice() else { panic!("{found:?}") };
        let start = only.span.unwrap().start;
        let file = format!("labcraft 1\n\n{text}");
        let line = file.lines().nth(start.line as usize - 1).unwrap();
        assert!(line.get(start.column as usize - 1..).unwrap().starts_with("carry k = 0.0"), "{start:?} in {line}");
        let node = only.node.clone().unwrap_or_else(|| panic!("no node: {only:?}"));
        format!("{} {} | {}", only.code().as_str(), node.name.unwrap_or_default(), node.text)
    };
    let inner = "y = match n {\n    0 => {\n        k2, z = for x in xs, carry k = 0.0 {\n            last x\n        }\n        yield z\n    }\n    _ => yield 0.0\n}";
    assert_eq!(said("n: i32, xs: [f64]", inner), "LC4003 k2 | k2, z = for x in xs, carry k = 0.0 {");
    let skipped = "_, _ = for x in xs, carry k = 0.0 {\n    last x\n}\ny = 0.0";
    assert_eq!(said("xs: [f64]", skipped), "LC4003  | _, _ = for x in xs, carry k = 0.0 {");
    let split = "_, y = for\n    x in xs,\n    carry k = 0.0\n{\n    last x\n}";
    assert!(said("xs: [f64]", split).starts_with("LC4003 y | _, y = for"));
    let parallel = "y = for parallel x in xs, carry k = 0.0 {\n    next k = x\n}";
    assert_eq!(said("xs: [f64]", parallel), "LC4004 y | y = for parallel x in xs, carry k = 0.0 {");
}

#[test]
fn a_next_that_names_no_carry_is_one_mistake() {
    let typo = "y = loop carry p = 0.0 {\n    done = core.ge(p, 1.0)\n    next q = 1.0\n    until done\n}";
    assert_eq!(judged("", "y: f64", typo), ["LC2018"]);
}

#[test]
fn for_parallel_takes_no_carry() {
    assert_eq!(judged("xs: [f64]", "y: f64", "y = for parallel x in xs, carry c = 0.0 {\n    next c = x\n}"), ["LC4004"]);
    assert_eq!(judged("xs: [f64]", "y: f64", "y = for parallel x in xs, carry c = 0.0 {\n}"), ["LC4004"], "once, without `LC4003` on the same carry");
    assert_eq!(judged("xs: [f64]", "y: f64", "y = for x in xs, carry c = 0.0 {\n    next c = x\n}"), NOTHING);
}

/// Spec 6.2 and cli.md: an `until` in a `for parallel` is `LC4004`, once per loop, with a carry or without; a `for` takes one.
#[test]
fn for_parallel_takes_no_until() {
    assert_eq!(judged("xs: [bool]", "y: [bool]", "y = for parallel x in xs {\n    collect x\n    until x\n}"), ["LC4004"]);
    assert_eq!(
        judged("xs: [bool]", "y: bool", "y = for parallel x in xs, carry c = false {\n    next c = x\n    until x\n}"),
        ["LC4004"],
        "once per loop"
    );
    assert_eq!(judged("xs: [bool]", "y: [bool]", "y = for x in xs {\n    collect x\n    until x\n}"), NOTHING);
}

/// Spec 6.3, the carry trap (#14): each expected value worked out by hand from the rule of the spec, a path from the carry to the
/// `until` that shares no node with the path from the carry to the value given to its `next`.
#[test]
fn the_carry_trap() {
    // `count_to` of #14: `done` reads `c`, the `next` is made apart.
    let trap = "n = loop carry c = 0 {\n    done = core.ge(c, 10)\n    next c = core.add(c, 1)\n    until done\n}";
    assert_eq!(judged("", "n: i32", trap), ["LC4107"]);
    let fixed = "n = loop carry c = 0 {\n    c1 = core.add(c, 1)\n    done = core.ge(c1, 10)\n    next c = c1\n    until done\n}";
    assert_eq!(judged("", "n: i32", fixed), NOTHING, "the fix of the spec");
    assert_eq!(
        judged(
            "",
            "n: i32",
            "n = loop carry c = 0 {\n    c1 = core.add(c, 1)\n    d = c1\n    done = core.ge(d, 10)\n    next c = d\n    until done\n}"
        ),
        NOTHING,
        "a new name is no node"
    );
    // The `until` reads the carry itself: no node at all on its path.
    assert_eq!(judged("", "n: bool", "n = loop carry c = false {\n    next c = core.not(c)\n    until c\n}"), ["LC4107"]);
    assert_eq!(judged("", "n: bool", "n = loop carry c = false {\n    next c = c\n    until c\n}"), NOTHING, "`next c = c`");
    // One node gives the `next` and what stops: it already computed the next value.
    let query = "s2, e2 = loop carry s = d, carry err = none {\n    v, s1, e = visa.query(s, \"a\", err: err)\n    done = core.gt(v, 1.0)\n    \
                 next s = s1\n    next err = e\n    until done\n}";
    assert_eq!(judged("d: visa.Session", "s2: visa.Session, e2: error", query), NOTHING);
    // A structure is one node, whatever its arms yield.
    let structure = "n = loop carry c = false {\n    next c, done = match c {\n        true => yield (false, true)\n        false => yield (true, false)\n    }\n    until done\n}";
    assert_eq!(judged("", "n: bool", structure), NOTHING);
    // An `events` reads what its arms read: the path from `c` through it to the `until` is apart from the `next`.
    let heard = "n = loop carry c = 0 {
    done = events {
        timeout 1 s => {
            d = core.ge(c, 10)
            yield d
        }
    }
                     next c = core.add(c, 1)
    until done
}";
    assert_eq!(judged("", "n: i32", heard), ["LC4107"]);
    // A `for` as a `loop`, once per carry.
    let late = "t = for x in xs, carry acc = 0.0 {\n    full = core.gt(acc, 2.0)\n    next acc = core.add(acc, x)\n    until full\n}";
    assert_eq!(judged("xs: [f64]", "t: f64", late), ["LC4107"]);
    let both = "t, u = for x in xs, carry a = 0.0, carry b = 0.0 {\n    s = core.add(a, b)\n    full = core.gt(s, 2.0)\n    \
                next a = core.add(a, x)\n    next b = core.add(b, x)\n    until full\n}";
    assert_eq!(judged("xs: [f64]", "t: f64, u: f64", both), ["LC4107", "LC4107"]);
    let early = "t = for x in xs, carry acc = 0.0 {\n    sum = core.add(acc, x)\n    full = core.gt(sum, 2.0)\n    next acc = sum\n    until full\n}";
    assert_eq!(judged("xs: [f64]", "t: f64", early), NOTHING, "the example of spec 6.2");
    // The previous value (decision of the owner, 2026-12-08): a `next` that the carry does not make gives no warning, the
    // rising edge as the difference of two readings.
    let rise =
        "n = for x in xs, carry prev = false {\n    low = core.not(prev)\n    rising = core.and(x, low)\n    next prev = x\n    until rising\n}";
    assert_eq!(judged("xs: [bool]", "n: bool", rise), NOTHING);
    let step = "n = for v in vs, carry prev = 0.0 {\n    d = core.sub(v, prev)\n    big = core.gt(d, 1.0)\n    next prev = v\n    until big\n}";
    assert_eq!(judged("vs: [f64]", "n: f64", step), NOTHING);
    assert_eq!(judged("", "y: f64", "y = loop carry v = 0.0 {\n    done = core.ge(v, 1.0)\n    next v = 1.0\n    until done\n}"), NOTHING);
    // The shape of `examples/projectile.lcf`: `landed` reads `ny`, the value given to `next y`, which the old `vy` makes.
    // The path from `vy` to the `until` passes through a value given to a `next`: no warning (decision of the owner).
    let projectile = "h, _ = loop carry y = 1.0, carry vy = 0.0 {\n    dy = core.mul(vy, 0.1)\n    ny = core.add(y, dy)\n    \
                      landed = core.le(ny, 0.0)\n    dvy = core.mul(-9.8, 0.1)\n    next vy = core.add(vy, dvy)\n    next y = ny\n    \
                      until landed\n}";
    assert_eq!(judged("", "h: f64", projectile), NOTHING);
    // A `next` that a node binds itself gives no value that a line reads: the path from `vy` to `landed` stays apart.
    let bound = "h, _ = loop carry y = 1.0, carry vy = 0.0 {\n    dy = core.mul(vy, 0.1)\n    landed = core.le(dy, 0.0)\n    \
                 next y = core.add(y, dy)\n    dvy = core.mul(-9.8, 0.1)\n    next vy = core.add(vy, dvy)\n    until landed\n}";
    assert_eq!(judged("", "h: f64", bound), ["LC4107"]);
    // The fix gives the lines rewritten from the program (spec 6.3), written by hand from `count_to` and `late`.
    let fixes = |inputs: &str, outputs: &str, body: &str| -> String {
        let text = format!("{USES}\nfn f({inputs}) -> ({outputs}) {{\n{body}\n}}");
        diagnostics(&[("f.lcf", text.as_str())]).iter().flat_map(|diagnostic| diagnostic.fixes.iter().map(|fix| fix.title.clone())).collect()
    };
    let count_to = "n = loop carry c = 0 {\n    done = core.ge(c, limit)\n    next c = core.add(c, 1)\n    until done\n}";
    let title = fixes("limit: i32", "n: i32", count_to);
    for line in ["`c1 = core.add(c, 1)`", "`done = core.ge(c1, limit)`", "`next c = c1`"] {
        assert!(title.contains(line), "{title}");
    }
    let title = fixes("xs: [f64]", "t: f64", late);
    for line in ["`acc1 = core.add(acc, x)`", "`full = core.gt(acc1, 2.0)`", "`next acc = acc1`"] {
        assert!(title.contains(line), "{title}");
    }
    // A `next` that names a value already: that name is read, and no line is added.
    let named = "n = loop carry c = false {\n    d = core.not(c)\n    next c = d\n    until c\n}";
    assert_eq!(fixes("", "n: bool", named), "Name the value given to `next c` and read it in the `until`: `until d`");
    // A label on the line of the `next` stays on that line.
    let labelled = "n = loop carry c = 0 {\n    done = core.ge(c, 10)\n    #inc: next c = core.add(c, 1)\n    until done\n}";
    let title = fixes("", "n: i32", labelled);
    for line in ["`#inc: c1 = core.add(c, 1)`", "`done = core.ge(c1, 10)`", "`next c = c1`"] {
        assert!(title.contains(line), "{title}");
    }
    // A name the function has already: the next number, `c2` (N-14).
    let clash =
        "n, _ = loop carry c = 0, carry c1 = 0 {\n    done = core.ge(c, 10)\n    next c = core.add(c, 1)\n    next c1 = c1\n    until done\n}";
    let title = fixes("", "n: i32", clash);
    for line in ["`c2 = core.add(c, 1)`", "`done = core.ge(c2, 10)`", "`next c = c2`"] {
        assert!(title.contains(line), "{title}");
    }
    // What cannot be written soundly gives the title alone, with the new name: a carry named like a unit, which the text of
    // its line writes as a unit too; a structure on the way, whose text is only its head (here an inner carry hides `c`).
    let unit = "n = loop carry s = 0 s {\n    done = core.ge(s, 10 s)\n    next s = core.add(s, 1 s)\n    until done\n}";
    assert_eq!(fixes("", "n: duration", unit), "Name the value given to `next s`, `s1`, and read it in the `until`");
    let hidden = "n = loop carry c = 0 {\n    k = loop carry c = c {\n        next c = c\n        until true\n    }\n    done = core.ge(k, 10)\n    \
                  next c = core.add(c, 1)\n    until done\n}";
    assert_eq!(fixes("", "n: i32", hidden), "Name the value given to `next c`, `c1`, and read it in the `until`");
    // A `next c = d` names the new value already: the title alone names `d`, not a new name.
    let named_hidden = "n = loop carry c = 0 {\n    d = core.add(c, 1)\n    k = loop carry j = c {\n        next j = j\n        until true\n    }\n    \
                        done = core.ge(k, 10)\n    next c = d\n    until done\n}";
    assert_eq!(fixes("", "n: i32", named_hidden), "Name the value given to `next c`, `d`, and read it in the `until`");
    // A line that makes the `next` of another carry is no line of the trap, and is not rewritten: here `g`, which also
    // stops the loop through `next z`; the trap goes through `h` alone.
    let other = "n, _ = loop carry c = 0, carry z = 0 {\n    g = core.mul(c, 2)\n    h = core.add(c, 3)\n    done = core.ge(h, g)\n    \
                 next z = g\n    next c = core.add(c, 1)\n    until done\n}";
    let title = fixes("", "n: i32", other);
    for line in ["`c1 = core.add(c, 1)`", "`h = core.add(c1, 3)`", "`next c = c1`"] {
        assert!(title.contains(line), "{title}");
    }
    assert!(!title.contains("core.mul"), "{title}");
    let text = &messages("xs: [f64]", "t: f64", late);
    assert!(text.first().is_some_and(|message| message.contains("`acc`")), "{text:?}");
}

#[test]
fn each_loop_that_traps_a_carry_of_one_name_gets_the_same_free_name() {
    // By hand, from spec 6.3 and `LC4107` in `docs/cli.md`: the function bears `c1`, `c2` and `c4`, so the new value of each
    // carry `c` is `c3`, the first number that no value of the function bears, the gap below `c4` included; `d` bears no
    // number, so its new value is `d1`. One warning per trapped carry, three, each with its own fix (#678).
    let trap = |carry: &str| {
        format!("_ = loop carry {carry} = 0 {{\n    done = core.ge({carry}, 10)\n    next {carry} = core.add({carry}, 1)\n    until done\n}}")
    };
    let body = format!("c1 = 1\nc2 = 2\nc4 = 4\n{}\n{}\n{}\nn = 1", trap("c"), trap("d"), trap("c"));
    let text = format!("{USES}\nfn f() -> (n: i32) {{\n{body}\n}}");
    let found = diagnostics(&[("f.lcf", text.as_str())]);
    let titles: Vec<&str> = found.iter().flat_map(|diagnostic| diagnostic.fixes.iter().map(|fix| fix.title.as_str())).collect();
    assert_eq!(found.iter().map(|diagnostic| diagnostic.code().as_str()).collect::<Vec<_>>(), ["LC4107"; 3], "{titles:?}");
    for (title, (carry, new)) in titles.iter().zip([("c", "c3"), ("d", "d1"), ("c", "c3")]) {
        for line in [format!("`{new} = core.add({carry}, 1)`"), format!("`done = core.ge({new}, 10)`"), format!("`next {carry} = {new}`")] {
            assert!(title.contains(&line), "{titles:?}");
        }
    }
}

#[test]
fn the_fresh_name_of_many_traps_is_searched_within_the_budget() {
    // 30,000 values `c1` … `c30000`, then 900 loops that each trap a carry `c` (#678), under the 1,000 diagnostics kept. By
    // hand, from spec 6.3: one `LC4107` per loop, each fix naming `c30001`, and nothing cut short. A search past every `cN`
    // again for each loop would take 900 × 30,001 tries from the work of pass 5, more than its 2^24 (`MIN_WORK`, since the
    // graph holds some 34,000 items, 64 each): the walk would stop early and say fewer.
    let values: String = (1..=30_000).map(|number| format!("c{number} = 0\n")).collect();
    let trap = "_ = loop carry c = 0 {\n    done = core.ge(c, 5)\n    next c = core.add(c, 1)\n    until done\n}\n";
    let text = format!("{USES}\nfn f() -> (r: i32) {{\n{values}{}r = 1\n}}", trap.repeat(900));
    let source = LibrarySource { files: vec![file("f.lcf", &text)], ..LibrarySource::new(String::new(), String::new(), Origin::Project) };
    let mut checked = check(source, &Shipped, &mut Interner::new(), &Limits::default());
    assert!(!checked.cut_short);
    checked.report.finish();
    let found = checked.report.diagnostics();
    assert_eq!(found.len(), 900);
    for diagnostic in found {
        assert_eq!(diagnostic.code().as_str(), "LC4107");
        assert!(diagnostic.fixes.iter().all(|fix| fix.title.contains("`next c = c30001`")), "{:?}", diagnostic.fixes);
    }
}

#[test]
fn an_err_output_wired_nowhere() {
    let (inputs, outputs) = ("d: visa.Session", "y: f64");
    assert_eq!(judged(inputs, outputs, "y, _, _ = visa.query(d, \"a\")"), ["LC4101"], "`_` wires it nowhere");
    assert_eq!(
        messages(inputs, outputs, "y, _, _ = visa.query(d, \"a\")"),
        ["the `err` output of `visa.query` is wired nowhere: an error would be lost (7.5)"]
    );
    assert_eq!(judged(inputs, outputs, "y, _, e = visa.query(d, \"a\")"), ["LC4101"], "a name that nothing reads");
    assert_eq!(judged(inputs, outputs, "y, _, e = visa.query(d, \"a\")\ne2 = e"), ["LC4101"], "a name for it, that nothing reads");
    assert_eq!(judged(inputs, outputs, "y, _, e = visa.query(d, \"a\")\n_ = e"), ["LC4101"]);
    assert_eq!(judged(inputs, outputs, "y = 1.0\nvisa.close(d)"), ["LC4101"], "a call alone (5.1)");
}

#[test]
fn the_output_of_errors_clear_is_not_judged() {
    let (inputs, outputs) = ("x: error", "y: f64");
    assert_eq!(judged(inputs, outputs, "y = 1.0\n_ = errors.clear(x)"), NOTHING, "always `none`: no error is lost (7.5)");
    assert_eq!(judged(inputs, outputs, "y = 1.0\ne = errors.clear(x)"), NOTHING, "a name that nothing reads");
    assert_eq!(judged(inputs, outputs, "y = 1.0\nerrors.clear(x)"), NOTHING, "a call alone (5.1)");
    assert_eq!(judged(inputs, outputs, "y = 1.0\n_ = errors.merge(x, none)"), ["LC4101"], "a merge can give an error");
    let own = [("clear.lcf", "fn clear(e: error) -> (err: error) {\n    err = e\n}")];
    assert_eq!(judged_with(&own, inputs, outputs, "y = 1.0\n_ = clear(x)"), ["LC4101"], "a function of this library named `clear`");
}

/// Spec 7.5 and A.2: these two only pass on the error they receive, so with no `err` given none can be lost.
#[test]
fn the_clock_loses_no_error_that_it_is_not_given() {
    let body = |line: &str| format!("y = 1.0\n{line}");
    let clock = |line: &str| judged_queues("x: error, s: timestamp", "y: f64", &body(line));
    for silent in [
        "t, _ = time.now()",
        "t, e = time.now()",
        "time.now()",
        "t, _ = time.now(after: x)",
        "d, _ = time.elapsed(s)",
        "d, _ = time.elapsed(s, after: x)",
    ] {
        assert_eq!(clock(silent), NOTHING, "{silent}");
    }
    // `none` written there is given too: the rule reads the call, not the value.
    for lost in [
        "t, _ = time.now(err: x)",
        "t, _ = time.now(x)",
        "t, e = time.now(err: x)",
        "time.now(err: x)",
        "t, _ = time.now(err: none)",
        "d, _ = time.elapsed(s, err: x)",
        "d, _ = time.elapsed(s, x)",
    ] {
        assert_eq!(clock(lost), ["LC4101"], "{lost}");
    }
    assert_eq!(judged_queues("x: error", "err: error", "t, err = time.now(err: x)"), NOTHING, "wired on");
    // A program of 0.9.0, where each gave its value alone.
    assert_eq!(clock("t = time.now()"), ["LC2103"]);
    assert_eq!(clock("d = time.elapsed(s)"), ["LC2103"]);
    // `always` alone says nothing of this: `queue.close` can fail.
    assert_eq!(judged_queues("q: queue<f64>", "y: f64", "y = 1.0\n_ = queue.close(q)"), ["LC4101"]);
}

/// The line of `f`, in a project whose sub-libraries are these.
fn judged_console(line: &str, sub_libraries: Vec<LibrarySource>) -> Vec<&'static str> {
    let text = format!("use console\n\nfn f(x: error) -> (y: f64) {{\n    y = 1.0\n    {line}\n}}");
    let source =
        LibrarySource { files: vec![file("f.lcf", &text)], sub_libraries, ..LibrarySource::new(String::new(), String::new(), Origin::Project) };
    let mut report = check(source, &Shipped, &mut Interner::new(), &Limits::default()).report;
    report.finish();
    report.diagnostics().iter().map(|diagnostic| diagnostic.code().as_str()).collect()
}

/// 7.5: `console.write_line` never fails, so a call that is not given `err` loses none; with one wired in, it warns as any call.
#[test]
fn a_line_written_loses_no_error_that_it_is_not_given() {
    for silent in
        ["console.write_line(\"a\")", "_ = console.write_line(\"a\")", "e = console.write_line(\"a\")", "console.write_line(\"a\", after: x)"]
    {
        assert_eq!(judged_console(silent, Vec::new()), NOTHING, "{silent}");
    }
    for lost in ["console.write_line(\"a\", err: x)", "_ = console.write_line(\"a\", err: x)", "e = console.write_line(\"a\", x)"] {
        assert_eq!(judged_console(lost, Vec::new()), ["LC4101"], "{lost}");
    }
}

/// A folder `console` of the project takes the place of the shipped library: nothing says that its function cannot fail, so it
/// warns as any other, written in LabCraft or not.
#[test]
fn a_console_of_the_project_warns_as_any_library() {
    for text in [
        WRITE_LINE,
        "use errors\n\nfn write_line(text: string, err: error = none) -> (err: error) {\n    err = errors.make(io.timeout, message: text)\n}",
    ] {
        let mut own = LibrarySource::new("console".to_owned(), "console".to_owned(), Origin::Project);
        own.files = vec![file("console/write_line.lcf", text)];
        assert!(judged_console("console.write_line(\"a\")", vec![own]).contains(&"LC4101"), "{text}");
    }
}

#[test]
fn what_wires_an_err_output() {
    let (inputs, outputs) = ("d: visa.Session", "y: f64, err: error");
    assert_eq!(judged(inputs, outputs, "y, _, err = visa.query(d, \"a\")"), NOTHING, "it binds an output");
    assert_eq!(judged(inputs, outputs, "y, _, e = visa.query(d, \"a\")\nerr = e"), NOTHING);
    assert_eq!(judged(inputs, outputs, "y, _, e = visa.query(d, \"a\")\ne2 = e\nerr = e2"), NOTHING, "through a name");
    assert_eq!(judged(inputs, outputs, "y, _, e = visa.query(d, \"a\")\nerr = errors.merge(e, none)"), NOTHING);
    let after = "y, _, e = visa.query(d, \"a\")\nt = core.add(y, 1.0, after: e)\nerr = none\n_ = t";
    assert_eq!(judged(inputs, outputs, after), NOTHING, "an order wire is a wire");
    let handled = "y, _, e = visa.query(d, \"a\")\nerr = handle e {\n    _ => yield none\n}";
    assert_eq!(judged(inputs, outputs, handled), NOTHING, "`handle` clears it on purpose");
}

#[test]
fn only_an_output_named_err_counts() {
    let other = [("g.lcf", "fn g() -> (status: error) {\n    status = none\n}")];
    assert_eq!(judged_with(&other, "", "y: f64", "_ = g()\ny = 1.0"), NOTHING);
}

#[test]
fn what_a_structure_gives_is_not_judged() {
    let body =
        "y, _ = loop carry v = 0.0, carry e: error = none {\n    done = core.ge(v, 1.0)\n    next v = 1.0\n    next e = none\n    until done\n}";
    assert_eq!(judged("", "y: f64", body), NOTHING);
}

const TWO_UNORDERED: &str = "a, _, e1 = visa.query(d, \"a\")\nb, _, e2 = visa.query(d, \"b\")\nerr = errors.merge(e1, e2)";

#[test]
fn two_nodes_on_a_resource_need_an_order() {
    let outputs = "a: f64, b: f64, err: error";
    assert_eq!(judged("d: visa.Session", outputs, TWO_UNORDERED), ["LC4102"]);
    assert_eq!(messages("d: visa.Session", outputs, TWO_UNORDERED), ["concurrent access to `d`: order by the error wire or `after:` (8.1)"]);
    let by_error = "a, _, e1 = visa.query(d, \"a\")\nb, _, err = visa.query(d, \"b\", err: e1)";
    assert_eq!(judged("d: visa.Session", outputs, by_error), NOTHING, "the error wire");
    let by_after = "a, _, e1 = visa.query(d, \"a\")\nb, _, e2 = visa.query(d, \"b\", after: e1)\nerr = errors.merge(e1, e2)";
    assert_eq!(judged("d: visa.Session", outputs, by_after), NOTHING, "an order wire");
    let by_label = "#one: a, _, e1 = visa.query(d, \"a\")\nb, _, e2 = visa.query(d, \"b\", after: #one)\nerr = errors.merge(e1, e2)";
    assert_eq!(judged("d: visa.Session", outputs, by_label), NOTHING, "a label");
}

#[test]
fn a_warning_comes_once_per_resource() {
    let body = "a, _, e1 = visa.query(d, \"a\")\nb, _, e2 = visa.query(d, \"b\")\nc, _, e3 = visa.query(d, \"c\")\nerr = errors.merge(e1, e2, e3)";
    assert_eq!(judged("d: visa.Session", "a: f64, b: f64, c: f64, err: error", body), ["LC4102"]);
}

#[test]
fn a_session_that_passes_through_a_node_is_the_same_resource() {
    let body = "a, d2, e1 = visa.query(d, \"a\")\nb, _, e2 = visa.query(d, \"b\", err: e1)\ne3 = visa.close(d2, err: e1)\nerr = errors.merge(e2, e3)";
    assert_eq!(judged("d: visa.Session", "a: f64, b: f64, err: error", body), ["LC4102"], "the session can close during the second query");
    let ordered = "a, d2, e1 = visa.query(d, \"a\")\nb, d3, e2 = visa.query(d2, \"b\", err: e1)\nerr = visa.close(d3, err: e2)";
    assert_eq!(judged("d: visa.Session", "a: f64, b: f64, err: error", ordered), NOTHING);
}

#[test]
fn the_name_of_the_output_says_nothing() {
    let body = "s, e1 = visa.renamed(d)\na, _, e2 = visa.query(d, \"a\", err: e1)\ne3 = visa.close(s, err: e1)\nerr = errors.merge(e2, e3)";
    assert_eq!(judged("d: visa.Session", "a: f64, err: error", body), ["LC4102"]);
}

#[test]
fn a_node_that_receives_two_sessions_continues_both() {
    let both = [(
        "join.lcf",
        "use visa\n\nfn join(a: visa.Session, b: visa.Session) -> (s: visa.Session, err: error) {\n    s = a\n    err = visa.close(b)\n}",
    )];
    let body = "s, e1 = join(a, b)\nx, _, e2 = visa.query(a, \"x\", err: e1)\ny, _, e3 = visa.query(s, \"y\", err: e1)\nerr = errors.merge(e2, e3)";
    assert_eq!(judged_with(&both, "a: visa.Session, b: visa.Session", "x: f64, y: f64, err: error", body), ["LC4102"]);
    let distinct = "x, _, e1 = visa.query(a, \"x\")\ny, _, e2 = visa.query(b, \"y\")\nerr = errors.merge(e1, e2)";
    assert_eq!(judged("a: visa.Session, b: visa.Session", "x: f64, y: f64, err: error", distinct), NOTHING, "two sessions are two resources");
}

#[test]
fn a_session_opened_here_is_a_resource_of_its_own() {
    let body =
        "d, e1 = visa.open(\"r\")\na, _, e2 = visa.query(d, \"a\", err: e1)\nb, _, e3 = visa.query(d, \"b\", err: e1)\nerr = errors.merge(e2, e3)";
    assert_eq!(judged("", "a: f64, b: f64, err: error", body), ["LC4102"]);
}

#[test]
fn a_name_for_a_session_and_a_carry_are_the_same_resource() {
    let named = "e = d\na, _, e1 = visa.query(e, \"a\")\nb, _, e2 = visa.query(d, \"b\")\nerr = errors.merge(e1, e2)";
    assert_eq!(judged("d: visa.Session", "a: f64, b: f64, err: error", named), ["LC4102"]);
    let carried = "s, x, e1 = loop carry c = d, carry v = 0.0, carry e: error = none {\n    q, c2, e2 = visa.query(c, \"a\", err: e)\n    done = core.ge(q, 1.0)\n    next c = c2\n    next v = q\n    next e = e2\n    until done\n}\ny, _, e3 = visa.query(d, \"b\")\nerr = errors.merge(e1, e3)\n_ = s\nz = core.add(x, y)";
    assert_eq!(judged("d: visa.Session", "z: f64, err: error", carried), ["LC4102"], "the loop and the node after it are not ordered");
}

#[test]
fn the_parts_of_a_struct_are_resources_and_the_struct_overlaps_them() {
    let bench = [
        ("Bench.lct", "use visa\n\ntype Bench = struct { dmm: visa.Session, source: visa.Session }"),
        ("use_all.lcf", "fn use_all(b: Bench, err: error = none) -> (err: error) {\n    err = err\n    _ = b\n}"),
    ];
    let inputs = "b: Bench";
    let parts = "x, _, e1 = visa.query(b.dmm, \"x\")\ny, _, e2 = visa.query(b.source, \"y\")\nerr = errors.merge(e1, e2)";
    assert_eq!(judged_with(&bench, inputs, "x: f64, y: f64, err: error", parts), NOTHING, "two different resources");
    let same = "x, _, e1 = visa.query(b.dmm, \"x\")\ny, _, e2 = visa.query(b.dmm, \"y\")\nerr = errors.merge(e1, e2)";
    assert_eq!(judged_with(&bench, inputs, "x: f64, y: f64, err: error", same), ["LC4102"]);
    let whole = "x, _, e1 = visa.query(b.dmm, \"x\")\ne2 = use_all(b)\nerr = errors.merge(e1, e2)";
    assert_eq!(judged_with(&bench, inputs, "x: f64, err: error", whole), ["LC4102"], "`bench` overlaps both");
    let text = format!("{USES}\nfn f(b: Bench) -> (x: f64, y: f64, err: error) {{\n{same}\n}}");
    let mut files = vec![("f.lcf", text.as_str())];
    files.extend_from_slice(&bench);
    let got: Vec<String> = diagnostics(&files).iter().map(|diagnostic| diagnostic.message.clone()).collect();
    assert_eq!(got, ["concurrent access to `b.dmm`: order by the error wire or `after:` (8.1)"]);
}

#[test]
fn two_arms_never_run_together() {
    let arms = "a, err = match s {\n    true => {\n        x, _, e1 = visa.query(d, \"x\")\n        yield (x, e1)\n    }\n    false => {\n        z, _, e2 = visa.query(d, \"z\")\n        yield (z, e2)\n    }\n}";
    assert_eq!(judged("d: visa.Session, s: bool", "a: f64, err: error", arms), NOTHING);
    let inside = "a, err = match s {\n    true => {\n        x, _, e1 = visa.query(d, \"x\")\n        z, _, e2 = visa.query(d, \"z\")\n        all = errors.merge(e1, e2)\n        w = core.add(x, z)\n        yield (w, all)\n    }\n    false => yield (0.0, none)\n}";
    assert_eq!(judged("d: visa.Session, s: bool", "a: f64, err: error", inside), ["LC4102"], "two nodes of one arm do");
    let outside = "b, _, e0 = visa.query(d, \"b\")\na, e1 = match s {\n    true => {\n        x, _, e2 = visa.query(d, \"x\")\n        yield (x, e2)\n    }\n    false => yield (0.0, none)\n}\nc = core.add(a, b)\nerr = errors.merge(e0, e1)";
    assert_eq!(judged("d: visa.Session, s: bool", "c: f64, err: error", outside), ["LC4102"], "an arm and the outside do");
}

#[test]
fn a_structure_is_ordered_by_what_opens_it() {
    let body = "b, _, e0 = visa.query(d, \"b\")\na, err = match s {\n    true => {\n        x, _, e2 = visa.query(d, \"x\", err: e0)\n        yield (x, e2)\n    }\n    false => yield (b, e0)\n}";
    assert_eq!(judged("d: visa.Session, s: bool", "a: f64, err: error", body), NOTHING);
}

#[test]
fn a_primitive_and_a_construction_do_not_reach_a_resource() {
    let picked = "e = core.select(s, a, b)\nx, _, err = visa.query(e, \"x\")";
    assert_eq!(judged("a: visa.Session, b: visa.Session, s: bool", "x: f64, err: error", picked), NOTHING);
    let continued = "e = core.select(s, a, b)\nx, _, e1 = visa.query(e, \"x\")\ny, _, e2 = visa.query(a, \"y\")\nerr = errors.merge(e1, e2)";
    assert_eq!(judged("a: visa.Session, b: visa.Session, s: bool", "x: f64, y: f64, err: error", continued), ["LC4102"], "what it moves continues");
}

#[test]
fn a_type_of_a_project_is_no_resource_before_its_manifest() {
    let own = [("h.lct", "type h = opaque"), ("g.lcf", "extern rust(crate: \"c\", function: \"g\")\nfn g(a: h, err: error = none) -> (err: error)")];
    let body = "e1 = g(a)\ne2 = g(a)\nerr = errors.merge(e1, e2)";
    assert_eq!(judged_with(&own, "a: h", "err: error", body), NOTHING);
}

#[test]
fn two_writes_of_an_element_need_an_order() {
    let body = "#one: x = ui.set(shown, a)\n#two: z = ui.set(shown, a)\ny = core.add(x, z)";
    assert_eq!(judged_panel("y: f64", body, "    indicator shown: numeric"), ["LC4103"]);
    let ordered = "#one: x = ui.set(shown, a)\n#two: z = ui.set(shown, a, after: #one)\ny = core.add(x, z)";
    assert_eq!(judged_panel("y: f64", ordered, "    indicator shown: numeric"), NOTHING);
    let arms = "y = match core.gt(a, 1.0) {\n    true => {\n        x = ui.set(shown, a)\n        yield x\n    }\n    false => {\n        z = ui.set(shown, a)\n        yield z\n    }\n}";
    assert_eq!(
        judged_panel("y: f64", &format!("c = core.gt(a, 1.0)\n{}", arms.replace("match core.gt(a, 1.0)", "match c")), "    indicator shown: numeric"),
        NOTHING
    );
    let reads = "x = ui.get(shown)\nz = ui.get(shown)\nw = ui.set(shown, a)\ny = core.add(core_x, z)";
    let reads = reads.replace("core_x", "x");
    assert_eq!(judged_panel("y: f64", &format!("{reads}\n_ = w"), "    control shown: numeric(default: 0.0)"), NOTHING, "a read is no write");
}

#[test]
fn a_body_of_for_parallel_uses_a_resource_from_outside() {
    let shared = "ys, es = for parallel c in cs {\n    y, _, e = visa.query(d, c)\n    collect y\n    collect e\n}";
    assert_eq!(judged("d: visa.Session, cs: [string]", "ys: [f64], es: [error]", shared), ["LC4104"]);
    assert_eq!(
        messages("d: visa.Session, cs: [string]", "ys: [f64], es: [error]", shared),
        ["this `for parallel` uses `d`, a resource from outside: its iterations have no order (8.1)"]
    );
    let twice = "ys, es = for parallel c in cs {\n    y, d2, e1 = visa.query(d, c)\n    e = visa.close(d2, err: e1)\n    collect y\n    collect e\n}";
    assert_eq!(judged("d: visa.Session, cs: [string]", "ys: [f64], es: [error]", twice), ["LC4104"], "once per loop");
}

#[test]
fn a_resource_born_in_the_body_is_its_own() {
    let own = "ys, es = for parallel r in rs {\n    d, e1 = visa.open(r)\n    y, d2, e2 = visa.query(d, \"a\", err: e1)\n    e = visa.close(d2, err: e2)\n    collect y\n    collect e\n}";
    assert_eq!(judged("rs: [string]", "ys: [f64], es: [error]", own), NOTHING);
    let element = "ys, es = for parallel s in ss {\n    y, _, e = visa.query(s, \"a\")\n    collect y\n    collect e\n}";
    assert_eq!(judged("ss: [visa.Session]", "ys: [f64], es: [error]", element), NOTHING, "each iteration has its element");
}

#[test]
fn a_body_of_for_parallel_writes_an_element() {
    let text = format!(
        "{USES}\nfn f(xs: [f64]) -> (ys: [f64]) {{\n    ys = for parallel x in xs {{\n        y = ui.set(shown, x)\n        collect y\n    }}\n}}\n\npanel {{\n    indicator shown: numeric\n}}"
    );
    let got: Vec<&str> = diagnostics(&[("f.lcf", text.as_str())]).iter().map(|diagnostic| diagnostic.code().as_str()).collect();
    assert_eq!(got, ["LC4104"]);
}

#[test]
fn two_reads_of_a_button() {
    let two = "x = ui.get(stop)\nz = ui.get(stop)\ny = core.or(x, z)";
    assert_eq!(judged_panel("y: bool", two, "    control stop: button"), ["LC4105"]);
    assert_eq!(judged_panel("y: bool", two, "    control stop: switch"), NOTHING, "a switch keeps its state");
    let one = "y = ui.get(stop)";
    assert_eq!(judged_panel("y: bool", one, "    control stop: button"), NOTHING);
    let arms = "c = core.gt(a, 1.0)\ny = match c {\n    true => {\n        x = ui.get(stop)\n        yield x\n    }\n    false => {\n        z = ui.get(stop)\n        yield z\n    }\n}";
    assert_eq!(judged_panel("y: bool", arms, "    control stop: button"), NOTHING, "only one of them runs");
}

/// Only a press that a read takes (`latched`, `released`) is seen by one read alone: a `held` button is the state of the hand, as a
/// switch (10).
#[test]
fn two_reads_of_a_button_by_its_mode() {
    let two = "x = ui.get(stop)
z = ui.get(stop)
y = core.or(x, z)";
    assert_eq!(judged_panel("y: bool", two, "    control stop: button(mode: held)"), NOTHING);
    assert_eq!(judged_panel("y: bool", two, "    control stop: button(mode: released)"), ["LC4105"]);
    assert_eq!(judged_panel("y: bool", two, "    control stop: button(mode: latched)"), ["LC4105"]);
    assert_eq!(judged_panel("y: bool", two, "    control stop: button(label: \"Stop\")"), ["LC4105"], "no mode is `latched`");
    assert_eq!(judged_panel("y: bool", two, "    control stop: button(label: \"Stop\", mode: held)"), NOTHING, "wherever the mode is written");
    // A mode that is no word is `LC5022` of pass 6 too, and reads as the default here.
    assert_eq!(judged_panel("y: bool", two, "    control stop: button(mode: nope)"), ["LC4105", "LC5022"]);
    assert_eq!(judged_panel("y: bool", two, "    control stop: button(mode: \"held\")"), ["LC4105", "LC5022"], "a text is no word, so the default");
    let more = "x = ui.get(stop)
z = ui.get(stop)
w = ui.get(stop)
y = core.or(x, z)";
    assert_eq!(judged_panel("y: bool", more, "    control stop: button(mode: held)"), NOTHING, "three reads too");
}

/// Every order of these lines says the same (5.2).
fn in_any_order(inputs: &str, outputs: &str, lines: &[&str]) -> Vec<&'static str> {
    fn orders(lines: &[String]) -> Vec<Vec<String>> {
        if lines.len() < 2 {
            return vec![lines.to_vec()];
        }
        let mut all = Vec::new();
        for index in 0..lines.len() {
            let mut rest = lines.to_vec();
            let first = rest.remove(index);
            for mut order in orders(&rest) {
                order.insert(0, first.clone());
                all.push(order);
            }
        }
        all
    }
    let lines: Vec<String> = lines.iter().map(|line| (*line).to_owned()).collect();
    let mut seen: Vec<Vec<&'static str>> = Vec::new();
    for order in orders(&lines) {
        let got = judged(inputs, outputs, &order.join("\n"));
        if !seen.contains(&got) {
            seen.push(got);
        }
    }
    assert_eq!(seen.len(), 1, "{seen:?}");
    seen.remove(0)
}

const QUERY_THEN_ARMS: [&str; 3] = [
    "b, _, e0 = visa.query(d, \"b\")",
    "a, e1 = match s {\n    true => {\n        x, _, e2 = visa.query(d, \"x\", err: e0)\n        yield (x, e2)\n    }\n    false => {\n        z, _, e3 = visa.query(d, \"z\")\n        yield (z, e3)\n    }\n}",
    "c = core.add(a, b)\nerr = errors.merge(e0, e1)",
];

#[test]
fn an_arm_that_reads_a_wire_does_not_hide_the_other_arm() {
    assert_eq!(in_any_order("d: visa.Session, s: bool", "c: f64, err: error", &QUERY_THEN_ARMS), ["LC4102"]);
    let swapped = QUERY_THEN_ARMS[1].replace("true =>", "HOLD =>").replace("false =>", "true =>").replace("HOLD =>", "false =>");
    let lines = [QUERY_THEN_ARMS[0], swapped.as_str(), QUERY_THEN_ARMS[2]];
    assert_eq!(in_any_order("d: visa.Session, s: bool", "c: f64, err: error", &lines), ["LC4102"], "an arm written first or second");
}

#[test]
fn arms_nested_are_judged_by_where_they_part() {
    let body = "a, err = match s {\n    true => {\n        y, e0 = match t {\n            true => {\n                x, _, e1 = visa.query(d, \"x\")\n                yield (x, e1)\n            }\n            false => {\n                z, _, e2 = visa.query(d, \"z\")\n                yield (z, e2)\n            }\n        }\n        yield (y, e0)\n    }\n    false => {\n        w, _, e3 = visa.query(d, \"w\")\n        yield (w, e3)\n    }\n}";
    assert_eq!(judged("d: visa.Session, s: bool, t: bool", "a: f64, err: error", body), NOTHING, "all three part somewhere");
    let beside = "a, err = match s {\n    true => {\n        y, e0 = match t {\n            true => {\n                x, _, e1 = visa.query(d, \"x\")\n                yield (x, e1)\n            }\n            false => yield (0.0, none)\n        }\n        v, _, e3 = visa.query(d, \"v\")\n        all = errors.merge(e0, e3)\n        w = core.add(y, v)\n        yield (w, all)\n    }\n    false => yield (0.0, none)\n}";
    assert_eq!(
        judged("d: visa.Session, s: bool, t: bool", "a: f64, err: error", beside),
        ["LC4102"],
        "an inner arm and what stands beside its `match`"
    );
}

#[test]
fn a_whole_struct_stays_to_be_compared_with_its_other_parts() {
    let bench = [
        ("Bench.lct", "use visa\n\ntype Bench = struct { dmm: visa.Session, source: visa.Session }"),
        ("use_all.lcf", "fn use_all(b: Bench, err: error = none) -> (err: error) {\n    err = err\n    _ = b\n}"),
    ];
    let parts = "e0 = use_all(b)\nx, _, e1 = visa.query(b.dmm, \"x\", err: e0)\nt1 = core.add(q, 1.0)\nt2 = core.add(t1, 1.0)\nt3 = core.add(t2, 1.0)\ny, _, e2 = visa.query(b.source, \"y\", after: t3)\nerr = errors.merge(e1, e2)\n_ = x";
    assert_eq!(judged_with(&bench, "b: Bench, q: f64", "y: f64, err: error", parts), ["LC4102"], "`use_all` and `b.source` have no order");
    let ordered = "e0 = use_all(b)\nx, _, e1 = visa.query(b.dmm, \"x\", err: e0)\ny, _, e2 = visa.query(b.source, \"y\", err: e1)\nz = core.add(x, y)\nerr = e2";
    assert_eq!(judged_with(&bench, "b: Bench", "z: f64, err: error", ordered), NOTHING);
}

#[test]
fn a_plain_field_of_a_struct_with_a_session_is_no_resource() {
    let rig = [
        ("Rig.lct", "use visa\n\ntype Rig = struct { dmm: visa.Session, limit: f64 }"),
        ("within.lcf", "fn within(x: f64) -> (y: f64) {\n    y = x\n}"),
    ];
    assert_eq!(judged_with(&rig, "r: Rig", "y: f64", "a = within(r.limit)\nb = within(r.limit)\ny = core.add(a, b)"), NOTHING);
    assert_eq!(
        judged_with(&rig, "r: Rig, xs: [f64]", "ys: [f64]", "ys = for parallel x in xs {\n    y = within(r.limit)\n    collect y\n}"),
        NOTHING
    );
}

#[test]
fn core_call_runs_a_function() {
    let g = [("g.lcf", "use visa\n\nfn g(s: visa.Session, err: error = none) -> (err: error) {\n    err = err\n    _ = s\n}")];
    let body = "e1 = core.call(g, d, none)\ne2 = core.call(g, d, none)\nerr = errors.merge(e1, e2)";
    assert_eq!(judged_with(&g, "d: visa.Session", "err: error", body), ["LC4102"]);
}

#[test]
fn what_a_loop_gives_continues_what_its_next_gives_too() {
    let body = "s, e1 = loop carry c = d, carry e: error = none {\n    q, o2, e2 = visa.query(o, \"a\", err: e)\n    done = core.ge(q, 1.0)\n    next c = o2\n    next e = e2\n    until done\n}\nx, _, e3 = visa.query(s, \"x\", err: e1)\ny, _, e4 = visa.query(o, \"y\", err: e1)\nz = core.add(x, y)\nerr = errors.merge(e3, e4)";
    assert_eq!(judged("d: visa.Session, o: visa.Session", "z: f64, err: error", body), ["LC4102"]);
}

#[test]
fn a_line_that_reads_a_carry_does_not_depend_on_where_its_next_stands() {
    let lines = [
        "p, _, e1 = visa.query(c, \"p\", err: e)",
        "q, o2, e2 = visa.query(o, \"q\", err: e1)",
        "done = core.ge(core_p, 1.0)",
        "next c = o2",
        "next v = q",
        "next e = e2",
        "until done",
    ];
    let mut bodies = Vec::new();
    for first in 0..lines.len() {
        let mut order: Vec<String> = lines.iter().map(|line| line.replace("core_p", "p")).collect();
        order.rotate_left(first);
        bodies
            .push(format!("s, v, e0 = loop carry c = d, carry v = 0.0, carry e: error = none {{\n{}\n}}\nerr = e0\ny = v\n_ = s", order.join("\n")));
    }
    let seen: Vec<Vec<&str>> = bodies.iter().map(|body| judged("d: visa.Session, o: visa.Session", "y: f64, err: error", body)).collect();
    assert!(seen.windows(2).all(|pair| pair[0] == pair[1]), "{seen:?}");
}

#[test]
fn the_element_of_a_parallel_loop_is_still_what_the_array_holds() {
    let then = "ys, es = for parallel s in ss {\n    y, _, e = visa.query(s, \"a\")\n    collect y\n    collect e\n}\none, e0 = array.get(ss, 0)\nx, _, e1 = visa.query(one, \"b\", err: e0)\nz = core.add(x, 1.0)\nerr = e1\n_ = ys\n_ = es\n_ = z";
    let text = format!("use array\n{USES}\nfn f(ss: [visa.Session]) -> (err: error) {{\n{then}\n}}");
    let got: Vec<&str> = diagnostics(&[("f.lcf", text.as_str())]).iter().map(|diagnostic| diagnostic.code().as_str()).collect();
    assert_eq!(got, ["LC4102"], "the loop and the node after it use one session");
    let two = "a, ea = for parallel s in ss {\n    y, _, e = visa.query(s, \"a\")\n    collect y\n    collect e\n}\nb, eb = for parallel s in ss {\n    y, _, e = visa.query(s, \"b\")\n    collect y\n    collect e\n}";
    assert_eq!(judged("ss: [visa.Session]", "a: [f64], ea: [error], b: [f64], eb: [error]", two), ["LC4102"], "two loops on one array");
}

#[test]
fn a_resource_born_in_an_inner_parallel_loop_is_its_own_in_the_outer_one() {
    let extra = [("g.lcf", "use visa\n\nfn g(ss: [visa.Session], err: error = none) -> (err: error) {\n    err = err\n    _ = ss\n}")];
    let body = "es = for parallel r in rs {\n    ss, oks = for parallel x in rs {\n        d, e0 = visa.open(x)\n        collect d\n        collect e0\n    }\n    e = g(ss)\n    _ = oks\n    collect e\n}";
    assert_eq!(judged_with(&extra, "rs: [string]", "es: [error]", body), NOTHING);
    let outer = "es = for parallel r in rs {\n    oks = for parallel x in rs {\n        y, _, e0 = visa.query(d, x)\n        _ = y\n        collect e0\n    }\n    _ = oks\n    _ = r\n    collect none\n}";
    assert_eq!(judged_with(&extra, "d: visa.Session, rs: [string]", "es: [error]", outer).len(), 2, "both loops use it from outside");
}

#[test]
fn a_warning_waits_for_the_errors_of_its_function() {
    let body = "y, _, e = visa.query(d, \"x\")\nerr = e1";
    assert_eq!(judged("d: visa.Session", "y: f64, err: error", body), ["LC2001"], "the typo is why `e` is not read");
    let twice = "y, _, e = visa.query(d, \"x\")\ny, _, e = visa.query(d, \"x\", err: e)\nerr = e";
    let got = judged("d: visa.Session", "y: f64, err: error", twice);
    assert!(!got.contains(&"LC4101"), "{got:?}");
}

#[test]
fn a_cycle_is_said_on_its_first_written_line() {
    let body = "y = match s {\n    true => {\n        z = core.add(y, 1.0)\n        yield z\n    }\n    false => yield 0.0\n}";
    let text = format!("{USES}\nfn f(s: bool) -> (y: f64) {{\n{body}\n}}");
    let found = diagnostics(&[("f.lcf", text.as_str())]);
    let [diagnostic] = found.as_slice() else { panic!("{found:?}") };
    assert_eq!(diagnostic.span.as_ref().map(|span| span.start.line), Some(9), "the `match`, not the line in its arm");
}

#[test]
fn an_output_of_another_resource_type_starts_a_new_resource() {
    let body = "h, e0 = visa.hand(d)\nx, _, e1 = visa.query(d, \"x\", err: e0)\ne2 = visa.press(h, err: e0)\nerr = errors.merge(e1, e2)";
    assert_eq!(judged("d: visa.Session", "x: f64, err: error", body), NOTHING);
}

#[test]
fn a_value_follows_many_sessions() {
    let inputs: Vec<String> = (0..16).map(|i| format!("s{i}: visa.Session")).collect();
    let items: Vec<String> = (0..16).map(|i| format!("s{i}")).collect();
    for last in ["s15", "s0"] {
        let body = format!(
            "all = [{}]\nfor_each, e0 = array.get(all, 0)\nx, _, e1 = visa.query(for_each, \"x\", err: e0)\ny, _, e2 = visa.query({last}, \"y\", err: e0)\nz = core.add(x, y)\nerr = errors.merge(e1, e2)",
            items.join(", ")
        );
        let text = format!("use array\n{USES}\nfn f({}) -> (z: f64, err: error) {{\n{body}\n}}", inputs.join(", "));
        let got: Vec<&str> = diagnostics(&[("f.lcf", text.as_str())]).iter().map(|diagnostic| diagnostic.code().as_str()).collect();
        assert_eq!(got, ["LC4102"], "{last}");
    }
}

#[test]
fn what_a_warning_names_does_not_depend_on_the_lines() {
    let bench = [
        ("Bench.lct", "use visa\n\ntype Bench = struct { dmm: visa.Session, source: visa.Session }"),
        ("use_b.lcf", "fn use_b(b: Bench, err: error = none) -> (err: error) {\n    err = err\n    _ = b\n}"),
    ];
    let lines = [
        "x, _, e0 = visa.query(b.dmm, \"x\")",
        "t1 = core.add(q, 1.0)",
        "e1 = use_b(b, err: e0)",
        "e2 = use_b(b, after: t1)",
        "err = errors.merge(e1, e2)",
        "y = x",
    ];
    let said = |body: String| -> Vec<String> {
        let text = format!("{USES}\nfn f(b: Bench, q: f64) -> (y: f64, err: error) {{\n{body}\n}}");
        let mut files = vec![("f.lcf", text.as_str())];
        files.extend_from_slice(&bench);
        let mut got: Vec<String> = diagnostics(&files).iter().map(|diagnostic| diagnostic.message.clone()).collect();
        got.sort();
        got
    };
    let first = said(lines.join("\n"));
    assert_eq!(first.len(), 2, "{first:?}");
    let mut rotated: Vec<&str> = lines.to_vec();
    for _ in 0..lines.len() {
        rotated.rotate_left(1);
        assert_eq!(said(rotated.join("\n")), first);
        let mut reversed = rotated.clone();
        reversed.reverse();
        assert_eq!(said(reversed.join("\n")), first);
    }
}

#[test]
fn a_parallel_loop_around_another_shares_what_the_array_holds() {
    let nested = "es = for parallel r in rs {\n    oks = for parallel t in ss {\n        y, _, e0 = visa.query(t, r)\n        _ = y\n        collect e0\n    }\n    _ = oks\n    collect none\n}";
    let got = messages("ss: [visa.Session], rs: [string]", "es: [error]", nested);
    assert_eq!(got, ["this `for parallel` uses `ss`, a resource from outside: its iterations have no order (8.1)"], "the outer loop");
    let rows = "es = for parallel row in m {\n    oks = for parallel t in row {\n        y, _, e0 = visa.query(t, \"a\")\n        _ = y\n        collect e0\n    }\n    _ = oks\n    collect none\n}";
    assert_eq!(judged("m: [[visa.Session]]", "es: [error]", rows), NOTHING, "each row is its loop's own, and each element too");
    let left = "es = for parallel r in rs {\n    got, oks = for parallel t in ss {\n        collect t\n        collect none\n    }\n    one, e0 = array.get(got, 0)\n    y, _, e1 = visa.query(one, r, err: e0)\n    _ = y\n    _ = oks\n    collect e1\n}";
    let text = format!("use array\n{USES}\nfn f(ss: [visa.Session], rs: [string]) -> (es: [error]) {{\n{left}\n}}");
    let found: Vec<&str> = diagnostics(&[("f.lcf", text.as_str())]).iter().map(|diagnostic| diagnostic.code().as_str()).collect();
    assert_eq!(found, ["LC4104"], "an element that left its loop, used in the one around it");
}

#[test]
fn a_parallel_loop_names_one_resource_whatever_the_lines() {
    let lines = ["x, _, e1 = visa.query(c, \"x\")", "y, _, e2 = visa.query(a, \"y\")", "z = core.add(x, y)", "collect z", "collect errors.merge"];
    let body = |order: &[&str]| {
        let text =
            order.iter().map(|line| line.replace("collect errors.merge", "e = errors.merge(e1, e2)\ncollect e")).collect::<Vec<_>>().join("\n");
        format!("ys, es = for parallel q in qs {{\n_ = q\n{text}\n}}")
    };
    let mut other = lines.to_vec();
    other.swap(0, 1);
    for order in [lines.to_vec(), other] {
        let got = messages("a: visa.Session, c: visa.Session, qs: [string]", "ys: [f64], es: [error]", &body(&order));
        assert_eq!(got, ["this `for parallel` uses `a`, a resource from outside: its iterations have no order (8.1)"]);
    }
}

#[test]
fn a_signature_with_an_error_waits_too() {
    let got = judged("d: visa.Session, d: visa.Session", "y: f64, er: error", "y, _, err = visa.query(d, \"a\")");
    assert_eq!(got, ["LC2019"], "the typo in `er` is why the `err` output reads nothing");
}

#[test]
fn a_chain_on_a_part_is_searched_once() {
    let bench = [
        ("Bench.lct", "use visa\n\ntype Bench = struct { dmm: visa.Session, source: visa.Session }"),
        ("use_b.lcf", "fn use_b(b: Bench, err: error = none) -> (err: error) {\n    err = err\n    _ = b\n}"),
    ];
    let mut lines = vec!["e0 = use_b(b)".to_owned()];
    for i in 0..8000 {
        lines.push(format!("x{i}, _, e{} = visa.query(b.dmm, \"x\", err: e{i})\n_ = x{i}", i + 1));
    }
    lines.push("a, _, ea = visa.query(o, \"a\")\nz, _, ez = visa.query(o, \"z\")\n_ = a\n_ = z\nerr = errors.merge(e8000, ea, ez)".to_owned());
    assert_eq!(
        judged_with(&bench, "b: Bench, o: visa.Session", "err: error", &lines.join("\n")),
        ["LC4102"],
        "the work allowed reaches the session `o`"
    );
}

#[test]
fn a_part_of_a_part_overlaps_what_holds_it() {
    let deep = [
        ("Inner.lct", "use visa\n\ntype Inner = struct { a: visa.Session, c: visa.Session }"),
        ("Outer.lct", "use visa\n\ntype Outer = struct { sub: Inner, other: visa.Session }"),
        ("use_i.lcf", "fn use_i(i: Inner, err: error = none) -> (err: error) {\n    err = err\n    _ = i\n}"),
    ];
    let conflict = "x, _, e0 = visa.query(o.sub.a, \"x\")\ne1 = use_i(o.sub)\ny = x\nerr = errors.merge(e0, e1)";
    assert_eq!(judged_with(&deep, "o: Outer", "y: f64, err: error", conflict), ["LC4102"]);
    let apart = "x, _, e0 = visa.query(o.sub.a, \"x\")\nz, _, e1 = visa.query(o.other, \"z\")\ny = core.add(x, z)\nerr = errors.merge(e0, e1)";
    assert_eq!(judged_with(&deep, "o: Outer", "y: f64, err: error", apart), NOTHING);
}

#[test]
fn what_holds_a_resource() {
    let held = [
        ("Rig.lct", "use visa\n\ntype Rig = struct { d: visa.Session }"),
        ("Held.lct", "use visa\n\ntype Held = enum { One(visa.Session), Nothing }"),
        ("use_rigs.lcf", "fn use_rigs(r: [Rig], err: error = none) -> (err: error) {\n    err = err\n    _ = r\n}"),
        ("use_held.lcf", "fn use_held(h: Held, err: error = none) -> (err: error) {\n    err = err\n    _ = h\n}"),
    ];
    let two = |call: &str| format!("e1 = {call}\ne2 = {call}\nerr = errors.merge(e1, e2)");
    assert_eq!(judged_with(&held, "r: [Rig]", "err: error", &two("use_rigs(r)")), ["LC4102"], "an array of structs");
    assert_eq!(judged_with(&held, "h: Held", "err: error", &two("use_held(h)")), ["LC4102"], "an enumeration with a variant that holds one");
}

#[test]
fn a_value_bound_out_of_a_variant_is_what_the_variant_holds() {
    let held = [
        ("Held.lct", "use visa\n\ntype Held = enum { One(visa.Session), Nothing }"),
        ("use_held.lcf", "fn use_held(h: Held, err: error = none) -> (err: error) {\n    err = err\n    _ = h\n}"),
    ];
    let body = "y, e1 = match h {\n    Held.One(s) => {\n        x, _, e0 = visa.query(s, \"x\")\n        yield (x, e0)\n    }\n    Held.Nothing => yield (0.0, none)\n}\ne2 = use_held(h)\nerr = errors.merge(e1, e2)";
    assert_eq!(judged_with(&held, "h: Held", "y: f64, err: error", body), ["LC4102"]);
}

#[test]
fn what_a_structure_gives_continues_what_it_held() {
    let by_match = "e, e0 = match s {\n    true => yield (a, none)\n    false => yield (a, none)\n}\nx, _, e1 = visa.query(e, \"x\", err: e0)\nz, _, e2 = visa.query(a, \"z\", err: e0)\ny = core.add(x, z)\nerr = errors.merge(e1, e2)";
    assert_eq!(judged("a: visa.Session, s: bool", "y: f64, err: error", by_match), ["LC4102"], "what the arms yield");
    let by_for = "got = for t in ts {\n    _ = t\n    collect a\n}\nfirst, e0 = array.get(got, 0)\nx, _, e1 = visa.query(first, \"x\", err: e0)\nz, _, e2 = visa.query(a, \"z\", err: e0)\ny = core.add(x, z)\nerr = errors.merge(e1, e2)";
    let text = format!("use array\n{USES}\nfn f(a: visa.Session, ts: [string]) -> (y: f64, err: error) {{\n{by_for}\n}}");
    let found: Vec<&str> = diagnostics(&[("f.lcf", text.as_str())]).iter().map(|diagnostic| diagnostic.code().as_str()).collect();
    assert_eq!(found, ["LC4102"], "what a loop collects");
}

#[test]
fn a_clause_of_a_for_orders_a_node_and_wires_an_error() {
    let body = "a, _, e1 = visa.query(d, \"a\")\nbs = for x in xs, carry e: error = e1 {\n    b, _, e2 = visa.query(d, x, err: e)\n    next e = e2\n    collect b\n}";
    assert_eq!(judged("d: visa.Session, xs: [string]", "a: f64, bs: [f64]", body).len(), 1, "LC2103: a target is missing");
    let right = "a, _, e1 = visa.query(d, \"a\")\nerr, bs = for x in xs, carry e: error = e1 {\n    b, _, e2 = visa.query(d, x, err: e)\n    next e = e2\n    collect b\n}";
    assert_eq!(
        judged("d: visa.Session, xs: [string]", "a: f64, err: error, bs: [f64]", right),
        NOTHING,
        "the carry reads `e1`, and the body waits for the clause"
    );
}

#[test]
fn an_err_output_of_a_primitive_counts() {
    let text = format!("use array\n{USES}\nfn f(xs: [f64]) -> (y: f64) {{\n    y, _ = array.get(xs, 0)\n}}");
    let found: Vec<&str> = diagnostics(&[("f.lcf", text.as_str())]).iter().map(|diagnostic| diagnostic.code().as_str()).collect();
    assert_eq!(found, ["LC4101"]);
}

#[test]
fn an_output_that_holds_a_session_can_be_read_back() {
    let body = "s = d\nx, _, e1 = visa.query(s, \"x\")\nz, _, e2 = visa.query(d, \"z\")\ny = core.add(x, z)\nerr = errors.merge(e1, e2)";
    assert_eq!(judged("d: visa.Session", "s: visa.Session, y: f64, err: error", body), ["LC4102"], "`s` binds an output, and reading it back is `d`");
}

#[test]
fn the_message_of_two_writes_names_the_element() {
    let text = format!(
        "{USES}\nfn f(a: f64 = 1.0) -> (y: f64) {{\n    x = ui.set(shown, a)\n    z = ui.set(shown, a)\n    y = core.add(x, z)\n}}\n\npanel {{\n    indicator shown: numeric\n}}"
    );
    let found: Vec<String> = diagnostics(&[("f.lcf", text.as_str())]).iter().map(|diagnostic| diagnostic.message.clone()).collect();
    assert_eq!(found, ["the panel element `shown` is written by two nodes with no order between them: order them by a wire or `after:` (8.1)"]);
}

#[test]
fn the_order_of_the_lines_changes_no_verdict() {
    let lines = ["a, _, e1 = visa.query(d, \"a\")", "b, _, e2 = visa.query(d, \"b\")", "err = errors.merge(e1, e2)"];
    for (first, second, third) in [(0, 1, 2), (0, 2, 1), (1, 0, 2), (1, 2, 0), (2, 0, 1), (2, 1, 0)] {
        let body = format!("{}\n{}\n{}", lines[first], lines[second], lines[third]);
        assert_eq!(judged("d: visa.Session", "a: f64, b: f64, err: error", &body), ["LC4102"], "{body}");
        assert_eq!(
            messages("d: visa.Session", "a: f64, b: f64, err: error", &body),
            ["concurrent access to `d`: order by the error wire or `after:` (8.1)"]
        );
    }
}

/// A `match` of `arms` arms, the last of which reads 1,000 inputs: they pass in on its node and in each arm, 1,000 × (1 + `arms`).
fn passed_into_arms(arms: usize) -> (String, String, String) {
    let inputs: Vec<String> = std::iter::once("c: i32".to_owned()).chain((0..1000).map(|i| format!("a{i}: f64"))).collect();
    let mut body = vec!["    y = match c {".to_owned()];
    body.extend((0..arms - 1).map(|k| format!("        {k} => yield []")));
    let all: Vec<String> = (0..1000).map(|i| format!("a{i}")).collect();
    body.push(format!("        _ => {{\n            r = [{}]\n            yield r\n        }}", all.join(", ")));
    body.push("    }".to_owned());
    (inputs.join(", "), "y: [f64]".to_owned(), body.join("\n"))
}

#[test]
fn the_values_passed_in_are_bounded_by_their_frames_and_their_regions() {
    // 1,000 × (1 + 999) is the limit itself, 1,000 × (1 + 1,000) = 1,001,000 one arm of values more.
    let (inputs, outputs, body) = passed_into_arms(999);
    assert_eq!(judged(&inputs, &outputs, &body), NOTHING);
    let (inputs, outputs, body) = passed_into_arms(1000);
    assert_eq!(judged(&inputs, &outputs, &body), ["LC4007"]);
    assert_eq!(
        messages(&inputs, &outputs, &body),
        ["the structures of this function pass in more than 1,000,000 values, the limit, 1,001,000 of them in this one: a value \
          counts on each frame and in each region it enters, each arm (spec 6)"]
    );
}

#[test]
fn the_values_passed_in_are_said_on_the_structure_that_weighs_the_most() {
    // The `match` weighs the limit itself, 1,000 × (1 + 999); the loop after it, `a0` on its node and in its region, 2 more:
    // the count passes the limit in the loop, which is counted last.
    let (inputs, outputs, body) = passed_into_arms(999);
    let lines =
        "    z = loop carry v = 0.0 {\n        w = core.add(v, a0)\n        done = core.gt(w, a0)\n        next v = w\n        until done\n    }";
    let body = format!("{body}\n{lines}");
    let outputs = format!("{outputs}, z: f64");
    let text = format!("{USES}\nfn f({inputs}) -> ({outputs}) {{\n{body}\n}}");
    let found = diagnostics(&[("f.lcf", text.as_str())]);
    assert_eq!(found.iter().map(|diagnostic| diagnostic.code().as_str()).collect::<Vec<_>>(), ["LC4007"]);
    // Lines 1 to 8 are the header, the uses and the signature; the `match` starts on line 9.
    assert_eq!(found[0].span.map(|span| span.start.line), Some(9), "on the `match`, not on the loop where the count passed the limit");
    assert!(found[0].message.contains("1,000,000 of them in this one"), "{}", found[0].message);
}

#[test]
fn of_two_structures_that_weigh_the_same_the_first_in_the_file_is_said() {
    // 500 values read in an inner `match` of 1,000 arms, inside an outer one of 1,000 arms: each value weighs 1 + 1,000 in
    // each. After 499 values, 998,998; the 500th brings the inner one to 999,999, under the limit, and the outer one past it,
    // at 1,001,000, where both weigh 500 × 1,001 = 500,500. The outer `match` comes first in the file, though its id, given at
    // the end of its line, is the greater.
    let inputs: Vec<String> = std::iter::once("c: i32".to_owned()).chain((0..500).map(|i| format!("a{i}: f64"))).collect();
    let mut body = vec!["    y = match c {".to_owned()];
    body.extend((0..999).map(|k| format!("        {k} => yield []")));
    body.push("        _ => {\n            k1 = 1\n            r = match k1 {".to_owned());
    body.extend((0..999).map(|k| format!("                {k} => yield []")));
    let all: Vec<String> = (0..500).map(|i| format!("a{i}")).collect();
    body.push(format!("                _ => {{\n                    q = [{}]\n                    yield q\n                }}", all.join(", ")));
    body.push("            }\n            yield r\n        }\n    }".to_owned());
    let text = format!("{USES}\nfn f({}) -> (y: [f64]) {{\n{}\n}}", inputs.join(", "), body.join("\n"));
    let found = diagnostics(&[("f.lcf", text.as_str())]);
    assert_eq!(found.iter().map(|diagnostic| diagnostic.code().as_str()).collect::<Vec<_>>(), ["LC4007"]);
    // Lines 1 to 8 are the header, the uses and the signature; the outer `match` starts on line 9, the inner one on 1,011.
    assert_eq!(found[0].span.map(|span| span.start.line), Some(9), "on the outer `match`: {}", found[0].message);
    assert!(found[0].message.contains("500,500 of them in this one"), "{}", found[0].message);
}

/// `g` has 999 parameters, each with its default, and one output: each `g()` written alone has 1,000 terminals.
fn calls_of_defaults(calls: usize) -> (String, String) {
    let params: Vec<String> = (0..999).map(|i| format!("p{i}: f64 = 1.0")).collect();
    let g = format!("{USES}\nfn g({}) -> (y: f64) {{\n    y = p0\n}}", params.join(", "));
    let body = "    g()\n".repeat(calls);
    (g, format!("{body}    y = a"))
}

#[test]
fn an_element_parameter_is_no_terminal_of_a_call() {
    // `g` has an element parameter, 999 parameters with a default and one output: by the rule (cli.md, `LC4008`; ir.md 4),
    // each `g(e: stop)` has 999 inputs and 1 output, 1,000 terminals, and 1,000 of them are the limit itself, with no
    // diagnostic. Counting the element parameter would make 1,001 each, 1,001,000 in all, past the limit.
    let params: Vec<String> = std::iter::once("e: element bool".to_owned()).chain((0..999).map(|i| format!("p{i}: f64 = 1.0"))).collect();
    let g = format!("{USES}\nfn g({}) -> (y: f64) {{\n    y = p0\n}}", params.join(", "));
    let body = "    g(e: stop)\n".repeat(1000);
    let f = format!("{USES}\nfn f(a: f64) -> (y: f64) {{\n{body}    y = a\n}}\n\npanel {{\n    control stop: switch\n}}");
    let found = diagnostics(&[("f.lcf", f.as_str()), ("g.lcf", g.as_str())]);
    assert_eq!(found.iter().map(|diagnostic| diagnostic.code().as_str()).collect::<Vec<_>>(), NOTHING, "{found:?}");
}

#[test]
fn the_terminals_of_the_calls_are_bounded_defaults_included() {
    // 1,000 calls of 1,000 terminals are the limit itself, one more call is past it.
    let (g, body) = calls_of_defaults(1000);
    assert_eq!(judged_with(&[("g.lcf", g.as_str())], "a: f64", "y: f64", &body), NOTHING);
    let (g, body) = calls_of_defaults(1001);
    let text = format!("{USES}\nfn f(a: f64) -> (y: f64) {{\n{body}\n}}");
    let found = diagnostics(&[("f.lcf", text.as_str()), ("g.lcf", g.as_str())]);
    assert_eq!(found.iter().map(|diagnostic| diagnostic.code().as_str()).collect::<Vec<_>>(), ["LC4008"]);
    // The calls weigh the same, and the first of them is said: on line 9, after the header, the uses and the signature.
    assert_eq!(found[0].span.map(|span| span.start.line), Some(9));
    assert_eq!(
        found[0].message,
        "the calls of this function have more than 1,000,000 terminals, the limit, 1,000 on this one: an input per parameter of what \
         it calls, defaults included, and an output per output (spec 4)"
    );
}

/// A function that uses queues (spec 8.3), with `use queue` and `use time`.
fn judged_queues(inputs: &str, outputs: &str, body: &str) -> Vec<&'static str> {
    let text = format!("use core\nuse errors\nuse notifier\nuse queue\nuse time\n\nfn f({inputs}) -> ({outputs}) {{\n{body}\n}}");
    let extra = "use queue\n\nfn drain(q: queue<f64>, err: error = none) -> (err: error) {\n    err = queue.close(q, err: err)\n}";
    diagnostics(&[("f.lcf", text.as_str()), ("drain.lcf", extra)]).iter().map(|diagnostic| diagnostic.code().as_str()).collect()
}

#[test]
fn a_queue_read_without_a_timeout_that_nothing_closes() {
    // Spec 8.3: made here, read with no `timeout:`, and no `queue.close` nor call of a function receives it.
    let read = "    q, e = queue.new<f64>(capacity: 4)\n    x, err = queue.dequeue(q, err: e)";
    assert_eq!(judged_queues("", "x: f64, err: error", read), ["LC4108"]);
    // Once per queue, whatever reads it.
    let twice = "    q, e = queue.new<f64>(capacity: 4)\n    x, e1 = queue.dequeue(q, err: e)\n    y, e2 = queue.dequeue(q, err: e1)\n    err = e2";
    assert_eq!(judged_queues("", "x: f64, y: f64, err: error", twice), ["LC4108"]);
    // Through a new name and a carry, it is still the same queue.
    let carried = "    q, e = queue.new<f64>(capacity: 4)\n    r = q\n    total, kept, err = loop carry acc = 0.0, carry c = r, carry e1 = e {\n        x, e2 = queue.dequeue(c, err: e1)\n        next acc = core.add(acc, x)\n        next c = c\n        next e1 = e2\n        until true\n    }";
    assert_eq!(judged_queues("", "total: f64, kept: queue<f64>, err: error", carried), ["LC4108"]);
}

#[test]
fn a_queue_that_is_closed_timed_or_passed_on_is_silent() {
    let closed = "    q, e = queue.new<f64>(capacity: 4)\n    e1 = queue.enqueue(q, 1.0, err: e)\n    e2 = queue.close(q, err: e1)\n    x, err = queue.dequeue(q, err: e2)";
    assert_eq!(judged_queues("", "x: f64, err: error", closed), NOTHING);
    let timed = "    q, e = queue.new<f64>(capacity: 4)\n    x, err = queue.dequeue(q, timeout: 1 s, err: e)";
    assert_eq!(judged_queues("", "x: f64, err: error", timed), NOTHING);
    // A function written in LabCraft that receives it could close it.
    let passed = "    q, e = queue.new<f64>(capacity: 4)\n    e1 = drain(q, err: e)\n    x, err = queue.dequeue(q, err: e1)";
    assert_eq!(judged_queues("", "x: f64, err: error", passed), NOTHING);
    // The queue of a reply, sent in a request: who receives it can close it (spec 8.3).
    let reply = "    requests, e = queue.new<queue<f64>>(capacity: 4)\n    reply, e1 = queue.new<f64>(capacity: 1, err: e)\n    e2 = queue.enqueue(requests, reply, err: e1)\n    x, err = queue.dequeue(reply, err: e2)";
    assert_eq!(judged_queues("", "x: f64, err: error", reply), NOTHING);
    // A queue that a notifier holds, closed through it, is closed.
    let held = "    q, e = queue.new<f64>(capacity: 4)\n    n = notifier.new(initial: q)\n    r = notifier.latest(n)\n    e1 = queue.close(r, err: e)\n    x, err = queue.dequeue(q, err: e1)";
    assert_eq!(judged_queues("", "x: f64, err: error", held), NOTHING);
    // A queue it did not make: its caller may close it.
    let given = "    x, err = queue.dequeue(q)";
    assert_eq!(judged_queues("q: queue<f64>", "x: f64, err: error", given), NOTHING);
}

#[test]
fn a_queue_shared_by_two_branches_is_no_concurrent_access() {
    // A queue is a channel, not a resource (spec 8.3): two writers give no `LC4102`.
    let shared = "    q, e = queue.new<f64>(capacity: 4)\n    a = queue.enqueue(q, 1.0, err: e)\n    b = queue.enqueue(q, 2.0, err: e)\n    c = queue.close(q, after: (a, b))\n    err = errors.merge(a, b, c)";
    assert_eq!(judged_queues("", "err: error", shared), NOTHING);
}

/// A function with a panel that waits on `events` (spec 6.5), with `use notifier` and `use time`.
fn judged_events(inputs: &str, outputs: &str, body: &str) -> Vec<&'static str> {
    let panel = "    control start: button\n    control stop: button\n    control hold: button(mode: held)\n    control level: numeric(default: 0.0)\n    indicator shown: led(default: false)";
    let text = format!("use core\nuse notifier\nuse time\nuse ui\n\nfn f({inputs}) -> ({outputs}) {{\n{body}\n}}\n\npanel {{\n{panel}\n}}");
    diagnostics(&[("f.lcf", text.as_str())]).iter().map(|diagnostic| diagnostic.code().as_str()).collect()
}

/// An `events` of one arm on `source`, which gives `true`, bound to `name`.
fn one_events(name: &str, source: &str) -> String {
    format!("{name} = events {{\n    {source} => yield true\n}}")
}

#[test]
fn one_events_per_loop_and_one_outside_them() {
    // Spec 6.5: two in the body of one loop, an arm of a `match` of it included, share its events (`LC4009`), on the second.
    let two = "_ = loop {\n    a = events {\n        start => yield true\n    }\n    b = events {\n        stop => yield true\n    }\n    until b\n}\nn = 0";
    assert_eq!(judged_events("", "n: i32", two), ["LC4009"]);
    let in_an_arm = "_ = loop {\n    a = events {\n        start => yield true\n    }\n    _ = match a {\n        true => {\n            b = events {\n                stop => yield true\n            }\n        }\n        false => {}\n    }\n    until a\n}\nn = 0";
    assert_eq!(judged_events("", "n: i32", in_an_arm), ["LC4009"]);
    // A loop inside it has a body of its own.
    let nested = "_ = loop {\n    a = events {\n        start => yield true\n    }\n    _ = loop {\n        b = events {\n            stop => yield true\n        }\n        until b\n    }\n    until a\n}\nn = 0";
    assert_eq!(judged_events("", "n: i32", nested), NOTHING);
    // Two in the body of the function, outside its loops; one there and one in a loop is fine.
    assert_eq!(judged_events("", "a: bool, b: bool", &format!("{}\n{}", one_events("a", "start"), one_events("b", "stop"))), ["LC4009"]);
    let apart = format!("{}\n_ = loop {{\n    b = events {{\n        stop => yield true\n    }}\n    until b\n}}", one_events("a", "start"));
    assert_eq!(judged_events("", "a: bool", &apart), NOTHING);
    // None in a `for parallel`, whose iterations would share one queue.
    let parallel = "_ = for parallel k in 0..3 {\n    a = events {\n        start => yield true\n    }\n}\nn = 0";
    assert_eq!(judged_events("", "n: i32", parallel), ["LC4009"]);
}

#[test]
fn the_sources_of_an_events() {
    // R-23: an indicator, a value that is not a notifier, a source twice, a second `timeout` (`LC4011`); an unknown name
    // (`LC2010`).
    assert_eq!(judged_events("", "a: bool", &one_events("a", "shown")), ["LC4011"]);
    assert_eq!(judged_events("x: f64", "a: bool", &one_events("a", "x")), ["LC4011"]);
    // Each on its arm, `x => yield true` on line 10, after `labcraft 1` and a blank line (cli.md 4.2, `span`), not on the name of its source.
    let text = format!(
        "use core
use notifier
use time
use ui

fn f(x: f64) -> (a: bool) {{
{}
}}
",
        one_events("a", "x")
    );
    let found = diagnostics(&[("f.lcf", text.as_str())]);
    let span = found[0].span.map(|span| (span.start.line, span.start.column, span.end.line, span.end.column));
    assert_eq!(span, Some((10, 5, 10, 20)), "{}", found[0].message);
    assert_eq!(judged_events("", "a: bool", "a = events {\n    stop => yield true\n    stop => yield false\n}"), ["LC4011"]);
    let timeouts = "a = events {\n    timeout 1 s => yield true\n    timeout 2 s => yield false\n}";
    assert_eq!(judged_events("", "a: bool", timeouts), ["LC4011"]);
    assert_eq!(judged_events("", "a: bool", &one_events("a", "nowhere")), ["LC2010"]);
    // A notifier, a control and a duration that the frame sees are sources; `timeout(x)` names a source called `timeout`.
    let good = "n = notifier.new(initial: 1.0)\nwait = 1 s\na, v = events {\n    n(x) => yield (false, x)\n    level(l) => yield (false, l)\n    stop => yield (true, 0.0)\n    timeout wait => yield (false, 0.0)\n}";
    assert_eq!(judged_events("", "a: bool, v: f64", good), NOTHING);
    // A duration that is no duration.
    assert!(!judged_events("", "a: bool", "a = events {\n    timeout 1.0 => yield true\n}").is_empty());
}

/// The input `a` of `judged_panel`, hidden by a line of the body of a loop that waits on the element of `a`.
const HIDDEN_BY_A_LINE: &str =
    "y = for x in [1.0, 2.0] {\n    a = core.abs(x)\n    w = events {\n        a(v) => yield v\n    }\n    z = core.add(w, a)\n    last z\n}";

#[test]
fn the_element_of_an_input_is_no_source_whatever_hides_its_name() {
    // R-23: the source is the element "even if a value has the same name", so what a body binds (R-3) changes no answer.
    let of_input = "    control a: numeric";
    let rows = [
        ("hidden by a line of a loop", "y: f64", HIDDEN_BY_A_LINE, of_input, "LC4011"),
        (
            "hidden by a carry",
            "y: f64",
            "y = loop carry a = 0.0 {\n    w = events {\n        a(v) => yield v\n    }\n    next a = w\n    until true\n}",
            of_input,
            "LC4011",
        ),
        (
            "hidden by the variable of a `for`",
            "y: f64",
            "y = for a in [1.0, 2.0] {\n    w = events {\n        a(v) => yield v\n    }\n    last w\n}",
            of_input,
            "LC4011",
        ),
        (
            "hidden by a line of an arm",
            "y: f64",
            "high = core.gt(a, 0.0)\ny = match high {\n    true => {\n        a = 2.0\n        w = events {\n            a(v) => yield v\n        }\n        z = core.add(w, a)\n        yield z\n    }\n    false => yield 0.0\n}",
            of_input,
            "LC4011",
        ),
        // The second `events` is in a loop of its own, so there is no `LC4009` (6.5).
        (
            "hidden by the binding of a pattern",
            "y: f64",
            "y = events {\n    stop(a) => {\n        w = loop {\n            b = events {\n                a(v) => yield v\n            }\n            last b\n            until true\n        }\n        yield w\n    }\n}",
            "    control a: numeric\n    control stop: button",
            "LC4011",
        ),
        ("not hidden", "y: f64", "y = events {\n    a(v) => yield v\n}", of_input, "LC4011"),
        (
            "the element of an output, hidden",
            "y: f64",
            "y = for x in [1.0, 2.0] {\n    y = core.abs(x)\n    w = events {\n        y(v) => yield v\n    }\n    z = core.add(w, y)\n    last z\n}",
            "    indicator y: numeric",
            "LC4011",
        ),
        (
            "the element of an input and an output of one name, hidden",
            "a: f64",
            "a = for x in [1.0, 2.0] {\n    a = core.abs(x)\n    w = events {\n        a(v) => yield v\n    }\n    z = core.add(w, a)\n    last z\n}",
            of_input,
            "LC4011",
        ),
        // Neither an input nor an output: R-1 refuses the value, and the arm is right.
        (
            "an element that exists only live",
            "y: f64",
            "y = for x in [1.0, 2.0] {\n    level = core.abs(x)\n    w = events {\n        level(v) => yield v\n    }\n    z = core.add(w, level)\n    last z\n}",
            "    control level: numeric(default: 0.0)",
            "LC2014",
        ),
    ];
    let mut wrong = Vec::new();
    for (case, outputs, body, panel, expected) in rows {
        let found = judged_panel(outputs, body, panel);
        if found != [expected] {
            wrong.push(format!("{case}: {found:?}, not [{expected:?}]"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn an_arm_on_the_element_of_a_hidden_input_is_said_on_the_arm() {
    // `a(v) => yield v` on line 12, after `labcraft 1`, a blank line, `USES`, a blank line, `fn` and three lines of the body.
    let text = format!("{USES}\nfn f(a: f64 = 1.0) -> (y: f64) {{\n{HIDDEN_BY_A_LINE}\n}}\n\npanel {{\n    control a: numeric\n}}");
    let found = diagnostics(&[("f.lcf", text.as_str())]);
    let said: Vec<_> = found
        .iter()
        .map(|diagnostic| {
            let span = diagnostic.span.map(|span| (span.start.line, span.start.column, span.end.line, span.end.column));
            (diagnostic.message.as_str(), span)
        })
        .collect();
    let message = "`a` cannot be the source of an arm: it is the element of an input, read once as the call starts (6.5, R-23)";
    assert_eq!(said, [(message, Some((12, 9, 12, 24)))]);
}

#[test]
fn a_read_and_an_arm_on_one_button_see_one_press_twice() {
    // Spec 6.5, 10: a `ui.get` of a button that an arm names (`LC4105`); a `held` button is not taken by a read.
    let both = "p = ui.get(stop)\na = events {\n    stop => yield true\n}";
    assert_eq!(judged_events("", "a: bool, p: bool", both), ["LC4105"]);
    let held = "p = ui.get(hold)\na = events {\n    hold(h) => yield h\n}";
    assert_eq!(judged_events("", "a: bool, p: bool", held), NOTHING);
    // Two arms of two `events` on one button give none.
    let two = format!("{}\n_ = loop {{\n    b = events {{\n        stop => yield true\n    }}\n    until b\n}}", one_events("a", "stop"));
    assert_eq!(judged_events("", "a: bool", &two), NOTHING);
}
