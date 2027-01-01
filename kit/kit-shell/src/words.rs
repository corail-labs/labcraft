//! The words that the widgets of `craft-ui` write themselves (the menu of a tab, the bar of a window, the grip of a group of
//! tabs), in the language of the window.

use std::sync::Arc;

use craft_host::{AppInfo, Host};
use kit_i18n::Lang;

/// What gives those widgets the language of this thread.
#[derive(Default)]
pub struct Words(Option<Arc<Host>>);

impl Words {
    /// The host of a frame, for `FrameInput::host`: the same one while the language stays. None in English, the language of the
    /// widgets with no host.
    pub fn host(&mut self, app: AppInfo) -> Option<Arc<Host>> {
        let language = kit_i18n::language();
        if self.0.as_ref().map_or(Lang::EN, |host| host.lang()) != language {
            let host = || Arc::new(Host::builder(app).i18n(kit_i18n::catalogs()).lang(language).build());
            self.0 = (language != Lang::EN).then(host);
        }
        self.0.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: AppInfo = AppInfo { id: "test", name: "Test", version: "1.0" };

    #[test]
    fn the_widgets_take_the_language_of_the_window() {
        let mut words = Words::default();
        assert!(words.host(APP).is_none(), "English, which they have with no host");
        let before = kit_i18n::language();
        kit_i18n::set_language(Lang::PSEUDO);
        let (first, second) = (words.host(APP), words.host(APP));
        kit_i18n::set_language(before);
        assert_eq!(first.as_ref().map(|host| host.lang()), Some(Lang::PSEUDO));
        assert_eq!(first.map(|host| host.generation()), second.map(|host| host.generation()), "the same one, frame after frame");
        assert!(words.host(APP).is_none());
    }
}
