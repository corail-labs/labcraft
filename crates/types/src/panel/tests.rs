//! The expected values are those of spec 10 and 11.5, read by hand.

use super::*;

fn kind_of(name: &str) -> &'static Kind {
    kind(name).unwrap_or_else(|| panic!("no kind {name}"))
}

#[test]
fn the_table_holds_the_nine_kinds_of_spec_10() {
    let names: Vec<&str> = names().collect();
    assert_eq!(names, ["numeric", "text_box", "button", "switch", "dropdown", "led", "chart", "graph", "error"]);
    assert_eq!(kind("table"), None);
    assert_eq!(kind("Button"), None, "a name is written as it is");
}

#[test]
fn each_kind_takes_the_directions_of_spec_10() {
    let directions = |name: &str| {
        let kind = kind_of(name);
        (kind.takes_direction(true), kind.takes_direction(false))
    };
    for both in ["numeric", "text_box", "switch", "dropdown"] {
        assert_eq!(directions(both), (true, true), "{both}");
    }
    assert_eq!(directions("button"), (true, false));
    for indicator in ["led", "chart", "graph", "error"] {
        assert_eq!(directions(indicator), (false, true), "{indicator}");
    }
}

#[test]
fn a_kind_that_holds_one_type_gives_it() {
    assert_eq!(kind_of("button").one_type(), Some(Ty::Bool));
    assert_eq!(kind_of("switch").one_type(), Some(Ty::Bool));
    assert_eq!(kind_of("text_box").one_type(), Some(Ty::String));
    assert_eq!(kind_of("error").one_type(), Some(Ty::ErrorValue));
    for several in ["numeric", "dropdown", "led", "chart", "graph"] {
        assert_eq!(kind_of(several).one_type(), None, "{several}");
    }
}

#[test]
fn each_kind_takes_its_arguments() {
    for kind in KINDS {
        let names: Vec<&str> = kind.arguments.iter().map(|argument| argument.name).collect();
        let own: &[&str] = match kind.name {
            "numeric" => &["format"],
            "button" => &["mode"],
            "chart" => &["history"],
            _ => &[],
        };
        assert_eq!(names, [&["default", "label"][..], own].concat(), "{}", kind.name);
    }
    let judged: Vec<&str> = KINDS.iter().flat_map(|kind| kind.arguments).filter(|argument| argument.judged).map(|argument| argument.name).collect();
    assert!(judged.iter().all(|name| matches!(*name, "default" | "mode")), "{judged:?}");
    let history = kind_of("chart").argument("history").map(|argument| (argument.takes, argument.default));
    assert_eq!(history, Some((Takes::Integer { least: 1, most: 100_000 }, Some("500"))));
    assert_eq!(kind_of("button").argument("mode").and_then(|argument| argument.default), Some("latched"));
    assert_eq!(kind_of("led").argument("mode"), None);
}

#[test]
fn a_button_reads_its_mode() {
    assert_eq!(press("button", None), Some(Press::Latched));
    assert_eq!(press("button", Some("latched")), Some(Press::Latched));
    assert_eq!(press("button", Some("held")), Some(Press::Held));
    assert_eq!(press("button", Some("released")), Some(Press::Released));
    assert_eq!(press("button", Some("pushed")), Some(Press::Latched), "refused by `check`, read as the default");
    assert_eq!(press("switch", None), None);
    assert_eq!(press("switch", Some("held")), None);
    assert_eq!(press("other", None), None);
    assert!(Press::Latched.is_taken_by_a_read() && Press::Released.is_taken_by_a_read() && !Press::Held.is_taken_by_a_read());
    assert_eq!(
        Press::WORDS.iter().map(|word| Press::of_word(word)).collect::<Vec<_>>(),
        [Some(Press::Latched), Some(Press::Held), Some(Press::Released)]
    );
    assert_eq!(Press::ALL.map(Press::word), Press::WORDS);
    assert_eq!(Press::default().word(), "latched");
}

#[test]
fn the_nearest_mode_is_the_fix_of_lc5022() {
    let nearest = |word: &str| Press::nearest(word).word();
    assert_eq!(nearest("latch"), "latched");
    assert_eq!(nearest("hold"), "held");
    assert_eq!(nearest("release"), "released");
    assert_eq!(nearest("Held"), "held");
    // Distances worked out apart, in Python: 6 from `latched`, 5 from `held`, 7 from `released`.
    assert_eq!(nearest("toggle"), "held");
    assert_eq!(nearest(""), "held", "4 from `held`, the shortest");
    assert_eq!(nearest(&"x".repeat(100_000)), "latched", "64 from each: the first");
}

#[test]
fn a_write_presses_or_releases_as_the_mode_says() {
    // (held down after, what the next read sees), from spec 10.
    for was_down in [false, true] {
        assert_eq!(Press::Latched.on_write(was_down, true), (false, Some(true)));
        assert_eq!(Press::Latched.on_write(was_down, false), (false, Some(false)));
        assert_eq!(Press::Held.on_write(was_down, true), (false, Some(true)));
        assert_eq!(Press::Held.on_write(was_down, false), (false, Some(false)));
        assert_eq!(Press::Released.on_write(was_down, true), (true, None), "held down, it reads what it read");
    }
    assert_eq!(Press::Released.on_write(true, false), (false, Some(true)), "the release counts the press");
    assert_eq!(Press::Released.on_write(false, false), (false, None), "a release of a button not held down changes nothing");
    assert!(!Press::Latched.takes_a_release() && Press::Held.takes_a_release() && Press::Released.takes_a_release());
}

/// A size as a pair, as 11.5 writes it.
type Pair = (i64, i64);

#[test]
fn the_sizes_are_those_of_11_5() {
    let sizes: Vec<(&str, Pair, Pair)> =
        KINDS.iter().map(|kind| (kind.name, (kind.size.width, kind.size.height), (kind.least.width, kind.least.height))).collect();
    assert_eq!(
        sizes,
        [
            ("numeric", (144, 48), (64, 40)),
            ("text_box", (160, 48), (64, 40)),
            ("button", (96, 40), (48, 24)),
            ("switch", (64, 48), (48, 40)),
            ("dropdown", (144, 48), (64, 40)),
            ("led", (64, 48), (24, 40)),
            ("chart", (320, 200), (120, 96)),
            ("graph", (320, 200), (120, 96)),
            ("error", (240, 80), (120, 48)),
        ]
    );
    assert_eq!((OTHER_SIZE, OTHER_LEAST), (Size { width: 144, height: 48 }, Size { width: 64, height: 40 }));
}

fn rect(x: i64, y: i64, width: i64, height: i64) -> Rect {
    Rect { x, y, size: Size { width, height } }
}

#[test]
fn free_elements_stack_from_the_top() {
    let entries = [
        Entry { kind: "numeric", at: None, size: None },
        Entry { kind: "button", at: None, size: None },
        Entry { kind: "gauge", at: None, size: None },
    ];
    // 0, then 0 + 48 + 8, then 56 + 40 + 8.
    assert_eq!(places(&entries), [rect(0, 0, 144, 48), rect(0, 56, 96, 40), rect(0, 104, 144, 48)]);
    assert_eq!(places(&[]), []);
}

#[test]
fn free_elements_go_under_the_lowest_fixed_one() {
    // The example of 11.5, then a free `led`: the lowest bottom edge is that of `stop_button`, 248 + 40.
    let entries = [
        Entry { kind: "button", at: Some((0, 248)), size: None },
        Entry { kind: "led", at: None, size: None },
        Entry { kind: "chart", at: Some((0, 0)), size: Some(Size { width: 480, height: 240 }) },
    ];
    assert_eq!(places(&entries), [rect(0, 248, 96, 40), rect(0, 296, 64, 48), rect(0, 0, 480, 240)]);
    // A fixed element above the origin still counts by its bottom edge.
    let above = [Entry { kind: "numeric", at: Some((40, -100)), size: None }, Entry { kind: "numeric", at: None, size: None }];
    assert_eq!(places(&above), [rect(40, -100, 144, 48), rect(0, -44, 144, 48)]);
}

#[test]
fn a_free_element_is_at_its_default_size() {
    let entries = [Entry { kind: "numeric", at: None, size: Some(Size { width: 400, height: 400 }) }];
    assert_eq!(places(&entries), [rect(0, 0, 144, 48)]);
}

#[test]
fn the_nearest_word_is_one_of_those_given() {
    assert_eq!(nearest_word("helt", Press::WORDS), Some("held"));
    assert_eq!(nearest_word("x", &[]), None);
    assert_eq!(judged_on("mode").map(|kind| kind.name), Some("button"));
    assert_eq!(judged_on("default"), None, "every kind takes it");
    assert_eq!(judged_on("history"), None, "only the drawing reads it");
}

#[test]
fn a_size_below_the_least_is_drawn_at_the_least() {
    let small = Some(Size { width: 10, height: 100 });
    assert_eq!(kind_of("chart").drawn_size(small), Size { width: 120, height: 100 });
    let entries = [Entry { kind: "unknown", at: Some((0, 0)), size: Some(Size { width: 0, height: -5 }) }];
    assert_eq!(places(&entries), [rect(0, 0, 64, 40)]);
}

#[test]
fn places_do_not_overflow() {
    let entries = [Entry { kind: "numeric", at: Some((0, i64::MAX - 1)), size: None }, Entry { kind: "numeric", at: None, size: None }];
    assert_eq!(places(&entries), [rect(0, i64::MAX - 1, 144, 48), rect(0, i64::MAX, 144, 48)]);
}

#[test]
fn a_chart_keeps_the_history_written_within_its_bounds_or_500() {
    assert_eq!(history("chart", None), Some(500));
    assert_eq!(history("chart", Some((false, "20"))), Some(20));
    assert_eq!(history("chart", Some((false, "100_000"))), Some(100_000));
    assert_eq!(history("chart", Some((false, "0x10"))), Some(16));
    // Beyond its bounds, or not an integer: drawn as if it were not written (spec 10, `LC5021`).
    assert_eq!(history("chart", Some((false, "0"))), Some(500));
    assert_eq!(history("chart", Some((false, "100001"))), Some(500));
    assert_eq!(history("chart", Some((true, "5"))), Some(500));
    assert_eq!(history("chart", Some((false, "five"))), Some(500));
}

#[test]
fn only_a_chart_keeps_a_history() {
    for other in ["numeric", "button", "graph", "led"] {
        assert_eq!(history(other, Some((false, "20"))), None, "{other}");
    }
    assert_eq!(history("gauge", None), None, "a kind the table does not hold");
}

#[test]
fn the_kinds_are_listed_in_the_order_of_the_table_with_their_directions() {
    // Spec 10, table of the kinds: button is a control only; led, chart, graph and error are indicators only.
    let listed: Vec<(&str, bool, bool)> = kinds().map(|kind| (kind.name, kind.control.is_some(), kind.indicator.is_some())).collect();
    assert_eq!(
        listed,
        [
            ("numeric", true, true),
            ("text_box", true, true),
            ("button", true, false),
            ("switch", true, true),
            ("dropdown", true, true),
            ("led", false, true),
            ("chart", false, true),
            ("graph", false, true),
            ("error", false, true),
        ]
    );
}
