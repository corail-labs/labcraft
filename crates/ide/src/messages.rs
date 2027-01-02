//! What LabCraft says to the user (ide.md 2, "The messages"), which never moves the canvas nor stands over it. A message
//! that passes, a refusal, a tip, a run that failed or the answer of `Save`, is said once, in the middle of the status
//! bar. A problem of LabCraft that lasts is a [`Notice`], a line at the top of `Problems` until it is solved.
//!
//! [`Messages`] holds the message that passes, the window where it is said, and when it goes. It draws nothing: the status bar
//! of that window shows it.

use std::collections::BTreeMap;
use std::path::PathBuf;

use kit_i18n::{Said, tl};
use kit_shell::status::Segment;
use labcraft_engine::panics::is_bug;
use labcraft_engine::view::Opened;
use labcraft_types::printed::printable_line;

/// How long a message stays, in seconds, from its first frame, or since the pointer left it.
const SECONDS: f64 = 8.0;
/// How long the answer of `Save` stays *(proposed)*.
const SAVE_SECONDS: f64 = 4.0;

/// Not a command of the program: a click on the bench of a run shows the panel `Run`.
pub(crate) const REVEAL_RUN: &str = "status.reveal_run";
/// [`REVEAL_RUN`], on the function whose run the message says.
pub(crate) const REVEAL_RUN_SAID: &str = "status.reveal_run_said";
/// Not a command of the program either: a click on the message of a bug of LabCraft opens the form of a report.
pub(crate) const REPORT_SAID: &str = "status.report_said";
/// Nor this: a click on the message of a report that did not arrive opens its form again.
pub(crate) const SEND_SAID: &str = "status.send_said";
/// A click on the message of the libraries that changed opens the page of the first.
pub(crate) const CHANGED_SAID: &str = "status.changed_said";
/// How long an error said is the last one, for a report, in seconds *(proposed)*.
const LAST_ERROR_SECONDS: f64 = 60.0;

/// A problem of LabCraft itself that lasts: a line at the top of `Problems`, until it is solved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub text: Said,
    pub offer: Option<Offer>,
}

/// What a line of LabCraft offers beside its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Offer {
    /// `Open the file`: this file of the disk, outside the project, in the editor of the system.
    OpenFile(PathBuf),
    /// `Show the text`: this file of the project, in its view `Text`.
    ShowText(String),
}

impl Notice {
    pub fn open_file(text: Said, file: PathBuf) -> Notice {
        Notice { text, offer: Some(Offer::OpenFile(file)) }
    }

    /// What `Copy` takes of its line in `Problems`: its text, after its file when the text does not name it (ide.md 4).
    pub fn to_copy(&self) -> String {
        let file = match &self.offer {
            Some(Offer::OpenFile(path)) => path.display().to_string(),
            Some(Offer::ShowText(file)) => file.clone(),
            None => String::new(),
        };
        let text = self.text.to_string();
        printable_line(&if text.contains(&file) { text } else { format!("{file}: {text}") })
    }
}

impl From<Said> for Notice {
    fn from(text: Said) -> Notice {
        Notice { text, offer: None }
    }
}

/// The problems that last which the app finds outside the session: at most one of each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Lasting {
    /// The settings of the user cannot be read, or written.
    Settings,
    /// The window will not write its layout nor the projects opened last.
    Window,
    /// No agent can attach to the window: not said while AI is off.
    Agents,
}

/// What a message is, which says how it looks and when it goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Why a command or a gesture was refused.
    Refusal,
    /// What a gesture that was done left out or broke, or what it added where the user does not look.
    Tip,
    /// A run that ended, and `failed` or not, or `lost` an error: the user may be away, so its time starts at the first thing they do in a
    /// window.
    Run { failed: bool, lost: bool },
    /// Why `Run` started nothing: an error of the program, where the window goes. It keeps its time, whatever is shown and selected
    /// on the way.
    NotRun,
    /// The answer of `Save`.
    Save,
    /// What a report came to, its form closed: as the end of a run, it waits for the user. Never the error of a later report.
    Sent { failed: bool },
    /// What an undo made in the window undid: the step of this number.
    Undone(u64),
    /// Libraries of other folders changed since the project was last open: said once, it waits for the user. `page`: a click opens one.
    Changed { page: bool },
}

struct Message {
    text: Said,
    kind: Kind,
    /// The tab whose window says it; none, or a tab with no window of the system, the window of the project.
    window: Option<Opened>,
    /// Since when its time runs; none until a frame shows it.
    since: Option<f64>,
    shown: bool,
}

/// The message that passes, one at a time, the last one said; and the problems that last which the app gave.
#[derive(Default)]
pub(crate) struct Messages {
    message: Option<Message>,
    /// The detached tab whose window of the system is drawn now, or whose requests run: what is said meanwhile is said there.
    /// None, the window of the project.
    pub here: Option<Opened>,
    /// How many were said: the number of the last one.
    said: u64,
    /// The user did something in the window that says the message since it was said: moved the pointer, or pressed.
    moved: bool,
    /// They pressed a button or a key since then: a step written from now on is that of a later gesture.
    pressed: bool,
    /// The last step done of the history, by its number.
    step: Option<u64>,
    /// The newest step seen: one done again is no newer.
    newest: Option<u64>,
    /// The tab shown in the project window, once observed.
    tab: Option<Option<Opened>>,
    lasting: BTreeMap<Lasting, Notice>,
    /// The last refusal or failed run said, in English, and since when a frame has shown it.
    error: Option<(String, Option<f64>)>,
}

impl Messages {
    /// Says `text` where the user acts now ([`Messages::here`]), in the place of the message before.
    pub fn say(&mut self, kind: Kind, text: Said) {
        self.say_in(self.here.clone(), kind, text);
    }

    /// Says `text` in the window of a tab (that of the project, unless the tab has one of the system), in the place of the message before, whichever
    /// window said it: for an answer that comes after the gesture.
    pub fn say_in(&mut self, window: Option<Opened>, kind: Kind, text: Said) {
        self.said += 1;
        if matches!(kind, Kind::Refusal | Kind::NotRun | Kind::Run { failed: true, .. }) {
            self.error = Some((text.english(), None));
        }
        self.message = Some(Message { text, kind, window, since: None, shown: false });
        (self.moved, self.pressed) = (false, false);
    }

    /// What the user did in this frame of the window of the detached `tab`, or of that of the project: called for each, before
    /// what it says.
    pub fn follow_input(&mut self, ctx: &egui::Context, tab: Option<&Opened>) {
        use egui::Event::{AccessKitActionRequest, Copy, Cut, Key, MouseWheel, Paste, PointerButton, PointerMoved, Text, Touch};
        let (mut pressed, mut moved) = (false, false);
        ctx.input(|input| {
            for event in &input.events {
                // The system gives Ctrl+C, Ctrl+X and Ctrl+V as what they do, with no key.
                pressed |= matches!(
                    event,
                    Key { pressed: true, .. } | PointerButton { pressed: true, .. } | Text(_) | Copy | Cut | Paste(_) | AccessKitActionRequest(_)
                );
                moved |= matches!(event, PointerMoved(_) | MouseWheel { .. } | Touch { .. });
            }
        });
        self.pressed |= pressed;
        self.moved |= (pressed || moved) && self.message.as_ref().is_some_and(|message| message.window.as_ref() == tab);
    }

    /// The last step done of the history, `own` when the window made the last one. A gesture done takes the message before it away; the step
    /// of the gesture that the message speaks of comes with no press since, and leaves it.
    pub fn follow_step(&mut self, step: Option<u64>, own: bool) {
        // Undone or done again, the last step is one already seen, whoever made it.
        let seen = step <= self.newest;
        let undone = match self.message {
            Some(Message { kind: Kind::Undone(undone), .. }) => Some(undone),
            _ => None,
        };
        // The undo that the message says, whatever the user did before the history was read again.
        let told = undone.is_some() && step < undone && undone <= self.step;
        // A step made since that undo, before its answer came.
        let past = undone.is_some() && step > undone && own;
        if step != self.step && (own || seen) && (self.pressed || past) && !told {
            self.message = None;
        }
        self.step = step;
        self.newest = self.newest.max(step);
    }

    /// How many messages have been said so far.
    pub fn said(&self) -> u64 {
        self.said
    }

    /// The tab shown in the project window: going to another one takes a shown refusal away unless the tab that comes is
    /// the window of the message itself (a detached tab docking back), while a result (such as the end of a run or
    /// `Save`) keeps its time.
    pub fn follow_tab(&mut self, tab: Option<&Opened>) {
        if let Some(previous) = &self.tab {
            if previous.as_ref() == tab {
                return;
            }
            self.message.take_if(|message| message.kind == Kind::Refusal && message.shown && (tab.is_none() || message.window.as_ref() != tab));
        }
        self.tab = Some(tab.cloned());
    }

    /// The message goes if it is of this kind.
    pub fn take_back(&mut self, kind: Kind) {
        self.message.take_if(|message| message.kind == kind);
    }

    /// A refusal that the user has seen goes.
    pub fn take_back_refusal(&mut self) {
        self.message.take_if(|message| message.kind == Kind::Refusal && message.shown);
    }

    /// What was said of a run goes: another one starts, or the user looks at it.
    pub fn take_back_run(&mut self) {
        self.message.take_if(|message| matches!(message.kind, Kind::Run { .. } | Kind::NotRun));
    }

    /// The pointer is over the message at `now`: it stays.
    pub fn hold(&mut self, now: f64) {
        if let Some(message) = &mut self.message {
            message.since = Some(now);
        }
    }

    /// Takes away the message whose time is up at `now`; the others show in this frame ([`Messages::shown_in`]). Once a frame,
    /// for all the windows: `seen` says whether the user sees that of a tab. The window of the project says the message of
    /// one that closed, or that is minimized. Asks for the frame in which it goes: no key nor pointer may come.
    pub fn follow_time(&mut self, ctx: &egui::Context, now: f64, seen: impl Fn(&Opened) -> bool) {
        if let Some((_, since)) = &mut self.error {
            since.get_or_insert(now);
        }
        let moved = self.moved;
        let Some(message) = &mut self.message else { return };
        message.shown = true;
        message.window.take_if(|tab| !seen(tab));
        if message.since.is_none() && (moved || !matches!(message.kind, Kind::Run { .. } | Kind::Sent { .. } | Kind::Changed { .. })) {
            message.since = Some(now);
        }
        if let Some(since) = message.since {
            let left = since + if message.kind == Kind::Save { SAVE_SECONDS } else { SECONDS } - now;
            if left <= 0.0 {
                self.message = None;
                return;
            }
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
        }
    }

    /// The message that the window of the detached `tab` shows (none, that of the project), with its number. One said since
    /// [`Messages::follow_time`] waits for the next frame.
    pub fn shown_in(&self, tab: Option<&Opened>) -> Option<(u64, Segment)> {
        let message = self.message.as_ref().filter(|message| message.shown && message.window.as_ref() == tab)?;
        let segment = Segment::new(message.text.to_string());
        let segment = match message.kind {
            Kind::Refusal if is_bug(&message.text.english()) => segment.command(REPORT_SAID).hover(tl!("Click to report this bug")).alert(),
            Kind::Refusal => segment.alert(),
            Kind::NotRun => segment.error(),
            Kind::Run { failed, lost } => {
                let segment = segment.command(REVEAL_RUN_SAID).hover(if lost { tl!("Click to go to the node") } else { tl!("Click to show Run") });
                if failed || lost { segment.alert() } else { segment }
            }
            Kind::Sent { failed: true } => segment.command(SEND_SAID).hover(tl!("Click to open the report")).alert(),
            Kind::Changed { page: true } => segment.command(CHANGED_SAID).hover(tl!("Click to open its page")),
            Kind::Tip | Kind::Save | Kind::Undone(_) | Kind::Sent { failed: false } | Kind::Changed { page: false } => segment,
        };
        Some((self.said, segment))
    }

    /// Why something was refused in the window of the project, while it is said, when it was said after the message `since`
    /// ([`Messages::said`]): for a dialog, which may hide the status bar.
    pub fn refusal_since(&self, since: u64) -> Option<String> {
        let message = self.message.as_ref().filter(|message| message.kind == Kind::Refusal && message.window.is_none())?;
        (self.said > since).then(|| message.text.to_string())
    }

    /// Why the settings of the user cannot be read or written, while they cannot.
    pub fn settings_problem(&self) -> Option<String> {
        self.lasting.get(&Lasting::Settings).map(|notice| notice.text.to_string())
    }

    /// The last refusal or failed run, said a short time before `now`, in English, for a report.
    pub fn last_error(&self, now: f64) -> Option<&str> {
        let (text, since) = self.error.as_ref()?;
        since.is_none_or(|since| now - since <= LAST_ERROR_SECONDS).then_some(text.as_str())
    }

    /// The bug of LabCraft that the message says, in English, for a report.
    pub fn bug(&self) -> Option<String> {
        self.message.as_ref().map(|message| message.text.english()).filter(|text| is_bug(text))
    }

    /// Whether a message is said, or waits to be.
    pub fn is_saying(&self) -> bool {
        self.message.is_some()
    }

    /// Whether the message was said after the bar was drawn, and waits for the next frame.
    pub fn waits(&self) -> bool {
        self.message.as_ref().is_some_and(|message| !message.shown)
    }

    /// A problem that lasts, or none once it is solved.
    pub fn set_lasting(&mut self, what: Lasting, notice: Option<Notice>) {
        match notice {
            Some(notice) => self.lasting.insert(what, notice),
            None => self.lasting.remove(&what),
        };
    }

    /// The problems that last which the app gave, `ai` when the switch of AI is on.
    pub fn lasting(&self, ai: bool) -> impl Iterator<Item = &Notice> {
        self.lasting.iter().filter(move |(what, _)| ai || **what != Lasting::Agents).map(|(_, notice)| notice)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the window of the project shows.
    fn shown(messages: &mut Messages, now: f64) -> Option<(u64, Segment)> {
        messages.follow_time(&egui::Context::default(), now, |_| false);
        messages.shown_in(None)
    }

    fn said(messages: &mut Messages, now: f64) -> Option<String> {
        shown(messages, now).map(|(_, segment)| segment.text)
    }

    /// The user presses a key in a window.
    fn press(messages: &mut Messages) {
        (messages.moved, messages.pressed) = (true, true);
    }

    fn written(text: &str) -> Said {
        Said::as_it_is(text.to_owned())
    }

    #[test]
    fn a_message_goes_when_its_time_is_up_and_stays_under_the_pointer() {
        let mut messages = Messages::default();
        messages.say(Kind::Refusal, written("no"));
        assert!(messages.waits());
        // Its time runs from its first frame, not from when it was said.
        assert_eq!(said(&mut messages, 100.0).as_deref(), Some("no"));
        assert!(!messages.waits());
        assert_eq!(said(&mut messages, 107.9).as_deref(), Some("no"));
        messages.hold(107.9);
        assert_eq!(said(&mut messages, 115.8).as_deref(), Some("no"));
        assert_eq!(said(&mut messages, 116.0), None);
        messages.say(Kind::Save, written("written"));
        assert!(said(&mut messages, 200.0).is_some() && said(&mut messages, 203.9).is_some() && said(&mut messages, 204.0).is_none());
    }

    #[test]
    fn a_new_message_takes_the_place_of_the_one_before_even_with_the_same_words() {
        let mut messages = Messages::default();
        messages.say(Kind::Refusal, written("no"));
        let first = shown(&mut messages, 0.0).map(|(number, _)| number);
        messages.say(Kind::Refusal, written("no"));
        let second = shown(&mut messages, 7.0).map(|(number, _)| number);
        assert_ne!(first, second, "announced again");
        assert!(said(&mut messages, 14.0).is_some(), "its own time");
    }

    #[test]
    fn a_gesture_done_takes_the_message_away_but_not_the_step_that_it_speaks_of() {
        let mut messages = Messages::default();
        messages.follow_step(Some(1), true);
        messages.say(Kind::Tip, written("1 bend left out"));
        messages.follow_step(Some(2), true);
        assert!(said(&mut messages, 0.0).is_some(), "the step of its own gesture");
        press(&mut messages);
        messages.follow_step(Some(3), false);
        assert!(said(&mut messages, 0.1).is_some(), "the step of an agent");
        messages.follow_step(Some(4), true);
        assert!(said(&mut messages, 0.2).is_none(), "a later gesture");
        messages.say(Kind::Refusal, written("no"));
        press(&mut messages);
        messages.follow_step(Some(3), false);
        assert!(said(&mut messages, 0.3).is_none(), "an undo, whoever made the step now the last");
        messages.say(Kind::Refusal, written("no"));
        press(&mut messages);
        messages.follow_step(Some(4), false);
        assert!(said(&mut messages, 0.4).is_none(), "a redo");
        messages.follow_step(Some(5), false);
        messages.say(Kind::Refusal, written("no"));
        press(&mut messages);
        messages.follow_step(Some(5), false);
        assert!(said(&mut messages, 0.5).is_some(), "no other step");
    }

    #[test]
    fn what_was_undone_stays_when_its_undo_is_read_late_and_goes_at_the_next_gesture() {
        let mut messages = Messages::default();
        messages.follow_step(Some(2), true);
        messages.say(Kind::Undone(2), written("Undone: b · user"));
        press(&mut messages);
        messages.follow_step(Some(1), true);
        assert!(said(&mut messages, 0.0).is_some(), "the undo that it says");
        messages.follow_step(Some(2), true);
        assert!(said(&mut messages, 0.1).is_none(), "a redo");
        messages.say(Kind::Undone(2), written("Undone: b · user"));
        press(&mut messages);
        messages.follow_step(Some(3), true);
        assert!(said(&mut messages, 0.2).is_none(), "a new step");
        messages.say(Kind::Undone(3), written("Undone: c · user"));
        assert!(shown(&mut messages, 0.3).is_some_and(|(_, segment)| !segment.alert), "no orange mark");
        messages.follow_step(Some(4), true);
        assert!(said(&mut messages, 0.4).is_none(), "a step made before the answer of the undo came, with no key since");
    }

    #[test]
    fn a_run_that_failed_waits_for_the_user_and_goes_when_another_starts() {
        let mut messages = Messages::default();
        messages.say(Kind::Run { failed: true, lost: false }, written("Run main: no"));
        assert!(said(&mut messages, 0.0).is_some() && said(&mut messages, 3_600.0).is_some());
        messages.moved = true;
        assert!(said(&mut messages, 3_601.0).is_some() && said(&mut messages, 3_608.9).is_some());
        assert!(said(&mut messages, 3_609.0).is_none());
        messages.say(Kind::Run { failed: true, lost: false }, written("Run main: no"));
        messages.take_back_run();
        assert!(said(&mut messages, 3_610.0).is_none());
        messages.say(Kind::Refusal, written("no"));
        messages.take_back_run();
        assert!(said(&mut messages, 3_611.0).is_some(), "only that of a run");
    }

    #[test]
    fn going_to_another_tab_clears_a_refusal_and_keeps_a_result() {
        let mut messages = Messages::default();
        let first = Opened::Function("check_voltage".to_owned());
        let second = Opened::Function("broken".to_owned());
        messages.follow_tab(Some(&first));
        messages.say(Kind::Refusal, written("`Problems` lists no problem of `check_voltage`"));
        // Before a frame shows it, neither a command nor a tab change takes the refusal away.
        messages.take_back_refusal();
        messages.follow_tab(Some(&second));
        assert!(said(&mut messages, 0.0).is_some(), "unshown refusal stays until drawn");

        messages.follow_tab(Some(&second));
        assert!(said(&mut messages, 0.1).is_some(), "same tab keeps the refusal");
        messages.follow_tab(Some(&first));
        assert!(said(&mut messages, 0.2).is_none(), "another tab clears a shown refusal");

        // A refusal of a detached tab stays when that same tab docks into the project window.
        let ctx = egui::Context::default();
        messages.say_in(Some(second.clone()), Kind::Refusal, written("W starts a wire from a terminal"));
        messages.follow_time(&ctx, 0.5, |tab| tab == &second);
        messages.follow_tab(Some(&second));
        assert!(messages.message.is_some(), "docking the message's own tab keeps the refusal");

        messages.say(Kind::Run { failed: false, lost: false }, written("Run broken: Ended in 9 ms"));
        assert!(said(&mut messages, 1.0).is_some());
        messages.follow_tab(Some(&first));
        assert!(said(&mut messages, 1.1).is_some(), "a run result keeps its time");

        messages.say(Kind::Save, written("Already written: every change is, as you make it"));
        assert!(said(&mut messages, 2.0).is_some());
        messages.follow_tab(Some(&second));
        assert!(said(&mut messages, 2.1).is_some(), "a save result keeps its time");
    }

    #[test]
    fn no_agent_is_said_only_with_ai_on() {
        let mut messages = Messages::default();
        messages.set_lasting(Lasting::Agents, Some(written("no agent").into()));
        messages.set_lasting(Lasting::Settings, Some(written("settings").into()));
        assert_eq!((messages.lasting(true).count(), messages.lasting(false).count()), (2, 1));
        messages.set_lasting(Lasting::Settings, None);
        assert_eq!(messages.lasting(false).count(), 0);
    }
}
