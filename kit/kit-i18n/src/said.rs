//! A sentence kept from one frame to the next.

use std::fmt;

use craft_i18n::Lang;

use crate::{count_in, fill, i18n, language, message_in};

/// A sentence of the window that is kept: a message, a line of a list, why something failed. It is shown in the language of
/// the moment (`to_string`), and [`Said::english`] gives it to what stays in English, such as a report or a command.
///
/// Made by [`says!`](crate::says) and [`counts!`](crate::counts); by [`Said::kept_english`] for a constant, by [`Said::command`] for the name of a
/// command, by [`Said::message`] for what came whole from under the window, and by [`Said::as_it_is`] for what the user wrote. No
/// `String` becomes one by itself: a text of the window would then pass with no translation and no error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Said(Kept);

#[derive(Clone, Debug, PartialEq, Eq)]
enum Kept {
    AsItIs(String),
    Message(String),
    Command { id: String, label: &'static str },
    Text { text: &'static str, values: Vec<(&'static str, Said)> },
    Count { n: u64, one: &'static str, other: &'static str, values: Vec<(&'static str, Said)> },
}

impl Said {
    #[doc(hidden)]
    pub fn of(text: &'static str, values: Vec<(&'static str, Said)>) -> Said {
        Said(Kept::Text { text, values })
    }

    #[doc(hidden)]
    pub fn counted(n: u64, one: &'static str, other: &'static str, values: Vec<(&'static str, Said)>) -> Said {
        Said(Kept::Count { n, one, other, values })
    }

    /// A text that a table or a constant keeps in English, marked with [`en!`](crate::en).
    pub fn kept_english(text: &'static str) -> Said {
        Said::of(text, Vec::new())
    }

    /// A text that came whole, in English, from under the window, as [`message`](crate::message) shows it: what a command answered, why a
    /// drawing refuses a gesture.
    pub fn message(english: String) -> Said {
        Said(Kept::Message(english))
    }

    /// The name of the command `id`, `label` in English, as [`command`](crate::command) gives it.
    pub fn command(id: String, label: &'static str) -> Said {
        Said(Kept::Command { id, label })
    }

    /// What is the same in every language: what the user wrote, a name, a value of a program, what a command refused.
    pub fn as_it_is(text: String) -> Said {
        Said(Kept::AsItIs(text))
    }

    /// The sentence in English, whatever the language shown.
    pub fn english(&self) -> String {
        self.in_language(Lang::EN)
    }

    /// Nothing to say.
    pub fn is_empty(&self) -> bool {
        match &self.0 {
            Kept::AsItIs(text) | Kept::Message(text) => text.is_empty(),
            Kept::Command { label: text, .. } | Kept::Text { text, .. } => text.is_empty(),
            Kept::Count { .. } => false,
        }
    }

    fn in_language(&self, language: Lang) -> String {
        let filled = |values: &[(&'static str, Said)]| values.iter().map(|(name, value)| (*name, value.in_language(language))).collect::<Vec<_>>();
        match &self.0 {
            Kept::AsItIs(text) => text.clone(),
            Kept::Message(text) => message_in(language, text),
            Kept::Command { id, label } => i18n().tid(language, id, label).to_owned(),
            Kept::Text { text, values } if values.is_empty() => i18n().t(language, text).to_owned(),
            Kept::Text { text, values } => fill(i18n().t(language, text), &borrowed(&filled(values))),
            Kept::Count { n, one, other, values } => count_in(language, *n, one, other, &borrowed(&filled(values))),
        }
    }
}

fn borrowed<'a>(values: &'a [(&'static str, String)]) -> Vec<(&'a str, &'a str)> {
    values.iter().map(|(name, value)| (*name, value.as_str())).collect()
}

/// In the language shown.
impl fmt::Display for Said {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.in_language(language()))
    }
}

/// What a sentence kept takes as a value: another one, or what is written the same in every language, such as a name or a number.
pub trait Value {
    fn said(self) -> Said;
}

impl Value for Said {
    fn said(self) -> Said {
        self
    }
}

impl Value for &Said {
    fn said(self) -> Said {
        self.clone()
    }
}

macro_rules! written_as_they_are {
    ($($kind:ty),*) => {
        $(impl Value for $kind {
            fn said(self) -> Said {
                Said::as_it_is(self.to_string())
            }
        })*
    };
}

written_as_they_are!(
    String,
    &String,
    &str,
    &&str,
    std::borrow::Cow<'_, str>,
    &std::borrow::Cow<'_, str>,
    char,
    u8,
    u16,
    u32,
    u64,
    usize,
    i32,
    i64,
    std::path::Display<'_>
);
