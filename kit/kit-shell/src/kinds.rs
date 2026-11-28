//! The kinds of file that the shell opens in a tab, and the views of each (`docs/ide.md`, 3 and 11): a registry that the
//! host fills, "kind of file → its views", rather than a choice in code. It is the first point of contribution, "an
//! editor for a kind of file"; the host draws each view, the shell knows only its id, its icon and what it says.

use crate::icon::Icon;

/// A view of a tab: its id for the host, the icon of its button in the tab, and what the button says on hover.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View<V> {
    pub id: V,
    pub icon: Icon,
    pub hover: &'static str,
}

/// A kind of file: the extension of its files, without the dot, and its views, the first being the one a tab opens in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kind<V> {
    pub extension: &'static str,
    pub views: Vec<View<V>>,
}

/// The kinds of file that open in a tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kinds<V> {
    kinds: Vec<Kind<V>>,
}

impl<V> Default for Kinds<V> {
    fn default() -> Kinds<V> {
        Kinds { kinds: Vec::new() }
    }
}

impl<V> Kinds<V> {
    pub fn new() -> Kinds<V> {
        Kinds::default()
    }

    /// Adds a kind of file; one added again for the same extension replaces it.
    pub fn add(&mut self, extension: &'static str, views: Vec<View<V>>) {
        self.kinds.retain(|kind| kind.extension != extension);
        self.kinds.push(Kind { extension, views });
    }

    /// The kind of this file, by its extension, in its case (`check` reads a `.lcf`, not a `.LCF`): none for a file that
    /// opens in no tab.
    pub fn of(&self, file: &str) -> Option<&Kind<V>> {
        let extension = file.rsplit_once('.').map(|(_, extension)| extension)?;
        self.kinds.iter().find(|kind| kind.extension == extension)
    }

    /// The views of this file, in their order: none for a file that opens in no tab.
    pub fn views(&self, file: &str) -> &[View<V>] {
        self.of(file).map_or(&[], |kind| kind.views.as_slice())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds() -> Kinds<u8> {
        let mut kinds = Kinds::new();
        kinds.add("lcf", vec![View { id: 1, icon: Icon::Diagram, hover: "Diagram" }, View { id: 2, icon: Icon::Text, hover: "Text" }]);
        kinds.add("lct", vec![View { id: 2, icon: Icon::Text, hover: "Text" }]);
        kinds
    }

    #[test]
    fn a_file_has_the_views_of_its_kind_by_its_extension() {
        let kinds = kinds();
        assert_eq!(kinds.views("lib/gain.lcf").iter().map(|view| view.id).collect::<Vec<_>>(), [1, 2]);
        assert_eq!(kinds.views("Step.lct").iter().map(|view| view.id).collect::<Vec<_>>(), [2]);
        assert!(kinds.views("Step.LCT").is_empty());
        assert!(kinds.of("a.b/Step.lct").is_some());
    }

    #[test]
    fn a_file_of_no_kind_opens_in_no_tab() {
        let kinds = kinds();
        assert!(kinds.views("README.md").is_empty());
        assert!(kinds.of("lcf").is_none() && kinds.of("notes").is_none());
    }

    #[test]
    fn a_kind_added_again_replaces_the_one_before() {
        let mut kinds = kinds();
        kinds.add("lct", vec![View { id: 3, icon: Icon::Block, hover: "Form" }, View { id: 2, icon: Icon::Text, hover: "Text" }]);
        assert_eq!(kinds.views("Step.lct").iter().map(|view| view.id).collect::<Vec<_>>(), [3, 2]);
        assert_eq!(kinds.views("gain.lcf").len(), 2);
    }
}
