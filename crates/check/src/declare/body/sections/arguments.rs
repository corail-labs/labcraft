//! The arguments of a panel element, against the table of the kinds (spec 10): `mode:` changes what the program reads, so a mistake
//! there is an error (`LC5022`); the others only say how the element looks, and a mistake there is a warning (`LC5021`), the element
//! drawn as if the argument were not written. `default:` has its own rules (`LC5012`, `LC3017`), and its type is judged with the
//! diagram; so is the unit of a `format:`, against the type of the element.

use std::collections::HashSet;

use labcraft_graph::{Arg, Id, NumeralKind, Operand, PanelItem};
use labcraft_types::panel::{self, Argument, Kind, Takes};
use labcraft_types::{Code, Edit, Fix, cut_text, integer};

use super::super::read_escapes;
use super::super::types::format_mistake;
use super::Sections;

impl<'a> Sections<'_, 'a> {
    pub(super) fn panel_arguments(&mut self, item: &'a PanelItem, kind: &'static Kind) {
        let mut seen = HashSet::new();
        for arg in item.args.iter().flatten() {
            let (id, name, value) = match arg {
                Arg::After { id, .. } => {
                    self.say(Code::Lc5021, "a panel element takes no `after:`: what it shows has no order (10)".to_owned(), *id, Vec::new());
                    continue;
                }
                Arg::Value { id, name: None, .. } => {
                    let message = "an argument of a panel element is named, as in `label: \"Stop\"` (10)".to_owned();
                    self.say(Code::Lc5021, message, *id, Vec::new());
                    continue;
                }
                Arg::Value { id, name: Some(name), value } => (*id, self.names().resolve(*name), value),
            };
            let twice = !seen.insert(name);
            let shown = cut_text(name);
            let argument = match kind.argument(name) {
                // It has its own rules (`LC5012`, `LC3017`).
                Some(Argument { takes: Takes::Value, .. }) => continue,
                Some(Argument { takes: Takes::Word(words), .. }) => {
                    self.judge_word(id, shown.as_ref(), words, value, twice);
                    continue;
                }
                Some(argument) => argument,
                None if let Some(owner) = panel::judged_on(name) => {
                    let message = format!("`{shown}:` is an argument of a `{}`, and a `{}` has none (10)", owner.name, kind.name);
                    self.say(Code::Lc5022, message, id, Vec::new());
                    continue;
                }
                None => {
                    let message = format!("a `{}` takes no `{shown}:`, so the element is drawn as if it were not written (10)", kind.name);
                    self.say(Code::Lc5021, message, id, Vec::new());
                    continue;
                }
            };
            if twice {
                self.say(Code::Lc5021, format!("`{shown}:` is given twice: only the first one counts (10)"), id, Vec::new());
                continue;
            }
            let mistake = match argument.takes {
                Takes::Text => (!matches!(value, Operand::Text(..))).then(|| format!("`{shown}:` takes a text, as in `{shown}: \"Stop\"`")),
                Takes::Integer { least, most } => (!self.is_integer_within(value, least, most))
                    .then(|| format!("`{shown}:` takes an integer from {least} to {most}, without a unit")),
                Takes::Format => match value {
                    Operand::Text(_, text) => format_mistake(&read_escapes(text)).map(|mistake| format!("`{shown}:` is no format of 5.4: {mistake}")),
                    _ => Some(format!("`{shown}:` takes a text, the format of a field of `string.format`, as in `{shown}: \".3\"` (5.4)")),
                },
                Takes::Value | Takes::Word(_) => None,
            };
            if let Some(mistake) = mistake {
                self.say(Code::Lc5021, format!("{mistake}, so the element is drawn as if it were not written (10)"), id, Vec::new());
            }
        }
    }

    fn is_integer_within(&self, value: &Operand, least: i64, most: i64) -> bool {
        let Operand::Number(_, numeral, None) = value else { return false };
        let NumeralKind::Int(text) = numeral.kind else { return false };
        integer::value(numeral.negative, self.names().resolve(text)).is_some_and(|value| (i128::from(least)..=i128::from(most)).contains(&value))
    }

    /// An argument that takes one of a few words, as `mode:` of a `button` (`LC5022`): the fix writes the nearest one, or for a value
    /// that is no word at all, the first.
    fn judge_word(&mut self, id: Id, name: &str, words: &'static [&'static str], value: &Operand, twice: bool) {
        // A hole has its own `LC2101`.
        if matches!(value, Operand::Hole(_)) {
            return;
        }
        if twice {
            self.say(Code::Lc5022, format!("`{name}:` is given twice: only one can count (10)"), id, Vec::new());
            return;
        }
        let word = crate::mode_word(value, self.names());
        if word.is_some_and(|word| words.contains(&word)) {
            return;
        }
        // A text is no word, and its fix writes the word it holds.
        let nearest = match value {
            Operand::Text(_, text) => panel::nearest_word(&read_escapes(text), words),
            _ => word.and_then(|word| panel::nearest_word(word, words)),
        }
        .or_else(|| words.first().copied());
        let listed: Vec<String> = words.iter().map(|word| format!("`{word}`")).collect();
        let message = format!("`{name}:` is one of the words {} (10)", listed.join(", "));
        let fixes = nearest.map_or_else(Vec::new, |nearest| {
            let edits = self.scope.model.source_map.span(value.id()).map(|span| vec![Edit { span, text: nearest.to_owned() }]).unwrap_or_default();
            vec![Fix { title: format!("Write `{name}: {nearest}`"), edits }]
        });
        self.say_with_fixes(Code::Lc5022, message, id, fixes);
    }
}
