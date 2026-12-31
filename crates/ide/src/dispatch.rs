//! The keys the window runs itself (notation 2.6): each frame, the key presses of egui's input that run a command of
//! the window's keymap, in press order, taken out of the input so that no widget sees them too.
//!
//! The Craft runtime matches only the keys of its own commands; the window's commands are in its catalog with
//! `Dispatch::App` (their chords show in the menus and the runtime leaves their keys in egui's input), and the canvas
//! claims its keys (`host_canvas`). This is the loop of craft-libs' former `craft_keymap::egui::Dispatcher` (MIT OR
//! Apache-2.0, as LabCraft), on its `Matcher`.

use craft_keymap::{CommandRef, Key, KeyInput, Keymap, Layout, Matcher, Mods, Platform, Press};
use egui::{Event, InputState, Key as EguiKey};

/// What a key press runs.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub command: CommandRef,
    /// The text of the Paste event that ran the command, or on the web of the Paste event that came with its press.
    pub pasted: Option<String>,
}

/// eframe's web build sends a press's Text event first when no text field has focus.
const TEXT_FIRST: bool = cfg!(target_arch = "wasm32");

/// Runs a keymap against egui's input, one call per frame (per viewport) before the UI reads its keys.
///
/// A press (not a repeat) that runs a command is removed from the events, with the text it typed when it has no
/// command modifier. egui's Copy, Cut and Paste events count as their chords outside text fields (Cmd+C, Cmd+X,
/// Cmd+V; Shift+Delete and Shift+Insert), and a Paste event's text goes with its hit. While `typing`, the text field
/// keeps the plain clipboard chords and every press that typed text, except off macOS a press with the left Alt held,
/// which runs its command (#538).
#[derive(Clone, Debug, Default)]
pub struct Dispatcher {
    matcher: Matcher,
    layout: Layout,
    /// Whether right Alt is held: egui-winit reports AltGr with neither Ctrl nor Alt, so its presses would otherwise
    /// teach the layout as plain ones.
    right_alt: bool,
}

impl Dispatcher {
    /// The commands this frame's key presses run with `active` focus, in press order, among those that `accept` takes: a
    /// press of another command stays in the events.
    pub fn dispatch(
        &mut self,
        input: &mut InputState,
        keymap: &Keymap,
        active: &craft_keymap::Active,
        accept: &dyn Fn(&CommandRef) -> bool,
    ) -> Vec<Hit> {
        if let Some(latin) = input.keyboard_layout_is_latin() {
            self.layout.set_latin(Some(latin));
        }
        // Most frames have no key: nothing to match, nor to learn.
        let keyed = |event: &Event| matches!(event, Event::Key { .. } | Event::Copy | Event::Cut | Event::Paste(_) | Event::WindowFocused(false));
        if !input.events.iter().any(keyed) {
            return Vec::new();
        }
        let platform = keymap.platform();
        let now = input.time;
        let frame_mods = Mods::from_egui(&input.modifiers, platform);
        let mut hits = Vec::new();
        let mut events = std::mem::take(&mut input.events);
        let text_of = text_of_press(&events, TEXT_FIRST && !active.typing);
        let altgr = self.learn(&events, &text_of, platform);
        // Ctrl and Alt that are really held show in the modifiers of the frame, also with the right Alt of a layout without AltGr.
        if active.typing && platform == Platform::Windows && !input.modifiers.ctrl {
            events.iter_mut().zip(&altgr).filter(|(_, held)| **held).for_each(|(event, _)| types_with_altgr(event));
        }
        let mut kept = Vec::with_capacity(events.len());
        let mut drop = vec![false; events.len()];
        // The web build sends both a clipboard key press and the clipboard event it causes. The press decides: its
        // event goes with it when it runs a command and stays otherwise.
        let causes = clipboard_event_follows(&events, &self.layout, platform, input);
        let mut caused_taken: Vec<Option<bool>> = vec![None; events.len()];
        let mark = |taken: &mut Vec<Option<bool>>, j: usize, ran: bool| {
            if let Some(slot) = taken.get_mut(j) {
                *slot = Some(ran);
            }
        };
        for (i, event) in events.into_iter().enumerate() {
            let typed = text_of.get(i).copied().flatten();
            let caused = causes.get(i).cloned().flatten();
            match &event {
                Event::Key { pressed: true, repeat: false, .. } => {
                    let key = key_input(&event, platform, input);
                    if let Some(chord) = self.layout.resolve(&key) {
                        let plain_clip = is_plain_clipboard(chord.key, chord.mods);
                        let right_alt = altgr.get(i).copied().unwrap_or(self.right_alt);
                        let types = typed.is_some() && !alt_runs(platform, key.mods.alt, right_alt);
                        let keep = active.typing && (types || plain_clip);
                        if keep {
                            if let Some((j, _)) = caused {
                                mark(&mut caused_taken, j, false);
                            }
                            kept.push((i, event));
                            continue;
                        }
                        let hit = self
                            .press(&key, now, keymap, active, accept)
                            .map(|command| Hit { command, pasted: caused.as_ref().and_then(|(_, text)| text.clone()) });
                        if let Some((j, _)) = caused {
                            mark(&mut caused_taken, j, hit.is_some());
                        }
                        if let Some(hit) = hit {
                            hits.push(hit);
                            if let Some(slot) = typed.filter(|_| !key.mods.cmd && !key.mods.ctrl).and_then(|j| drop.get_mut(j)) {
                                *slot = true;
                            }
                            continue;
                        }
                    }
                }
                // A repeat leaves its clipboard event in place with it.
                Event::Key { pressed: true, repeat: true, .. } => {
                    if let Some((j, _)) = caused {
                        mark(&mut caused_taken, j, false);
                    }
                }
                // Desktop clipboard events, and web ones whose press stayed or ran nothing.
                Event::Copy | Event::Cut | Event::Paste(_) => match caused_taken.get(i).copied().flatten() {
                    Some(true) => continue,
                    Some(false) => {}
                    None => {
                        let (key, held) = clipboard_chord(&event, frame_mods);
                        // A focused text field copies and pastes on the plain chords itself.
                        let look = !is_plain_clipboard(key, held) || !active.typing;
                        let hit = if look { self.press(&KeyInput::new(held).with_typed(key), now, keymap, active, accept) } else { None };
                        if let Some(command) = hit {
                            let pasted = if let Event::Paste(text) = &event { Some(text.clone()) } else { None };
                            hits.push(Hit { command, pasted });
                            continue;
                        }
                    }
                },
                _ => {}
            }
            kept.push((i, event));
        }
        input.events = kept.into_iter().filter(|(i, _)| drop.get(*i) != Some(&true)).map(|(_, event)| event).collect();
        hits
    }

    /// Teaches the layout what this frame's presses typed, and gives whether right Alt was held at each event.
    fn learn(&mut self, events: &[Event], text_of: &[Option<usize>], platform: Platform) -> Vec<bool> {
        let mut held = Vec::with_capacity(events.len());
        for (event, text) in events.iter().zip(text_of) {
            match event {
                Event::Key { physical_key: Some(EguiKey::AltRight), pressed, .. } => self.right_alt = *pressed,
                Event::WindowFocused(false) => self.right_alt = false,
                _ => {}
            }
            held.push(self.right_alt);
            if self.right_alt {
                continue;
            }
            let Some(Event::Text(text)) = text.and_then(|j| events.get(j)) else { continue };
            if let Some(KeyInput { mods, physical: Some(physical), .. }) = KeyInput::from_egui(event, platform) {
                self.layout.observe(physical, mods, text);
            }
        }
        held
    }

    fn press(
        &mut self,
        input: &KeyInput,
        now: f64,
        keymap: &Keymap,
        active: &craft_keymap::Active,
        accept: &dyn Fn(&CommandRef) -> bool,
    ) -> Option<CommandRef> {
        let press = Press { input, repeat: false, now, active, outer: &[] };
        self.matcher.press_where(&self.layout, keymap, &press, accept).map(|hit| hit.command)
    }
}

/// Gives back a press of AltGr as egui-winit reports it on Windows, with neither Ctrl nor Alt. The Craft runtime reads it as
/// Ctrl+Alt where it sees no text field, and the view `Text` is none for it: with Ctrl, `ą` of a Polish keyboard would select
/// the whole text before it is typed.
fn types_with_altgr(event: &mut Event) {
    if let Event::Key { pressed: true, modifiers, .. } = event
        && modifiers.ctrl
        && modifiers.alt
    {
        *modifiers = egui::Modifiers { shift: modifiers.shift, ..egui::Modifiers::NONE };
    }
}

/// Whether a press with Alt held runs its command rather than types its text: off macOS, with the left Alt (egui-winit
/// sends a Text event for it; the right Alt is AltGr and types). Option on macOS types characters.
fn alt_runs(platform: Platform, alt: bool, right_alt: bool) -> bool {
    alt && !right_alt && platform != Platform::Mac
}

/// A press as [`KeyInput::from_egui`] reads it, with the Latin layout's character `input` reports for its key.
fn key_input(event: &Event, platform: Platform, input: &InputState) -> KeyInput {
    let mut key = KeyInput::from_egui(event, platform).unwrap_or_default();
    if let Event::Key { physical_key: Some(physical), .. } = event {
        key.latin = input.latin_layout_char(*physical);
    }
    key
}

/// A clipboard event: Copy, Cut or Paste, as an index.
fn event_clip(event: &Event) -> Option<usize> {
    match event {
        Event::Copy => Some(0),
        Event::Cut => Some(1),
        Event::Paste(_) => Some(2),
        _ => None,
    }
}

/// The clipboard event a backend sends for a press, if any, as [`event_clip`]'s index.
fn clipboard_kind(key: Key, held: Mods) -> Option<usize> {
    match key {
        Key::C if held.cmd => Some(0),
        Key::X if held.cmd => Some(1),
        Key::V if held.cmd => Some(2),
        Key::Delete if held.shift => Some(1),
        Key::Insert if held.shift => Some(2),
        Key::Insert if held.cmd || held.ctrl => Some(0),
        _ => None,
    }
}

/// For each clipboard key press whose clipboard event comes later in the frame, as the web build sends them: the index
/// of that event, and the text of a Paste event.
fn clipboard_event_follows(events: &[Event], layout: &Layout, platform: Platform, input: &InputState) -> Vec<Option<(usize, Option<String>)>> {
    let mut out = vec![None; events.len()];
    let mut ahead: [Option<usize>; 3] = [None; 3];
    for (i, event) in events.iter().enumerate().rev() {
        if let Some(seen) = event_clip(event).and_then(|clip| ahead.get_mut(clip)) {
            *seen = Some(i);
        } else if let Event::Key { pressed: true, .. } = event {
            let chord = layout.resolve(&key_input(event, platform, input));
            let clip = chord.and_then(|chord| clipboard_kind(chord.key, chord.mods));
            if let Some(j) = clip.and_then(|clip| ahead.get_mut(clip)).and_then(Option::take) {
                let text = if let Some(Event::Paste(text)) = events.get(j) { Some(text.clone()) } else { None };
                if let Some(slot) = out.get_mut(i) {
                    *slot = Some((j, text));
                }
            }
        }
    }
    out
}

/// For each key press, the index of the Text event it typed. egui-winit, and eframe's web text agent while a text field
/// has focus, send the Text after the press, before the next one. With `text_first` (eframe's web build with no text
/// field focused) the Text comes right before its press, and only for a press without Ctrl or Cmd.
fn text_of_press(events: &[Event], text_first: bool) -> Vec<Option<usize>> {
    let is_text = |event: Option<&Event>| matches!(event, Some(Event::Text(text)) if !text.is_empty());
    let mut out = vec![None; events.len()];
    if text_first {
        for (i, event) in events.iter().enumerate().skip(1) {
            if let Event::Key { pressed: true, modifiers, .. } = event
                && !(modifiers.ctrl || modifiers.command || modifiers.mac_cmd)
                && is_text(events.get(i - 1))
                && let Some(slot) = out.get_mut(i)
            {
                *slot = Some(i - 1);
            }
        }
        return out;
    }
    let mut text_ahead = None;
    for (i, event) in events.iter().enumerate().rev() {
        match event {
            Event::Key { pressed: true, .. } => {
                if let Some(slot) = out.get_mut(i) {
                    *slot = text_ahead.take();
                }
            }
            _ if is_text(Some(event)) => text_ahead = Some(i),
            _ => {}
        }
    }
    out
}

/// Whether a chord is one of the plain clipboard chords, which egui's text fields act on: Cmd+C, Cmd+X, Cmd+V,
/// Cmd+Insert, Shift+Delete and Shift+Insert.
fn is_plain_clipboard(key: Key, held: Mods) -> bool {
    match key {
        Key::C | Key::X | Key::V => held == Mods::CMD,
        Key::Insert => held == Mods::CMD || held == Mods::SHIFT,
        Key::Delete => held == Mods::SHIFT,
        _ => false,
    }
}

/// The press a clipboard event stands for, with the modifiers held. Off macOS egui-winit also sends Cut for
/// Shift+Delete and Paste for Shift+Insert.
fn clipboard_chord(event: &Event, held: Mods) -> (Key, Mods) {
    let with_cmd = Mods { cmd: true, ..held };
    let shift_only = held.shift && !held.cmd;
    match event {
        Event::Cut if shift_only => (Key::Delete, held),
        Event::Cut => (Key::X, with_cmd),
        Event::Paste(_) if shift_only => (Key::Insert, held),
        Event::Paste(_) => (Key::V, with_cmd),
        _ => (Key::C, with_cmd),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn left_alt_runs_off_macos_only() {
        assert!(alt_runs(Platform::Windows, true, false));
        assert!(!alt_runs(Platform::Windows, true, true), "AltGr types");
        assert!(!alt_runs(Platform::Windows, false, false));
        assert!(!alt_runs(Platform::Mac, true, false), "Option types");
    }
}
