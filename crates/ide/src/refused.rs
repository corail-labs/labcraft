//! A run that does not start (ide.md 3 and 4): why `Run` is greyed, and for an error of the program, where it is, so that a click
//! leads there. The session judges which error refuses a run; the window reads it in what it publishes.

use std::sync::Arc;

use egui::{RichText, TextWrapMode};
use kit_i18n::{Said, says, tf, tl};
use labcraft_engine::refusal::{Refusal, with_its_node};
use labcraft_types::{Diagnostic, Node};
use serde_json::Value;

/// Why no run of a function starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoRun {
    /// An error of the program: `Run` leads to it.
    Error(Arc<Refusal>),
    /// Something else, which no node shows.
    Other(Said),
}

impl NoRun {
    pub fn said(&self) -> Said {
        match self {
            NoRun::Error(refusal) => says!("Run: {why}", why = Said::message(refusal.said.clone())),
            NoRun::Other(why) => why.clone(),
        }
    }
}

impl From<Said> for NoRun {
    fn from(why: Said) -> NoRun {
        NoRun::Other(why)
    }
}

/// An error of the program, to find it in `Problems` and to go to its node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault {
    pub code: String,
    pub message: String,
    pub file: String,
    /// Its line and its column, from 1.
    pub place: Option<(u32, u32)>,
    pub node: Option<Node>,
}

impl Fault {
    pub fn of(error: &Diagnostic) -> Fault {
        Fault {
            code: error.code().as_str().to_owned(),
            message: error.message.clone(),
            file: error.file.clone(),
            place: error.span.map(|span| (span.start.line, span.start.column)),
            node: error.node.clone(),
        }
    }

    /// From a diagnostic of a report of `run.start`.
    fn of_report(error: &Value) -> Fault {
        let text = |at: &str| error.pointer(at).and_then(Value::as_str).map(str::to_owned);
        let number = |at: &str| error.pointer(at).and_then(Value::as_u64).and_then(|number| u32::try_from(number).ok());
        Fault {
            code: text("/code").unwrap_or_default(),
            message: text("/message").unwrap_or_default(),
            file: text("/file").unwrap_or_default(),
            place: number("/span/start/line").zip(number("/span/start/column")),
            node: text("/node/text").map(|line| Node { name: text("/node/name"), text: line }),
        }
    }

    pub fn is(&self, error: &Diagnostic) -> bool {
        let place = error.span.map(|span| (span.start.line, span.start.column));
        self.file == error.file && self.place == place && self.code == error.code().as_str() && self.message == error.message
    }
}

/// What the panel `Run` says of a run refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotRun {
    /// The message of the error, with its node.
    pub why: String,
    /// Where it is, when that is known.
    pub fault: Option<Fault>,
    /// `Run` was greyed: no run was asked, and it goes once the program has no such error.
    pub greyed: bool,
}

impl NotRun {
    pub fn of(refusal: &Refusal) -> NotRun {
        NotRun { why: refusal.said.clone(), fault: refusal.error.as_ref().map(Fault::of), greyed: true }
    }

    /// From the report of a refused run, whose diagnostics also hold the warnings, and the errors elsewhere in the folder, which
    /// refuse nothing (commands.md 7): an error of `function` first, then one of the run itself, which has no function (its
    /// simulation file, an argument), then any error, then whatever there is.
    pub fn of_report(report: &Value, function: &str) -> Option<NotRun> {
        let diagnostics = report.pointer("/check/diagnostics").and_then(Value::as_array)?;
        let error = |diagnostic: &&Value| diagnostic.get("severity").and_then(Value::as_str) == Some("error");
        // `LC81…`, and what does not read (cli.md 5).
        let of_the_run = |diagnostic: &&Value| {
            let code = diagnostic.get("code").and_then(Value::as_str).unwrap_or_default();
            diagnostic.get("function").is_none() && (code.starts_with("LC81") || code.starts_with("LC00"))
        };
        let first = diagnostics
            .iter()
            .find(|diagnostic| error(diagnostic) && diagnostic.get("function").and_then(Value::as_str) == Some(function))
            .or_else(|| diagnostics.iter().find(|diagnostic| error(diagnostic) && of_the_run(diagnostic)))
            .or_else(|| diagnostics.iter().find(error))
            .or(diagnostics.first())?;
        let fault = Fault::of_report(first);
        Some(NotRun { why: with_its_node(&fault.message, fault.node.as_ref(), None), fault: Some(fault), greyed: false })
    }

    fn code(&self) -> Option<&str> {
        self.fault.as_ref().map(|fault| fault.code.as_str()).filter(|code| !code.is_empty())
    }

    /// The code last: it says the least to who reads it.
    pub fn said(&self) -> Said {
        let why = Said::message(self.why.clone());
        match self.code() {
            Some(code) => says!("Not run: {why} ({code})", why, code),
            None => says!("Not run: {why}", why),
        }
    }

    /// Its line in the panel, in the colour of an error, the code weaker; `leads`, a click goes to the error. Whether it was
    /// clicked.
    pub fn show(&self, ui: &mut egui::Ui, leads: bool) -> bool {
        let mut line = egui::text::LayoutJob::default();
        let mut add = |text: RichText| text.append_to(&mut line, ui.style(), egui::FontSelection::Default, egui::Align::Center);
        add(RichText::new(tf!("Not run: {why}", why = kit_i18n::message(&self.why))).color(ui.visuals().error_fg_color).strong());
        if let Some(code) = self.code() {
            add(RichText::new(format!(" ({code})")).color(ui.visuals().weak_text_color()));
        }
        if !leads {
            ui.add(egui::Label::new(line).wrap());
            return false;
        }
        let button = egui::Button::new(line).frame(false).wrap_mode(TextWrapMode::Wrap);
        ui.add(button).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tl!("Click to go to the error")).clicked()
    }
}
