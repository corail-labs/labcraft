//! What LabCraft says to the user (ide.md 2, "The messages"), which never moves the canvas nor stands over it. A message
//! that passes, a refusal, a tip, a run that failed or the answer of `Save`, is said once, in the middle of the status
//! bar. A problem of LabCraft that lasts is a [`Notice`], a line at the top of `Problems` until it is solved.
//!
//! [`Messages`] holds the message that passes and says when it goes. It knows no window: another bar shows it as that of
//! the window of the project does.

use std::collections::BTreeMap;
use std::path::PathBuf;

use kit_shell::status::Segment;

/// How long a message stays, in seconds, from its first frame, or since the pointer left it.
const SECONDS: f64 = 8.0;
/// How long the answer of `Save` stays *(proposed)*.
const SAVE_SECONDS: f64 = 4.0;

/// Not a command of the program: a click on the bench of a run, or on a run that failed, shows the panel `Run`.
pub(crate) const REVEAL_RUN: &str = "status.reveal_run";

/// A problem of LabCraft itself that lasts: a line at the top of `Problems`, until it is solved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub text: String,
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
    pub fn open_file(text: impl Into<String>, file: PathBuf) -> Notice {
        Notice { text: text.into(), offer: Some(Offer::OpenFile(file)) }
    }
}

impl From<String> for Notice {
    fn from(text: String) -> Notice {
        Notice { text, offer: None }
    }
}

/// The problems that last which the app finds outside the session: at most one of each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Lasting {
    /// The settings of the user cannot be read, or written.
    Settings,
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
    /// A run that failed: the user may be away, so its time starts at the first thing they do in a window.
    Run,
    /// The answer of `Save`.
    Save,
    /// What an undo made in the window undid: the step of this number.
    Undone(u64),
}

struct Message {
    text: String,
    kind: Kind,
    /// Since when its time runs; none until a frame shows it.
    since: Option<f64>,
    shown: bool,
}

/// The message that passes, one at a time, the last one said; and the problems that last which the app gave.
#[derive(Default)]
pub(crate) struct Messages {
    message: Option<Message>,
    /// How many were said: the number of the last one.
    said: u64,
    /// The user did something in a window since the message was said: moved the pointer, or pressed.
    moved: bool,
    /// They pressed a button or a key since then: a step written from now on is that of a later gesture.
    pressed: bool,
    /// The last step done of the history, by its number.
    step: Option<u64>,
    /// The newest step seen: one done again is no newer.
    newest: Option<u64>,
    lasting: BTreeMap<Lasting, Notice>,
}

impl Messages {
    /// Says `text`, in the place of the message before.
    pub fn say(&mut self, kind: Kind, text: impl Into<String>) {
        self.said += 1;
        self.message = Some(Message { text: text.into(), kind, since: None, shown: false });
        (self.moved, self.pressed) = (false, false);
    }

    /// What the user did in this frame of a window of the project: called for each, before what it says.
    pub fn follow_input(&mut self, ctx: &egui::Context) {
        use egui::Event::{AccessKitActionRequest, Copy, Cut, Key, MouseWheel, Paste, PointerButton, PointerMoved, Text, Touch};
        ctx.input(|input| {
            for event in &input.events {
                // The system gives Ctrl+C, Ctrl+X and Ctrl+V as what they do, with no key.
                self.pressed |= matches!(
                    event,
                    Key { pressed: true, .. } | PointerButton { pressed: true, .. } | Text(_) | Copy | Cut | Paste(_) | AccessKitActionRequest(_)
                );
                self.moved |= matches!(event, PointerMoved(_) | MouseWheel { .. } | Touch { .. });
            }
        });
        self.moved |= self.pressed;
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

    /// The message goes if it is of this kind: a run starts, and the failure of the one before is over.
    pub fn take_back(&mut self, kind: Kind) {
        self.message.take_if(|message| message.kind == kind);
    }

    /// The pointer is over the message at `now`: it stays.
    pub fn hold(&mut self, now: f64) {
        if let Some(message) = &mut self.message {
            message.since = Some(now);
        }
    }

    /// The message to show at `now`, with its number, once those whose time is up are gone. Asks for the frame in which it
    /// goes: no key nor pointer may come.
    pub fn show(&mut self, ctx: &egui::Context, now: f64) -> Option<(u64, Segment)> {
        let moved = self.moved;
        let message = self.message.as_mut()?;
        message.shown = true;
        if message.since.is_none() && (moved || message.kind != Kind::Run) {
            message.since = Some(now);
        }
        if let Some(since) = message.since {
            let left = since + if message.kind == Kind::Save { SAVE_SECONDS } else { SECONDS } - now;
            if left <= 0.0 {
                self.message = None;
                return None;
            }
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
        }
        let segment = Segment::new(message.text.as_str());
        let segment = match message.kind {
            Kind::Refusal => segment.alert(),
            Kind::Run => segment.alert().command(REVEAL_RUN).hover("Click to show Run"),
            Kind::Tip | Kind::Save | Kind::Undone(_) => segment,
        };
        Some((self.said, segment))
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

    fn said(messages: &mut Messages, now: f64) -> Option<String> {
        messages.show(&egui::Context::default(), now).map(|(_, segment)| segment.text)
    }

    /// The user presses a key in a window.
    fn press(messages: &mut Messages) {
        (messages.moved, messages.pressed) = (true, true);
    }

    #[test]
    fn a_message_goes_when_its_time_is_up_and_stays_under_the_pointer() {
        let mut messages = Messages::default();
        messages.say(Kind::Refusal, "no");
        assert!(messages.waits());
        // Its time runs from its first frame, not from when it was said.
        assert_eq!(said(&mut messages, 100.0).as_deref(), Some("no"));
        assert!(!messages.waits());
        assert_eq!(said(&mut messages, 107.9).as_deref(), Some("no"));
        messages.hold(107.9);
        assert_eq!(said(&mut messages, 115.8).as_deref(), Some("no"));
        assert_eq!(said(&mut messages, 116.0), None);
        messages.say(Kind::Save, "written");
        assert!(said(&mut messages, 200.0).is_some() && said(&mut messages, 203.9).is_some() && said(&mut messages, 204.0).is_none());
    }

    #[test]
    fn a_new_message_takes_the_place_of_the_one_before_even_with_the_same_words() {
        let mut messages = Messages::default();
        messages.say(Kind::Refusal, "no");
        let first = messages.show(&egui::Context::default(), 0.0).map(|(number, _)| number);
        messages.say(Kind::Refusal, "no");
        let second = messages.show(&egui::Context::default(), 7.0).map(|(number, _)| number);
        assert_ne!(first, second, "announced again");
        assert!(said(&mut messages, 14.0).is_some(), "its own time");
    }

    #[test]
    fn a_gesture_done_takes_the_message_away_but_not_the_step_that_it_speaks_of() {
        let mut messages = Messages::default();
        messages.follow_step(Some(1), true);
        messages.say(Kind::Tip, "1 bend left out");
        messages.follow_step(Some(2), true);
        assert!(said(&mut messages, 0.0).is_some(), "the step of its own gesture");
        press(&mut messages);
        messages.follow_step(Some(3), false);
        assert!(said(&mut messages, 0.1).is_some(), "the step of an agent");
        messages.follow_step(Some(4), true);
        assert!(said(&mut messages, 0.2).is_none(), "a later gesture");
        messages.say(Kind::Refusal, "no");
        press(&mut messages);
        messages.follow_step(Some(3), false);
        assert!(said(&mut messages, 0.3).is_none(), "an undo, whoever made the step now the last");
        messages.say(Kind::Refusal, "no");
        press(&mut messages);
        messages.follow_step(Some(4), false);
        assert!(said(&mut messages, 0.4).is_none(), "a redo");
        messages.follow_step(Some(5), false);
        messages.say(Kind::Refusal, "no");
        press(&mut messages);
        messages.follow_step(Some(5), false);
        assert!(said(&mut messages, 0.5).is_some(), "no other step");
    }

    #[test]
    fn what_was_undone_stays_when_its_undo_is_read_late_and_goes_at_the_next_gesture() {
        let mut messages = Messages::default();
        messages.follow_step(Some(2), true);
        messages.say(Kind::Undone(2), "Undone: b · user");
        press(&mut messages);
        messages.follow_step(Some(1), true);
        assert!(said(&mut messages, 0.0).is_some(), "the undo that it says");
        messages.follow_step(Some(2), true);
        assert!(said(&mut messages, 0.1).is_none(), "a redo");
        messages.say(Kind::Undone(2), "Undone: b · user");
        press(&mut messages);
        messages.follow_step(Some(3), true);
        assert!(said(&mut messages, 0.2).is_none(), "a new step");
        messages.say(Kind::Undone(3), "Undone: c · user");
        assert!(messages.show(&egui::Context::default(), 0.3).is_some_and(|(_, segment)| !segment.alert), "no orange mark");
        messages.follow_step(Some(4), true);
        assert!(said(&mut messages, 0.4).is_none(), "a step made before the answer of the undo came, with no key since");
    }

    #[test]
    fn a_run_that_failed_waits_for_the_user_and_goes_when_another_starts() {
        let mut messages = Messages::default();
        messages.say(Kind::Run, "Run main: no");
        assert!(said(&mut messages, 0.0).is_some() && said(&mut messages, 3_600.0).is_some());
        messages.moved = true;
        assert!(said(&mut messages, 3_601.0).is_some() && said(&mut messages, 3_608.9).is_some());
        assert!(said(&mut messages, 3_609.0).is_none());
        messages.say(Kind::Run, "Run main: no");
        messages.take_back(Kind::Run);
        assert!(said(&mut messages, 3_610.0).is_none());
        messages.say(Kind::Refusal, "no");
        messages.take_back(Kind::Run);
        assert!(said(&mut messages, 3_611.0).is_some(), "only that of a run");
    }

    #[test]
    fn no_agent_is_said_only_with_ai_on() {
        let mut messages = Messages::default();
        messages.set_lasting(Lasting::Agents, Some("no agent".to_owned().into()));
        messages.set_lasting(Lasting::Settings, Some("settings".to_owned().into()));
        assert_eq!((messages.lasting(true).count(), messages.lasting(false).count()), (2, 1));
        messages.set_lasting(Lasting::Settings, None);
        assert_eq!(messages.lasting(false).count(), 0);
    }
}
