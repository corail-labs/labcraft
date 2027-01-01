//! What the window asks the user about an agent attached to it (ide.md 8): the first connection of a client, with the
//! three policies, and, under its policy, a command that waits for the user's answer. The app holds the channel and
//! the questions; the window shows them, one at a time, over everything, and gives the answers back. A policy that the
//! user keeps for a client and a project is written in `ai.policies` (commands.md 9.7), which the app reads: it then
//! answers the first connection without asking.
//!
//! **What a run reaches** (io.md 4): a run of an agent that opens a real endpoint, or a path outside the project, waits
//! while the window asks, with the endpoint and the name the program gave, or the folder (decision of the owner,
//! 2026-11-28). The questions are those of the [`Desk`](labcraft_engine::consent::Desk) of the app; the window answers
//! with `agents.answer_consent`, which only it calls.
//!
//! **A client started elsewhere** (ide.md 8; mcp.md 1): a server started in a folder that no window shows offers its agent
//! to the project of the window, which asks "CLIENT started in FOLDER. Work on PROJECT instead?", in the dialog of the
//! first connection. Its buttons call `agents.answer_project`, which only the window calls; a Work here kept is written in
//! `ai.projects`.

use craft_keymap::CommandRef;
use egui::RichText;
use kit_i18n::{Said, en, says, tf, tl};
use kit_shell::dialog::{self, Side};
use labcraft_engine::consent::{self, ConsentAnswer, Reaches};
use labcraft_engine::registry::Effect;
use labcraft_engine::settings::{AI_POLICIES, keep_policy};
use serde_json::{Map, Value};

/// What an agent may do without asking (ide.md 8), by the effects of a command (commands.md 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Policy {
    /// A command with no effect runs; one with `files` or `run` waits for the user's answer.
    Ask,
    /// `files` runs; `run` asks.
    Edits,
    /// `files` and `run` run, on the simulator.
    All,
}

impl Policy {
    pub const ALL: [Policy; 3] = [Policy::Ask, Policy::Edits, Policy::All];

    /// Its name in `ai.policies`.
    pub fn as_str(self) -> &'static str {
        match self {
            Policy::Ask => "ask",
            Policy::Edits => "edits",
            Policy::All => "all",
        }
    }

    pub fn named(name: &str) -> Option<Policy> {
        Policy::ALL.into_iter().find(|policy| policy.as_str() == name)
    }

    /// What the dialog calls it, in English.
    pub fn label(self) -> &'static str {
        match self {
            Policy::Ask => en!("Ask"),
            Policy::Edits => en!("Edits"),
            Policy::All => en!("All"),
        }
    }

    /// Its line in the dialog, in English.
    pub fn help(self) -> &'static str {
        match self {
            Policy::Ask => en!("It reads; each edit and each run waits for your answer."),
            Policy::Edits => en!("It reads and edits the files of the project; each run waits for your answer."),
            Policy::All => en!("It reads, edits and runs, on the simulator."),
        }
    }
}

/// Whether an effect runs a program: what `Edits` asks for (ide.md 8).
pub fn runs(effect: Effect) -> bool {
    matches!(effect, Effect::Run | Effect::Hardware)
}

/// What a question asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asks {
    /// The first connection of the client: which policy, or refuse.
    Connect,
    /// A command that the policy of the client does not let run alone: its label, and what it does.
    Command { label: String, effects: Vec<Effect> },
    /// A server started in `folder`, a canonical folder that no window shows, offers its agent to this project.
    Project { folder: String },
}

/// A question of the app about an agent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    pub id: u64,
    /// The name of the client (`clientInfo.name`), as `ai.policies` keys it.
    pub client: String,
    /// The name its steps are signed with: the client's, numbered when two clients of one name are attached.
    pub signed: String,
    /// The canonical folder of the project, as `ai.policies` keys it.
    pub project: String,
    pub asks: Asks,
    /// How long it waits for the user, from when it was asked.
    pub seconds_left: u64,
}

/// An agent attached to the window, as its pill shows it (ide.md 8).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Connected {
    /// Its connection, by which the user disconnects it or changes its policy.
    pub id: u64,
    /// The name of its client (`clientInfo.name`), as `ai.policies` keys it.
    pub client: String,
    /// The name its steps are signed with.
    pub signed: String,
    /// The canonical folder of the project, as `ai.policies` keys it.
    pub project: String,
    /// Its policy; none while the question of its first connection waits.
    pub policy: Option<Policy>,
}

/// The commands of the window about the agents attached (commands.md 6.7; #298), which the pill, the command palette
/// and a key call.
pub const DISCONNECT: &str = "agents.disconnect";
pub const SET_POLICY: &str = "agents.set_policy";
/// The answer to [`Asks::Project`] (commands.md 6.7), which the buttons of the question call.
pub const ANSWER_PROJECT: &str = "agents.answer_project";

/// The agent attached that a command names by the name its steps are signed with (`claude`, `claude 2`); by default,
/// the one agent attached. Why there is none, otherwise.
pub fn named<'a>(connected: &'a [Connected], name: Option<&str>) -> Result<&'a Connected, Said> {
    let names = || connected.iter().map(|agent| agent.signed.as_str()).collect::<Vec<_>>().join(", ");
    match (name, connected) {
        (_, []) => Err(says!("no agent is attached")),
        (Some(name), _) => {
            connected.iter().find(|agent| agent.signed == name).ok_or_else(|| says!("no agent `{name}` is attached: {names}", name, names = names()))
        }
        (None, [one]) => Ok(one),
        (None, _) => Err(says!("name the agent: {names}", names = names())),
    }
}

/// What the user asks of an agent attached, from the pill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    Disconnect(u64),
    /// Another policy, for this connection.
    Policy(u64, Policy),
    /// The answer to the question `u64` about what a run of an agent reaches (io.md 4).
    Consent(u64, ConsentAnswer),
    /// The answer to the question `u64` of a client started elsewhere: [`Answer::Here`] or [`Answer::Leave`].
    Project(u64, Answer),
}

/// The user's answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// To [`Asks::Connect`]: the policy, and whether it is kept for that client and that project.
    Policy {
        policy: Policy,
        keep: bool,
    },
    /// To [`Asks::Command`].
    Allow,
    Refuse,
    /// To [`Asks::Project`]: Work here, and whether it is kept for that client and that folder once the agent is
    /// taken; and Leave it in FOLDER.
    Here {
        keep: bool,
    },
    Leave,
}

/// What the dialog asks the window to do once the user answered.
#[derive(Clone, Debug, PartialEq)]
pub enum Shown {
    /// A policy kept: the new value of `ai.policies`, which `settings.set` writes.
    KeepPolicy(Value),
    /// The command that the buttons of the question of a client started elsewhere call.
    Run(CommandRef),
}

/// The questions shown, and the choices being made in the dialog.
#[derive(Debug, Default)]
pub struct Questions {
    asked: Vec<Question>,
    answers: Vec<(u64, Answer)>,
    /// The questions answered that the app may still list until it takes the answer, in the frame they were answered
    /// in: not asked twice.
    answered: Vec<u64>,
    /// The policy chosen in the dialog of the first connection, before `Connect`.
    chosen: Option<Policy>,
    keep: bool,
    /// The question the choices are for.
    shown: Option<u64>,
}

impl Questions {
    /// The questions that wait, as the app holds them.
    pub fn set(&mut self, questions: Vec<Question>) {
        self.answered.retain(|id| questions.iter().any(|question| question.id == *id));
        self.asked = questions.into_iter().filter(|question| !self.answered.contains(&question.id)).collect();
    }

    fn answer(&mut self, id: u64, answer: Answer) {
        self.answered(id);
        self.answers.push((id, answer));
    }

    /// The answers given since the last call, for the app.
    pub fn take_answers(&mut self) -> Vec<(u64, Answer)> {
        std::mem::take(&mut self.answers)
    }

    /// Whether a question waits for the user.
    pub fn any(&self) -> bool {
        !self.asked.is_empty()
    }

    /// The question `id` that waits, if it does.
    pub fn find(&self, id: u64) -> Option<&Question> {
        self.asked.iter().find(|question| question.id == id)
    }

    /// The question `id` was answered by its command: no longer shown, while the app may still list it.
    pub fn answered(&mut self, id: u64) {
        self.answered.push(id);
        self.asked.retain(|question| question.id != id);
    }

    /// Shows the first question that waits, as a modal dialog: what the window does with the answer, if one was given.
    pub fn show(&mut self, ctx: &egui::Context, settings: &Map<String, Value>) -> Option<Shown> {
        let question = self.asked.first()?.clone();
        if self.shown != Some(question.id) {
            self.shown = Some(question.id);
            self.chosen = None;
            self.keep = false;
        }
        let mut answer = None;
        kit_shell::dialog::show(ctx, egui::Modal::new(egui::Id::unique(("ide-agent-question", question.id))), |ui| {
            ui.set_width(dialog::width(ctx, 460.0));
            match &question.asks {
                Asks::Connect => self.connect(ui, &question, &mut answer),
                Asks::Command { label, effects } => command(ui, &question, label, effects, &mut answer),
                Asks::Project { folder } => self.project(ui, &question, folder, &mut answer),
            }
            let expiry = if matches!(question.asks, Asks::Project { .. }) {
                tf!("Left in its folder in {seconds} s without an answer", seconds = question.seconds_left)
            } else {
                tf!("Refused in {seconds} s without an answer", seconds = question.seconds_left)
            };
            ui.add_space(2.0);
            ui.label(RichText::new(expiry).weak().small());
        });
        // A second that passes changes the text.
        ctx.request_repaint_after(std::time::Duration::from_millis(500));
        let answer = answer?;
        // The question of a client started elsewhere is answered by its command, which marks it answered.
        if matches!(question.asks, Asks::Project { .. }) {
            let named = if matches!(answer, Answer::Here { .. }) { "here" } else { "leave" };
            let params = serde_json::json!({ "question": question.id, "answer": named, "keep": self.keep });
            return Some(Shown::Run(CommandRef::with_params(ANSWER_PROJECT, params)));
        }
        self.answer(question.id, answer);
        match answer {
            Answer::Policy { policy, keep: true } => {
                let kept = settings.get(AI_POLICIES).unwrap_or(&Value::Null);
                Some(Shown::KeepPolicy(keep_policy(kept, &question.client, &question.project, policy.as_str())))
            }
            _ => None,
        }
    }

    /// The question of a client started in `folder`, which no window shows: Work here, or Leave it there, and a box
    /// that keeps Work here (ide.md 8).
    fn project(&mut self, ui: &mut egui::Ui, question: &Question, folder: &str, answer: &mut Option<Answer>) {
        let (folder, project) = (shown_folder(folder), shown_folder(&question.project));
        ui.label(RichText::new(tf!("{client} started in {folder}", client = question.client, folder)).strong().size(16.0));
        ui.label(tf!("Work on {project} instead?", project));
        ui.add_space(4.0);
        ui.checkbox(&mut self.keep, tl!("Remember for this client started in this folder"));
        ui.add_space(6.0);
        dialog::buttons(ui, |ui, side| match side {
            Side::Start => {
                if ui.button(tf!("Leave it in {folder}", folder)).clicked() {
                    *answer = Some(Answer::Leave);
                }
            }
            Side::End => {
                if ui.button(tl!("Work here")).clicked() {
                    *answer = Some(Answer::Here { keep: self.keep });
                }
            }
        });
    }

    fn connect(&mut self, ui: &mut egui::Ui, question: &Question, answer: &mut Option<Answer>) {
        ui.label(RichText::new(tf!("{agent} wants to connect", agent = question.signed)).strong().size(16.0));
        ui.label(tf!("An AI agent asks to work on {project} through this window.", project = shown_folder(&question.project)));
        ui.add_space(6.0);
        for policy in Policy::ALL {
            let chosen = self.chosen == Some(policy);
            ui.radio_value(&mut self.chosen, Some(policy), RichText::new(kit_i18n::text(policy.label())).strong());
            ui.indent(("ide-agent-policy", policy.as_str()), |ui| {
                let help = RichText::new(kit_i18n::text(policy.help()));
                ui.label(if chosen { help } else { help.weak() });
            });
        }
        ui.add_space(4.0);
        ui.checkbox(&mut self.keep, tl!("Remember for this client and this project"));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.button(tl!("Refuse")).clicked() {
                *answer = Some(Answer::Refuse);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let connect = ui.add_enabled(self.chosen.is_some(), egui::Button::new(tl!("Connect")));
                if connect.clicked()
                    && let Some(policy) = self.chosen
                {
                    *answer = Some(Answer::Policy { policy, keep: self.keep });
                }
            });
        });
    }
}

fn command(ui: &mut egui::Ui, question: &Question, label: &str, effects: &[Effect], answer: &mut Option<Answer>) {
    ui.label(RichText::new(tf!("{agent} asks: {command}", agent = question.signed, command = kit_i18n::message(label))).strong().size(16.0));
    let what = match (effects.contains(&Effect::Files), effects.iter().any(|effect| runs(*effect))) {
        (true, true) => tl!("It changes files of the project, and runs a program."),
        (true, false) => tl!("It changes files of the project."),
        _ => tl!("It runs a program, on the simulator."),
    };
    ui.label(what);
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui.button(tl!("Refuse")).clicked() {
            *answer = Some(Answer::Refuse);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button(tl!("Allow")).clicked() {
                *answer = Some(Answer::Allow);
            }
        });
    });
}

/// The questions about what the runs of the agents reach (io.md 4), as the app holds them, and those answered that it may
/// still list until it takes the answer.
#[derive(Debug, Default)]
pub struct Consents {
    asked: Vec<consent::Asked>,
    answered: Vec<u64>,
    /// Escape was pressed while a question shows: it is refused at the next [`Consents::show`].
    escaped: bool,
}

impl Consents {
    /// The questions that wait, as the app holds them.
    pub fn set(&mut self, questions: Vec<consent::Asked>) {
        self.answered.retain(|id| questions.iter().any(|question| question.id == *id));
        self.asked = questions.into_iter().filter(|question| !self.answered.contains(&question.id)).collect();
    }

    /// The question `id` was answered: no longer shown.
    pub fn answered(&mut self, id: u64) {
        self.answered.push(id);
        self.asked.retain(|question| question.id != id);
    }

    /// Whether a question waits.
    pub fn any(&self) -> bool {
        !self.asked.is_empty()
    }

    /// Takes Escape while a question shows, before the keys reach anything else (the palette, the keymap, the canvas):
    /// it refuses the question (decision of the owner, 2026-11-28).
    pub fn take_escape(&mut self, ctx: &egui::Context) {
        if self.any() && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.escaped = true;
        }
    }

    /// Shows the first question that waits, as a modal dialog over everything: the command of the answer chosen.
    pub fn show(&mut self, ctx: &egui::Context) -> Option<CommandRef> {
        let question = self.asked.first()?.clone();
        let mut chosen = None;
        kit_shell::dialog::show(ctx, egui::Modal::new(egui::Id::unique(("ide-consent", question.id))), |ui| {
            ui.set_width(dialog::width(ctx, 480.0));
            chosen = consent_question(ui, &question);
        });
        // Escape refuses, as the button does (decision of the owner, 2026-11-28).
        if std::mem::take(&mut self.escaped) && chosen.is_none() {
            chosen = Some(ConsentAnswer::Refuse);
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(500));
        // Marked answered by the command, as when the palette runs it.
        let answer = chosen?;
        Some(CommandRef::with_params(consent::ANSWER_COMMAND, serde_json::json!({ "question": question.id, "answer": answer.as_str() })))
    }
}

/// Whether the name the program gave says more than its endpoint: not when it is the endpoint, nor its end after a `:`
/// (`net` gives `10.0.0.5:5025` for `tcp:10.0.0.5:5025`, `serial` gives `COM3` for `serial:COM3`).
pub fn says_more(endpoint: &str, given: &str) -> bool {
    endpoint != given && !endpoint.strip_suffix(given).is_some_and(|head| head.ends_with(':'))
}

/// The question of io.md 4: who asks, on which project, what it would reach, and the three answers.
fn consent_question(ui: &mut egui::Ui, question: &consent::Asked) -> Option<ConsentAnswer> {
    let title = match &question.reaches {
        Reaches::Endpoint { .. } => tf!("{client} wants to reach real hardware", client = question.client),
        Reaches::Path { path, folder } if path == folder => tf!("{client} wants to reach a file", client = question.client),
        Reaches::Path { .. } => tf!("{client} wants to reach a folder outside the project", client = question.client),
    };
    ui.label(RichText::new(title).strong().size(16.0));
    let project = question.project.as_ref().map(|project| project.to_string_lossy().into_owned()).unwrap_or_default();
    ui.label(tf!("Its run {run} of {project} waits for your answer.", run = question.run, project = shown_folder(&project)));
    ui.add_space(6.0);
    let mut rows: Vec<(&str, &str)> = Vec::new();
    let paths;
    match &question.reaches {
        Reaches::Endpoint { endpoint, given } => {
            rows.push((tl!("Endpoint"), endpoint));
            // The name the program gave the transport, only when it says more than the endpoint (owner, 2026-11-28).
            if says_more(endpoint, given) {
                rows.push((tl!("Name in the program"), given));
            }
        }
        Reaches::Path { path, folder } => {
            paths = (folder.to_string_lossy(), path.to_string_lossy());
            // An answer for that file alone, under a hidden name or in a folder too wide, shows no folder.
            if path != folder {
                rows.push((tl!("Folder"), shown_folder(&paths.0)));
            }
            rows.push((tl!("File"), shown_folder(&paths.1)));
        }
    }
    let value = |text: &str| egui::Label::new(RichText::new(text).monospace().strong());
    // Side by side only where the longest of each fit: a long path would push the dialog, and its answers, out of the window.
    let fits = |ui: &egui::Ui| {
        // A column of a grid is never narrower than a control.
        let width = |text: &str, style: egui::TextStyle| {
            ui.painter().layout_no_wrap(text.to_owned(), style.resolve(ui.style()), egui::Color32::PLACEHOLDER).size().x
        };
        let names = rows.iter().map(|(name, _)| width(name, egui::TextStyle::Body)).fold(ui.spacing().interact_size.x, f32::max);
        let values = rows.iter().map(|(_, text)| width(text, egui::TextStyle::Monospace)).fold(0.0, f32::max);
        names + 12.0 + values <= ui.available_width()
    };
    if dialog::is_narrow(ui) || !fits(ui) {
        // Whole, on as many lines as it takes: what the answer is about is never out of the window.
        for (name, text) in rows {
            ui.label(RichText::new(name).weak());
            ui.add(value(text).wrap_mode(egui::TextWrapMode::Wrap));
        }
    } else {
        egui::Grid::new(("ide-consent-what", question.id)).num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
            for (name, text) in rows {
                ui.label(RichText::new(name).weak());
                ui.add(value(text));
                ui.end_row();
            }
        });
    }
    ui.add_space(4.0);
    let what = match &question.reaches {
        Reaches::Endpoint { .. } => tl!("A run reaches a real instrument or device: what it sends can drive the hardware."),
        Reaches::Path { path, folder } if path == folder => tl!("A run may read and write this file."),
        Reaches::Path { .. } => tl!("A run may read and write the files under this folder."),
    };
    ui.label(RichText::new(what).weak());
    ui.add_space(8.0);
    let mut chosen = None;
    dialog::buttons(ui, |ui, side| {
        let answers: &[ConsentAnswer] = match side {
            Side::Start => &[ConsentAnswer::Refuse],
            // From the end: For this run, then Until the window closes.
            Side::End => &[ConsentAnswer::ThisRun, ConsentAnswer::UntilClosed],
        };
        for answer in answers {
            if ui.button(kit_i18n::text(answer.label())).clicked() {
                chosen = Some(*answer);
            }
        }
    });
    ui.add_space(2.0);
    let expiry = tf!("Refused in {seconds} s without an answer; never remembered after the window closes", seconds = question.seconds_left);
    ui.label(RichText::new(expiry).weak().small());
    chosen
}

/// A canonical folder as the user knows it: without the `\\?\` that Windows puts before a canonical path.
pub fn shown_folder(folder: &str) -> &str {
    folder.strip_prefix(r"\\?\").unwrap_or(folder)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_names_an_agent_by_its_signature_or_takes_the_one_attached() {
        let agent =
            |id: u64, signed: &str| Connected { id, client: "claude".to_owned(), signed: signed.to_owned(), project: "/p".to_owned(), policy: None };
        assert_eq!(named(&[], None).unwrap_err().english(), "no agent is attached");
        assert_eq!(named(&[], Some("claude")).unwrap_err().english(), "no agent is attached");
        let one = [agent(1, "claude")];
        assert_eq!(named(&one, None).unwrap().id, 1);
        assert_eq!(named(&one, Some("cursor")).unwrap_err().english(), "no agent `cursor` is attached: claude");
        let two = [agent(1, "claude"), agent(2, "claude 2")];
        assert_eq!(named(&two, Some("claude 2")).unwrap().id, 2);
        assert_eq!(named(&two, None).unwrap_err().english(), "name the agent: claude, claude 2");
    }

    fn connect(id: u64, client: &str) -> Question {
        let (client, signed) = (client.to_owned(), format!("{client} 2"));
        Question { id, client, signed, project: "/p".to_owned(), asks: Asks::Connect, seconds_left: 60 }
    }

    #[test]
    fn a_question_answered_is_not_asked_again_while_the_app_still_lists_it() {
        let mut questions = Questions::default();
        questions.set(vec![connect(1, "claude"), connect(2, "cursor")]);
        questions.answer(1, Answer::Refuse);
        questions.set(vec![connect(1, "claude"), connect(2, "cursor")]);
        assert_eq!(questions.asked.iter().map(|question| question.id).collect::<Vec<_>>(), [2]);
        assert_eq!(questions.take_answers(), vec![(1, Answer::Refuse)]);
        questions.set(vec![connect(2, "cursor")]);
        assert!(questions.answered.is_empty(), "forgotten once the app no longer lists it");
    }

    /// Review of #239: the name row says nothing new when it is the endpoint or its end after a `:`; a VISA name, or a
    /// name the transport read otherwise, says more.
    #[test]
    fn the_name_given_is_shown_only_when_it_says_more_than_the_endpoint() {
        assert!(!says_more("tcp:10.0.0.5:5025", "tcp:10.0.0.5:5025"));
        assert!(!says_more("tcp:10.0.0.5:5025", "10.0.0.5:5025"));
        assert!(!says_more("serial:COM3", "COM3"));
        assert!(says_more("tcp:10.0.0.5:5025", "TCPIP0::10.0.0.5::5025::SOCKET"));
        assert!(says_more("tcp:localhost:502", "LOCALHOST:502"));
        assert!(says_more("serial:COM3", "OM3"), "not a whole part after `:`");
    }

    #[test]
    fn the_folder_shown_has_no_prefix_of_windows() {
        assert_eq!(shown_folder(r"\\?\D:\bench"), r"D:\bench");
        assert_eq!(shown_folder("/home/ada/bench"), "/home/ada/bench");
    }
}
