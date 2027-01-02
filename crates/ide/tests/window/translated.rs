//! Every text of the window goes through the translation (docs/architecture.md, 12.7): each panel, each view, each dialog, each menu of the top bar, and the
//! canvas with the pointer on each part of a diagram, its menus and a wire it refuses, are opened in English, then shown in the pseudo
//! locale of `craft-i18n`, which writes `⟦` and `⟧` around what it looks up. A text without them never went through it, or was kept from
//! before and does not follow the language. What is not opened here (the hover of a button, a message of a command) is not looked at.
//!
//! The pseudo locale is that of a debug build: in a release build, [`the_pseudo_locale_is_there`] fails and the others would say nothing.

use std::collections::BTreeSet;

use egui::accesskit::Role;
use egui_kittest::kittest::NodeT as _;
use kit_i18n::{Lang, set_language};

use super::widths::{Open, dialogs, look, panels, views, window};
use super::*;

/// What is the same in every language, and why: a text that is one of these once what is marked is taken out.
const SAME_EVERYWHERE: &[(&str, &str)] = &[
    ("The product of a and b, whose type is A·B (appendix A.1).", "the documentation of a shipped library, as its file gives it"),
    ("The sum of a and b, of the same dimension, in the unit of a.", "the documentation of a shipped library, as its file gives it"),
    (
        "Cases of the user in the palette, a slider for the zoom, and the first libraries of the project.",
        "the notes of a release, as GitHub gives them",
    ),
    ("unknown value `nowhere`: nothing in this body, its signature or its library has this name", "a message of `check`, which stays in English"),
    (
        "the library `zz_gone` is not at `../zz_gone`: there is no folder where it leads, `/zz_gone` (4.3)",
        "a message of `check`, which stays in English",
    ),
    ("English", "the name of a language, in itself"),
    ("Français", "the name of a language, in itself"),
    ("A step.", "what the user wrote of a type"),
    ("Adds one.", "what the user wrote of a function"),
    ("Measures.", "what the user wrote of a function"),
    ("zz_readings of the first supply, as zz_bench_a takes them at night", "what the user wrote of a library"),
    ("name = ", "a key of `labcraft.toml`, shown as its text"),
    ("version = ", "a key of `labcraft.toml`, shown as its text"),
    ("description = ", "a key of `labcraft.toml`, shown as its text"),
];

/// Words that stand in a text with no mark, and why.
const WRITTEN: &[(&str, &[&str])] = &[
    ("names of programs, of formats and of licences", &["LabCraft", "labcraft", "Claude", "claude", "Codex", "PNG", "SVG", "MIT", "OR"]),
    ("functions and terminals of the projects of these tests", &["main", "helper", "broken", "result"]),
    ("words of the language", &["fn", "type", "struct", "use", "for", "loop", "match", "events", "handle", "input", "output", "false"]),
    ("words of a `panel` and of its kinds", &["panel", "control", "indicator", "numeric"]),
    ("shipped libraries", &["core", "string", "array", "bytes", "errors", "notifier", "queue", "time", "ui", "windows"]),
    ("what the line of a diagnostic starts with", &["error"]),
    ("the title of the issue of a report, which the maintainers read", &["Bug"]),
    ("the system, as the text of a report names it", &[std::env::consts::OS]),
];

/// The keys that `craft-menu` writes in the menus: what is left of a text is one of them, alone or after others that are held.
const KEYS: &[&str] = &["Ctrl", "Shift", "Alt", "Left", "Right", "Space", "Delete", "Home", "Enter"];

/// Whether `text` is a key, as a menu writes it: `Ctrl+Shift+P`.
fn is_key(text: &str) -> bool {
    !text.is_empty()
        && text.split('+').all(|key| KEYS.contains(&key) || key.chars().count() == 1 || key.starts_with('F') && key[1..].parse::<u8>().is_ok())
}

/// The pseudo locale as long as it lives.
struct Pseudo;

impl Pseudo {
    fn on() -> Pseudo {
        set_language(Lang::PSEUDO);
        Pseudo
    }
}

impl Drop for Pseudo {
    fn drop(&mut self) {
        set_language(Lang::EN);
    }
}

/// What of `text` is outside every mark, mark in mark included. A text that a widget cuts in several starts in the mark of the one before.
fn outside(text: &str) -> String {
    let mut depth = 0_usize;
    let mut left = String::new();
    for letter in text.chars() {
        match letter {
            '⟦' => depth += 1,
            '⟧' if depth == 0 => left.clear(),
            '⟧' => depth -= 1,
            _ if depth == 0 => left.push(letter),
            _ => {}
        }
    }
    left
}

/// Whether `word` is code: an identifier, the id of a command, a file, an address, a number with its unit, a name of these tests (`zz…`).
fn is_code(word: &str) -> bool {
    let word = word.trim_matches(|letter: char| !(letter.is_alphanumeric() || letter == '_'));
    word.starts_with("zz") || word.contains(['_', '.', '/', '\\', '#', '[']) || word.contains(|letter: char| letter.is_ascii_digit())
}

/// Whether `text` has a word that was not looked up and that nothing above excuses.
fn forgotten(text: &str) -> bool {
    let mut left = outside(text);
    // A command with what it is given, as the palette writes it: `view.toggle_panel run`.
    if left.split_whitespace().next().is_some_and(|first| labcraft_engine::registry::commands().iter().any(|command| command.id == first)) {
        return false;
    }
    if is_key(left.trim()) {
        return false;
    }
    for (same, _) in SAME_EVERYWHERE {
        left = left.replace(same, "");
    }
    let written = |word: &str| WRITTEN.iter().any(|(_, words)| words.contains(&word));
    let words = left.split_whitespace().filter(|word| !is_code(word)).flat_map(|word| word.split(|letter: char| !letter.is_alphanumeric()));
    words.into_iter().any(|word| word.chars().filter(|letter| letter.is_alphabetic()).count() > 1 && !written(word))
}

/// The texts of the window now, painted or said to a reader of the screen, that were forgotten.
fn all_forgotten(harness: &Harness<'_, State>) -> BTreeSet<String> {
    let mut texts: BTreeSet<String> = look(harness).texts.into_iter().map(|text| text.text).collect();
    for node in harness.root().children_recursive() {
        let node = node.accesskit_node();
        // A row of a text that its parent gives whole.
        let row = node.role() == Role::TextRun;
        // The group of the dock: `craft-ui` makes its id of its name.
        let dock = node.role() == Role::Group && node.label().is_some_and(|name| ["Dock", "Column"].contains(&name.as_str()));
        if row || dock {
            continue;
        }
        texts.extend([node.label(), node.value(), node.description(), node.placeholder().map(str::to_owned)].into_iter().flatten());
    }
    texts.into_iter().filter(|text| forgotten(text)).collect()
}

/// Opens `surface` in English, then gives what it forgets in the pseudo locale.
fn forgotten_in(name: &str, open: &Open) -> BTreeSet<String> {
    let mut harness = window(egui::vec2(1280.0, 3000.0), 1.0, false, |_| {});
    open(&mut harness);
    steps(&mut harness, 6);
    let _pseudo = Pseudo::on();
    steps(&mut harness, 4);
    all_forgotten(&harness).into_iter().map(|text| format!("{name}: {text}")).collect()
}

#[test]
fn the_pseudo_locale_is_there() {
    let _pseudo = Pseudo::on();
    assert_eq!(kit_i18n::tl!("Cancel"), "⟦Cancel⟧", "the texts forgotten are looked for in a debug build");
}

#[test]
fn a_text_forgotten_is_said() {
    for (text, is) in [
        ("⟦Cancel⟧", false),
        ("⟦Delete ⟦the node⟧⟧: ⟦now⟧", false),
        ("Cancel", true),
        ("⟦Cancel⟧ now", true),
        ("which ends here⟧", false),
        ("zz_level: 2.0", false),
        ("12 %", false),
        ("fn main(x: f64) -> (y: f64)", false),
        ("error LC2001: no such name", true),
        ("node.add", false),
        ("view.toggle_panel run", false),
        ("Remove this input", true),
        ("⟦Delete⟧ Ctrl+Left", false),
        ("Delete this node", true),
        ("Home page", true),
    ] {
        assert_eq!(forgotten(text), is, "{text}");
    }
}

/// The menus of the top bar, and their submenus.
fn menus() -> Vec<(String, Open)> {
    let submenus: [&[&str]; 7] = [
        &["Edit", "Select"],
        &["Edit", "Surround with"],
        &["Edit", "Structure"],
        &["View", "Appearance"],
        &["View", "Editor"],
        &["View", "Canvas"],
        &["Go"],
    ];
    let others: [&[&str]; 3] = [&["File"], &["Run"], &["Help"]];
    let opened = submenus.into_iter().chain(others).map(|path| {
        let open: Open = Box::new(move |harness| super::menus::open(harness, path));
        (format!("the menu {}", path.join(" > ")), open)
    });
    opened.collect()
}

/// The places of `main` on the canvas, each by its name: a node, its terminals, a wire, and the canvas where nothing is.
fn places(harness: &Harness<'_, State>) -> Vec<(String, egui::Pos2)> {
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let screen = screen_of(harness, "a", "a, core.mul");
    let at = |port: &labcraft_diagram::Port| screen(egui::pos2(port.x as f32, port.y as f32) / 100.0);
    let (node, _) = canvas_element(harness, "a, core.mul");
    let mut places = vec![("the node a".to_owned(), node), ("the canvas".to_owned(), node + egui::vec2(0.0, 120.0))];
    places.extend(drawing.ports.iter().map(|port| (format!("the {} {}", if port.input { "input" } else { "output" }, port.name), at(port))));
    let end = |input: bool, name: &str| drawing.ports.iter().find(|port| port.input == input && port.name == name).map(&at).unwrap();
    let (from, to) = (end(false, "a"), end(true, "y.a"));
    places.push(("the wire a".to_owned(), egui::pos2((from.x + to.x) / 2.0, from.y)));
    places
}

/// The canvas: the pointer at rest on each place of `main`, the menu of a right click there, and a wire held over the node that gives it.
fn canvas() -> Vec<(String, Open)> {
    let mut harness = window(egui::vec2(1280.0, 3000.0), 1.0, false, |_| {});
    steps(&mut harness, 6);
    let places = places(&harness);
    let mut all: Vec<(String, Open)> = Vec::new();
    for (name, at) in places.iter().cloned() {
        // The time that egui waits before a hover.
        all.push((
            format!("the pointer on {name}"),
            Box::new(move |harness| {
                hover(harness, at, Modifiers::NONE);
                steps(harness, 60);
            }),
        ));
        all.push((format!("the menu of {name}"), Box::new(move |harness| right_click(harness, at))));
    }
    let find = |wanted: &str| places.iter().find(|(name, _)| name == wanted).map(|(_, at)| *at).unwrap();
    let (from, to) = (find("the output a"), find("the input a.a"));
    all.push(("a wire that makes a circle".to_owned(), Box::new(move |harness| drag_to(harness, from, to))));
    all
}

#[test]
fn every_text_of_the_window_goes_through_the_translation() {
    let surfaces = || panels(false).into_iter().chain(views()).chain(dialogs()).chain(menus()).chain(canvas());
    let mut found = BTreeSet::new();
    std::thread::scope(|scope| {
        // What opens a surface stays on its thread: each thread makes its own list.
        let threads: Vec<_> = (0..4)
            .map(|part| {
                scope.spawn(move || surfaces().skip(part).step_by(4).flat_map(|(name, open)| forgotten_in(&name, &open)).collect::<BTreeSet<_>>())
            })
            .collect();
        for thread in threads {
            found.extend(thread.join().unwrap());
        }
    });
    assert!(found.is_empty(), "{} texts do not go through the translation:\n{}", found.len(), found.into_iter().collect::<Vec<_>>().join("\n"));
}
