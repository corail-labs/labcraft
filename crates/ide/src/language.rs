//! The language of the window (`appearance.language`, ide.md 2): the catalogs of LabCraft, which every build holds, and the one
//! that a setting names.

use kit_i18n::{Embedded, Lang};

/// The catalogs of `i18n/`, by the code of their language; English is in the code.
static CATALOGS: &Embedded = &[("fr", "", include_str!("../../../i18n/fr.tsv"))];

/// Gives the catalogs to what looks a text up. Before it, every text is in English.
pub fn give() {
    kit_i18n::give(CATALOGS);
}

/// The language that `setting` names, `system` for `auto`.
pub fn named(setting: &str, system: Lang) -> Lang {
    kit_i18n::from_code(setting).unwrap_or(system)
}
