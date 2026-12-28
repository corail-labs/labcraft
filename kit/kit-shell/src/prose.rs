//! A text to read, whose names of code are between backticks: they show in the monospace face, without the backticks.

use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, Response, TextStyle};

use crate::icon::{self, Icon};
use crate::theme::Tokens;

/// The runs of `text`, each with whether it is code. A backtick with no other after it on its line is a character of the text.
fn runs(text: &str) -> Vec<(&str, bool)> {
    let mut runs = Vec::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('`') {
        match after.split_once('`').filter(|(code, _)| !code.is_empty() && !code.contains('\n')) {
            Some((code, next)) => {
                runs.extend([(before, false), (code, true)]);
                rest = next;
            }
            None => {
                let end = rest.len() - after.len();
                let (plain, next) = rest.split_at_checked(end).unwrap_or((rest, ""));
                runs.push((plain, false));
                rest = next;
            }
        }
    }
    runs.push((rest, false));
    runs.retain(|(run, _)| !run.is_empty());
    runs
}

/// Shows `text` in `colour`, wrapped in the width that is left.
pub fn show(ui: &mut egui::Ui, text: &str, colour: Color32) -> Response {
    let (plain, code) = (TextStyle::Body.resolve(ui.style()), TextStyle::Monospace.resolve(ui.style()));
    let mut job = LayoutJob::default();
    for (run, is_code) in runs(text) {
        job.append(run, 0.0, TextFormat::simple(if is_code { code.clone() } else { plain.clone() }, colour));
    }
    ui.add(egui::Label::new(job).wrap())
}

/// A link that opens `address` in the browser, with the mark that says so: whether it was clicked.
pub fn link(ui: &mut egui::Ui, text: &str, address: &str) -> bool {
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let clicked = ui.link(text).on_hover_text(address).clicked();
        icon::leading(ui, Icon::Browser, Tokens::of(ui.ctx()).accent);
        clicked
    });
    row.inner
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_names_between_backticks_are_code_and_a_lone_backtick_stays() {
        assert_eq!(runs("A `string` or `f64`."), [("A ", false), ("string", true), (" or ", false), ("f64", true), (".", false)]);
        assert_eq!(runs("one ` alone"), [("one `", false), (" alone", false)]);
        assert_eq!(runs("`a\nb` c"), [("`", false), ("a\nb`", false), (" c", false)]);
        assert_eq!(runs("é`µ`"), [("é", false), ("µ", true)]);
        assert_eq!(runs(""), []);
    }
}
