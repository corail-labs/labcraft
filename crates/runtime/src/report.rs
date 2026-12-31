//! The report of a run (`labcraft-run/1`, `docs/commands.md`, 7), written from its [`RunEnd`] as JSON text. What the run
//! does not know is given: the id of the run, the `check` made before it and what became of its trace, each already JSON,
//! and the real time it took. `engine` (step 6) and the corpus of runs call it; neither the report nor the trace knows where
//! it is written (`docs/architecture.md`, 10.7).
//!
//! **A report is bounded** (commands.md 2): the parts that are never cut (the status, the run, the error, the fault, the
//! abort, the clock, the counts) are written first; the values of the outputs and of the panel then take what is left,
//! each within its own budget; the commands of the instruments and the logs take the rest, and give way first. So the text
//! never grows past its limit, however many outputs or commands a run has.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::Arc;

use labcraft_check::CheckedFile;
use labcraft_graph::Id;
use labcraft_ir::{Body, FunctionId, Program};
use labcraft_trace::number::millis_text;
use labcraft_trace::value::{CUT, TEXT_MAX, VALUE_BUDGET, quoted};
use labcraft_trace::{ValueWriter, WriteValue};
use labcraft_types::{Interner, Name, TyId};

use crate::convert::Env;
use crate::json::{Describe, Json, write_callers};
use crate::native::{ConsoleLines, HandleInfo, LogEntry};
use crate::run::{AbortBy, Applied, LoopAt, MadeAt, Native, PanelRead, Points, Progress, QueuesRead, Resource, RunEnd, SetBy, Status, WaitFor};
use crate::trace::status_text;
use crate::value::{Handle, Value};

#[cfg(test)]
mod tests;

/// The name and version of the schema.
pub const SCHEMA: &str = "labcraft-run/1";

/// Resources, and commands and opens with settings their device does not expect of each, shown in a report *(proposed)*: past
/// them, `truncated`.
pub const INSTRUMENTS_MAX: usize = 64;
pub const COMMANDS_MAX: usize = 1000;
/// Resources still open, and leaked, shown in a report *(proposed)*: past them, `truncated`.
pub const RESOURCES_MAX: usize = 1000;

/// The open queues and the waits shown in a report *(proposed)*: past them, `truncated` or `waits_more` (commands.md 7).
pub const CHANNELS_MAX: usize = 1000;
/// What the `callers` of all the resources of a report take at most *(proposed)*: past it, a list is cut as a value is
/// (commands.md 5), and `resources` says `truncated`. The resources are never cut otherwise.
pub const CALLERS_MAX: usize = 256 << 10;
/// The bound of a result (commands.md 2) *(proposed)*.
pub const RESULT_MAX: usize = 4 << 20;
/// The loops of a fault or of an abort shown in a report *(proposed)*: past them, `loops_more`.
pub const LOOPS_MAX: usize = 1000;

/// What a value takes at least in the report: the mark of a cut, and the brackets of a cut array.
const VALUE_MIN: usize = CUT.len() + 2;

/// Room kept for what closes the report and for `"truncated":true`.
const TAIL: usize = 64;

/// What a report needs besides the end of its run.
pub struct ReportOf<'a> {
    /// `r2`
    pub run: &'a str,
    pub program: &'a Program,
    pub names: &'a Interner,
    /// The files of the `Checked` the program was lowered from, which name where a node is.
    pub files: &'a [CheckedFile],
    /// The native libraries of the run, in the order it was given them.
    pub natives: &'a [Native<'a>],
    pub real_ms: u64,
    /// A run in real time: `mode` says `real_time`, and `clock` gives `real_ms` only (commands.md 7).
    pub real_time: bool,
    /// The `check` made before the run: `{"summary":…,"diagnostics":[…]}`, the fields of `labcraft-check/1`, its
    /// diagnostics already within their own bound. It gives way after the values, before the commands of instruments.
    pub check: &'a dyn Part,
    /// What became of the trace: `{"file":…,"events":41,"truncated":false}`, or the events of an inline trace, or none
    /// without one. It gives way first.
    pub trace: Option<&'a dyn Part>,
    /// The bytes the report may take: [`RESULT_MAX`], or less.
    pub limit: usize,
}

/// A part of a report that another crate writes, cut to fit what the report leaves it (commands.md 2): the `check`, whose
/// diagnostics give way after the values of the outputs, and the trace, whose inline events give way first.
pub trait Part {
    /// The part at its smallest, which is never cut: for a `check`, its summary.
    fn least(&self) -> String;
    /// The part within `bytes`, or [`Part::least`] when it is larger; whether something was left out.
    fn within(&self, bytes: usize) -> (String, bool);
}

/// A part that is never cut: a `check` with no diagnostics, the file of a trace.
pub struct Whole<'a>(pub &'a str);

impl Part for Whole<'_> {
    fn least(&self) -> String {
        self.0.to_owned()
    }

    fn within(&self, _: usize) -> (String, bool) {
        (self.0.to_owned(), false)
    }
}

/// The report of a run that ended. Its function is `functions[0]` of the program.
pub fn report(end: &RunEnd, of: &ReportOf<'_>) -> String {
    let env = Env { program: of.program, names: of.names };
    let Some(top) = of.program.functions.first() else { return refused(of.run, "", 0, of.real_time, &of.check.least()) };
    let handles = Ended(end.resources.iter().filter_map(|resource| Some((resource.handle, resource.info.clone()?))).collect());
    let json = Json { env, viewer: top.library, handles: &handles };

    // What is never cut: written first, apart, so that what is left for the rest is known.
    let mut fixed = String::with_capacity(512);
    if end.status == Status::Error {
        let err = top.outputs.iter().zip(&end.outputs).find(|(port, value)| of.names.resolve(port.name) == "err" && value.as_error().is_some());
        if let Some((_, error)) = err {
            fixed.push_str(",\"error\":");
            value_within(&mut fixed, &json.typed(error, TyId::ERROR), VALUE_BUDGET);
        }
    }
    if let Some(fault) = &end.fault {
        let _ = write!(fixed, ",\"fault\":{{\"code\":{},\"message\":{}", quoted(fault.fault.code.as_str()), quoted(&cut(&fault.fault.message)));
        place(&mut fixed, of, fault.function, fault.node, fault.origin);
        loops(&mut fixed, of, &fault.loops);
        if let Some(iteration) = fault.iteration {
            let _ = write!(fixed, ",\"iteration\":{iteration}");
        }
        fixed.push('}');
    }
    if let Some(abort) = &end.abort {
        let by = match abort.by {
            AbortBy::Request => "request",
            AbortBy::Timeout => "timeout",
            AbortBy::Interrupt => "interrupt",
        };
        let _ = write!(fixed, ",\"abort\":{{\"by\":{},\"at_ms\":{}", quoted(by), ms(abort.at));
        loops(&mut fixed, of, &abort.loops);
        fixed.push_str(",\"warning\":\"the instruments are in an unknown state\"}");
    }
    clock(&mut fixed, of.real_time, end.clock, of.real_ms);
    let mut truncated = false;
    let _ = write!(fixed, ",\"resources\":{{\"opened\":{},\"open\":", end.resources.len());
    let mut callers_room = CALLERS_MAX;
    let open = end.resources.iter().filter(|resource| resource.info.as_ref().is_some_and(|info| info.open));
    truncated |= resource_list(&mut fixed, of, open, &mut callers_room);
    fixed.push_str(",\"leaked\":");
    truncated |= resource_list(&mut fixed, of, end.resources.iter().filter(|resource| resource.leaked), &mut callers_room);
    if truncated {
        fixed.push_str(",\"truncated\":true");
    }
    fixed.push('}');
    queues(&mut fixed, end, of);
    events(&mut fixed, end, of);
    waits(&mut fixed, end, of);
    // The trace and the check at their smallest; each takes more once the values are written.
    let least_trace = of.trace.map(Part::least);
    let least_check = of.check.least();
    let closing_least = least_trace.as_ref().map_or(0, |trace| trace.len() + 9) + least_check.len() + 9;

    // Each output and each setting of the panel, without its value: never cut, so counted before any value is written.
    let shown_outputs: Vec<(String, TyId)> = top
        .outputs
        .iter()
        .map(|port| (format!("{{\"name\":{},\"type\":{},\"value\":", quoted(of.names.resolve(port.name)), quoted(&json.type_text(port.ty))), port.ty))
        .collect();
    let shown_panel: Vec<(String, String, TyId)> = end
        .panel
        .iter()
        .map(|applied| {
            let setting = &applied.setting;
            let element = top.elements.get(setting.element.0 as usize);
            let name = element.map_or("", |element| of.names.resolve(element.name));
            let ty = element.and_then(|element| element.ty).unwrap_or(TyId::ERROR);
            // A setting of `run.set_element` that the run never took has no time.
            let at = if setting.by == SetBy::RunSetElement && !applied.applied { "null".to_owned() } else { ms(setting.at) };
            let after = format!(",\"at_ms\":{at},\"by\":{},\"applied\":{}}}", quoted(set_by_text(setting.by)), applied.applied);
            (format!("{{\"element\":{}, \"value\":", quoted(name)).replace(", \"value", ",\"value"), after, ty)
        })
        .collect();
    let mut head_text = String::new();
    head(&mut head_text, status_text(end.status), of.run, &top.shown, of.real_time);
    // The outputs and the settings that fit, each without its value, which takes at least the mark of a cut: those past them
    // are counted in `outputs_more` and `panel_more` (64 bytes kept for the two).
    let mut room = of.limit.saturating_sub(head_text.len() + fixed.len() + closing_least + TAIL + 64);
    let mut fits = |cost: usize| {
        let fit = cost <= room;
        if fit {
            room -= cost;
        }
        fit
    };
    let outputs_shown = shown_outputs.iter().take_while(|(before, _)| fits(before.len() + VALUE_MIN + 2)).count();
    let panel_shown = shown_panel.iter().take_while(|(before, after, _)| fits(before.len() + after.len() + VALUE_MIN + 1)).count();
    // What the values, the commands and the logs may take, past what is never cut.
    let mut left = room;

    let mut out = head_text;
    out.push_str(",\"outputs\":[");
    for (index, ((before, ty), value)) in shown_outputs.iter().zip(&end.outputs).take(outputs_shown).enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push_str(before);
        let start = out.len();
        truncated |= value_within(&mut out, &json.typed(value, *ty), (left + VALUE_MIN).min(VALUE_BUDGET));
        left = left.saturating_sub((out.len() - start).saturating_sub(VALUE_MIN));
        out.push('}');
    }
    out.push(']');
    if outputs_shown < end.outputs.len() {
        let _ = write!(out, ",\"outputs_more\":{}", end.outputs.len() - outputs_shown);
        truncated = true;
    }
    out.push_str(&fixed);
    if !end.panel.is_empty() {
        out.push_str(",\"panel\":[");
        for (index, ((before, after, ty), applied)) in shown_panel.iter().zip(&end.panel).take(panel_shown).enumerate() {
            if index > 0 {
                out.push(',');
            }
            out.push_str(before);
            let start = out.len();
            truncated |= value_within(&mut out, &json.typed(&applied.setting.value, *ty), (left + VALUE_MIN).min(VALUE_BUDGET));
            left = left.saturating_sub((out.len() - start).saturating_sub(VALUE_MIN));
            out.push_str(after);
        }
        out.push(']');
        if panel_shown < end.panel.len() {
            let _ = write!(out, ",\"panel_more\":{}", end.panel.len() - panel_shown);
            truncated = true;
        }
    }
    truncated |= lost_errors(&mut out, end, of, json, &mut left);
    // The diagnostics give way after the values, before the commands of the instruments and the logs.
    let (check, cut_check) = of.check.within(least_check.len() + left);
    left = left.saturating_sub(check.len().saturating_sub(least_check.len()));
    truncated |= cut_check;
    truncated |= instruments(&mut out, end, &mut left);
    truncated |= logs(&mut out, end, of, json, &mut left);
    truncated |= console(&mut out, &end.console, &mut left);
    if let (Some(trace), Some(least)) = (of.trace, &least_trace) {
        let (text, cut_trace) = trace.within(least.len() + left);
        truncated |= cut_trace;
        out.push_str(",\"trace\":");
        out.push_str(&text);
    }
    out.push_str(",\"check\":");
    out.push_str(&check);
    if truncated {
        out.push_str(",\"truncated\":true");
    }
    out.push('}');
    out
}

/// The report of a run that nothing ran: the function is unknown, or `check`, an argument, a setting or the simulation file
/// was refused (commands.md 7). Its diagnostics are in `check`.
pub fn refused(run: &str, function: &str, real_ms: u64, real_time: bool, check: &str) -> String {
    let mut out = String::new();
    head(&mut out, "refused", run, function, real_time);
    out.push_str(",\"outputs\":[]");
    clock(&mut out, real_time, 0, real_ms);
    let _ = write!(out, ",\"resources\":{{\"opened\":0,\"open\":[],\"leaked\":[]}},\"check\":{check}}}");
    out
}

/// The report of a run that goes on (commands.md 4): its clock, the resources it opened so far, and where each loop is.
pub fn running(progress: &Progress, of: &ReportOf<'_>) -> String {
    let function = of.program.functions.first().map_or("", |function| &*function.shown);
    let mut out = String::new();
    head(&mut out, "running", of.run, function, of.real_time);
    out.push_str(",\"outputs\":[]");
    clock(&mut out, of.real_time, progress.clock, of.real_ms);
    let _ = write!(out, ",\"resources\":{{\"opened\":{},\"open\":[],\"leaked\":[]}}", progress.opened);
    loops(&mut out, of, &progress.loops);
    // The lines so far take what the check at its least leaves; the check takes the rest.
    let least_check = of.check.least();
    let mut room = of.limit.saturating_sub(out.len() + TAIL + least_check.len() + 9);
    let cut_console = console(&mut out, &progress.console, &mut room);
    let (check, cut) = of.check.within(of.limit.saturating_sub(out.len() + TAIL));
    out.push_str(",\"check\":");
    out.push_str(&check);
    if cut || cut_console {
        out.push_str(",\"truncated\":true");
    }
    out.push('}');
    out
}

/// One entry of `panel` (commands.md 7), its value within the bound of a value: what `run.set_element` returns, with its run.
pub fn panel_entry(of: &ReportOf<'_>, applied: &Applied) -> String {
    let Some(top) = of.program.functions.first() else { return "{}".to_owned() };
    let json = Json { env: Env { program: of.program, names: of.names }, viewer: top.library, handles: &crate::json::NoHandles };
    let setting = &applied.setting;
    let element = top.elements.get(setting.element.0 as usize);
    let name = element.map_or("", |element| of.names.resolve(element.name));
    let ty = element.and_then(|element| element.ty).unwrap_or(TyId::ERROR);
    let mut out = format!("{{\"run\":{},\"element\":{},\"value\":", quoted(of.run), quoted(name));
    value_within(&mut out, &json.typed(&setting.value, ty), VALUE_BUDGET);
    let at = if applied.applied { ms(setting.at) } else { "null".to_owned() };
    let _ = write!(out, ",\"at_ms\":{at},\"by\":{},\"applied\":{}}}", quoted(set_by_text(setting.by)), applied.applied);
    out
}

/// The answer of `run.panel` (commands.md 9.9) for what a read of the store gave: the elements in the order of their changes,
/// each value whole (decision of the owner, 2026-12-04), within `limit` bytes. When the next element does not fit, the answer
/// stops before it, says `"more": true`, and its `seq` is that of the last element it gives; the first element is always given,
/// cut to fit when it is larger than the answer can hold.
pub fn panel_answer(program: &Program, names: &Interner, run: &str, read: &PanelRead, limit: usize) -> String {
    let top = program.functions.first();
    let json = top.map(|top| Json { env: Env { program, names }, viewer: top.library, handles: &crate::json::NoHandles });
    let mut out = format!("{{\"run\":{},", quoted(run));
    let head = out.len();
    out.push_str("\"elements\":[");
    let mut seq = read.seq;
    let mut more = false;
    for (index, changed) in read.elements.iter().enumerate() {
        let mark = out.len();
        if index > 0 {
            out.push(',');
        }
        let declared = top.and_then(|top| top.elements.get(changed.element.0 as usize));
        let name = declared.map_or("", |declared| names.resolve(declared.name));
        let ty = declared.and_then(|declared| declared.ty).unwrap_or(TyId::ERROR);
        let _ = write!(out, "{{\"element\":{},\"frame\":{},", quoted(name), read.frame);
        // What is left for the values, the end of the element and of the answer kept.
        let room = limit.saturating_sub(out.len() + PANEL_TAIL).max(VALUE_MIN);
        let write = |out: &mut String, value: Option<&Value>, budget: usize| match (value, json) {
            (Some(value), Some(json)) => {
                let mut writer = ValueWriter::whole(out, budget);
                json.typed(value, ty).write_value(&mut writer);
                writer.finish().spent
            }
            _ => {
                out.push_str("null");
                false
            }
        };
        let mut spent = false;
        match &changed.points {
            Some(Points { added, from_start, kept }) => {
                // From the newest: when they do not all fit, the newest that fit are its whole history for the reader, who
                // draws the last points of a chart; the newest alone is cut when it is larger than the answer.
                let mut texts: Vec<String> = Vec::new();
                let mut used = 0usize;
                for point in added.iter().rev() {
                    let mut text = String::new();
                    let cut = write(&mut text, Some(point), room.saturating_sub(used));
                    if texts.is_empty() && cut {
                        texts.push(text);
                        spent = true;
                        break;
                    }
                    if cut || used + text.len() + 1 > room {
                        spent = true;
                        break;
                    }
                    used += text.len() + 1;
                    texts.push(text);
                }
                let (from_start, kept) = if spent { (true, texts.len()) } else { (*from_start, *kept) };
                out.push_str("\"points\":[");
                for (at, text) in texts.iter().rev().enumerate() {
                    if at > 0 {
                        out.push(',');
                    }
                    out.push_str(text);
                }
                let _ = write!(out, "],\"from_start\":{from_start},\"kept\":{kept},");
            }
            None => {
                out.push_str("\"value\":");
                let before = out.len();
                spent = write(&mut out, changed.value.as_ref(), room);
                let left = room.saturating_sub(out.len() - before);
                out.push(',');
                // The text of a `numeric` with its `format:`, which the window shows as it is (commands.md 6.4).
                let format = declared.and_then(|declared| declared.format.as_deref());
                if let (Some(format), Some(value), Some(top), false) = (format, changed.value.as_ref(), top, spent) {
                    let env = Env { program, names };
                    if let Some(text) = crate::text::formatted(env, top.library, value, ty, format, left) {
                        let _ = write!(out, "\"text\":{},", quoted(&text));
                    }
                }
            }
        }
        let at = changed.at.map_or_else(|| "null".to_owned(), ms);
        let by = changed.by.map_or_else(|| "null".to_owned(), |by| quoted(panel_by_text(by)));
        let _ = write!(out, "\"at_ms\":{at},\"by\":{by}}}");
        if index > 0 && (spent || out.len() + PANEL_TAIL > limit) {
            out.truncate(mark);
            more = true;
            break;
        }
        seq = changed.seq;
        if spent {
            more = index + 1 < read.elements.len();
            break;
        }
    }
    // A read that stopped early has more after what it gave, even when all of it fit.
    more |= read.more && !read.elements.is_empty();
    if !more {
        seq = read.seq;
    }
    out.push_str("]}");
    let fields = format!("\"seq\":{seq},\"ended\":{},\"more\":{more},", read.ended);
    out.insert_str(head, &fields);
    out
}

/// The starting value of an element of a panel, out of a run (ide.md 3).
#[derive(Clone, Debug, PartialEq)]
pub struct Starting {
    pub element: String,
    /// Its text in the JSON of commands.md 5; for a `chart`, an array of that one value, as its history.
    pub value: String,
    /// The text of a `numeric` with its `format:`, as `run.panel` gives it.
    pub text: Option<String>,
}

/// The starting values of the panel of `program.functions[0]`, as `labcraft_ir::lower_panel` gives it: of each element of
/// its `panel` section that has a type, the default its input gives, its `default:`, or the default of its type (spec 10),
/// each written within `limit` bytes; one that does not fit has none. An element parameter has none: it exists only live.
pub fn panel_start(program: &Program, names: &Interner, limit: usize) -> Vec<Starting> {
    let Some(top) = program.functions.first() else { return Vec::new() };
    let env = Env { program, names };
    let json = Json { env, viewer: top.library, handles: &crate::json::NoHandles };
    let mut starting = Vec::new();
    for element in top.elements.iter().filter(|element| element.kind.is_some()) {
        let (Some(ty), Some(default)) = (element.ty, element.default) else { continue };
        let Ok(value) = crate::convert::constant(env, default) else { continue };
        let mut out = String::new();
        let mut writer = ValueWriter::whole(&mut out, limit);
        json.typed(&value, ty).write_value(&mut writer);
        if writer.finish().cut {
            continue;
        }
        let text = element.format.as_deref().and_then(|format| crate::text::formatted(env, top.library, &value, ty, format, limit));
        // A `chart` shows its history, which holds its starting value alone until the run sets it (spec 10).
        let value = if element.history.is_some() { format!("[{out}]") } else { out };
        starting.push(Starting { element: names.resolve(element.name).to_owned(), value, text });
    }
    starting
}

/// What an answer of `run.panel` keeps for the end of an element and its own fields.
const PANEL_TAIL: usize = 256;

/// How an element was set, as `run.panel` says it: `program` for a `ui.set` (commands.md 9.9).
fn panel_by_text(by: SetBy) -> &'static str {
    match by {
        SetBy::Program => "program",
        other => set_by_text(other),
    }
}

fn set_by_text(by: SetBy) -> &'static str {
    match by {
        SetBy::Program => "ui.set",
        SetBy::Set => "set",
        SetBy::RunSetElement => "run.set_element",
    }
}

fn head(out: &mut String, status: &str, run: &str, function: &str, real_time: bool) {
    let _ = write!(
        out,
        "{{\"schema\":{},\"status\":{},\"run\":{},\"function\":{},\"mode\":{}",
        quoted(SCHEMA),
        quoted(status),
        quoted(run),
        quoted(function),
        quoted(if real_time { "real_time" } else { "deterministic" })
    );
}

/// `clock` (commands.md 7): `simulated_ms` in deterministic mode, `real_ms` always.
fn clock(out: &mut String, real_time: bool, clock: i64, real_ms: u64) {
    if real_time {
        let _ = write!(out, ",\"clock\":{{\"real_ms\":{real_ms}}}");
    } else {
        let _ = write!(out, ",\"clock\":{{\"simulated_ms\":{},\"real_ms\":{real_ms}}}", ms(clock));
    }
}

/// One value within `budget` bytes, at least [`VALUE_MIN`], so that a short value (`0`, `null`) is never replaced by the mark
/// of a cut; whether it was cut by the budget of the report rather than its own (commands.md 2).
fn value_within(out: &mut String, value: &dyn WriteValue, budget: usize) -> bool {
    let budget = budget.max(VALUE_MIN);
    let mut writer = ValueWriter::new(out, budget);
    value.write_value(&mut writer);
    writer.finish().spent && budget < VALUE_BUDGET
}

/// Nanoseconds on the clock of the run, in milliseconds, exact, as the trace writes them: `0.0`, `350.0`, `0.000001`.
fn ms(ns: i64) -> String {
    millis_text(u64::try_from(ns).unwrap_or(0))
}

/// A message, cut as a string is.
fn cut(text: &str) -> String {
    match text.char_indices().nth(TEXT_MAX) {
        Some((end, _)) => text.get(..end).unwrap_or_default().to_owned(),
        None => text.to_owned(),
    }
}

/// A text the library kept cut to its first 1,000 code points, with its whole length: cut as a string is (commands.md 5).
fn text(out: &mut String, kept: &str, length: u64) {
    if length as usize > TEXT_MAX || length > kept.chars().count() as u64 {
        let _ = write!(out, "{{\"$len\":{length},\"$head\":{}}}", quoted(kept));
    } else {
        out.push_str(&quoted(kept));
    }
}

/// `,"function":…,"node":…,"file":…,"span":…`: where a node is, after other keys.
fn place(out: &mut String, of: &ReportOf<'_>, function: FunctionId, node: Option<Name>, origin: Option<Id>) {
    out.push(',');
    place_fields(out, of, function, node, origin);
}

/// `"function":…,"node":…,"file":…,"span":…`: where a node is, as the first keys of an object.
fn place_fields(out: &mut String, of: &ReportOf<'_>, function: FunctionId, node: Option<Name>, origin: Option<Id>) {
    let declared = of.program.functions.get(function.0 as usize);
    let _ = write!(out, "\"function\":{}", quoted(&cut(declared.map_or("", |function| &function.shown))));
    match node {
        Some(node) => {
            let _ = write!(out, ",\"node\":{}", quoted(&cut(of.names.resolve(node))));
        }
        None => out.push_str(",\"node\":null"),
    }
    let file = declared.and_then(|function| of.files.get(function.file as usize));
    let _ = write!(out, ",\"file\":{}", quoted(file.map_or("", |file| &file.shown)));
    match file.zip(origin).and_then(|(file, origin)| file.source_map.span(origin)) {
        Some(span) => {
            let _ = write!(
                out,
                ",\"span\":{{\"start\":{{\"line\":{},\"column\":{}}},\"end\":{{\"line\":{},\"column\":{}}}}}",
                span.start.line, span.start.column, span.end.line, span.end.column
            );
        }
        None => out.push_str(",\"span\":null"),
    }
}

/// `,"loops":[…]`, at most [`LOOPS_MAX`], then `,"loops_more":N`: a fault deep in calls of nested loops can have many.
fn loops(out: &mut String, of: &ReportOf<'_>, loops: &[LoopAt]) {
    out.push_str(",\"loops\":[");
    for (index, at) in loops.iter().take(LOOPS_MAX).enumerate() {
        if index > 0 {
            out.push(',');
        }
        let function = of.program.functions.get(at.function.0 as usize).map_or("", |function| &function.shown);
        let _ = write!(
            out,
            "{{\"function\":{},\"node\":{},\"iteration\":{}}}",
            quoted(&cut(function)),
            quoted(&cut(of.names.resolve(at.node))),
            at.iteration
        );
    }
    out.push(']');
    if loops.len() > LOOPS_MAX {
        let _ = write!(out, ",\"loops_more\":{}", loops.len() - LOOPS_MAX);
    }
}

/// `,"queues":{…}` (spec 8.3): how many the run made, and those never closed, each with where it was made and how many
/// values it still held, at most [`CHANNELS_MAX`]. Absent when the run made none.
fn queues(out: &mut String, end: &RunEnd, of: &ReportOf<'_>) {
    if end.queues_made == 0 {
        return;
    }
    let _ = write!(out, ",\"queues\":{{\"made\":{},\"open\":[", end.queues_made);
    for (index, queue) in end.open_queues.iter().take(CHANNELS_MAX).enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push('{');
        place_fields(out, of, queue.made.function, queue.made.node, queue.made.origin);
        let _ = write!(out, ",\"items\":{}}}", queue.items);
    }
    out.push(']');
    if end.open_queues.len() > CHANNELS_MAX {
        out.push_str(",\"truncated\":true");
    }
    out.push('}');
}

/// The answer of `run.queues` (commands.md 6.4) for what a read of the store gave: how many queues the run made, and those open, each
/// named by where it was made, as `waits` of the report names one, with how many values it holds and how many it can.
pub fn queues_answer(program: &Program, names: &Interner, run: &str, ended: bool, read: &QueuesRead) -> String {
    let mut out = format!("{{\"run\":{},\"ended\":{ended},\"made\":{},\"open\":[", quoted(run), read.made);
    for (index, queue) in read.open.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        let function = program.functions.get(queue.made.function.0 as usize).map_or("", |function| &*function.shown);
        let node = queue.made.node.map_or_else(|| "null".to_owned(), |node| quoted(&cut(names.resolve(node))));
        let _ = write!(out, "{{\"function\":{},\"node\":{node},\"items\":{},\"capacity\":{}}}", quoted(&cut(function)), queue.items, queue.capacity);
    }
    out.push(']');
    if read.more > 0 {
        let _ = write!(out, ",\"open_more\":{}", read.more);
    }
    out.push('}');
    out
}

/// `,"events":[…]` (spec 6.5): each `events` that dropped events past the bound of its queue, with where it is, the number of its
/// frame and how many it dropped by source, at most [`CHANNELS_MAX`], then `events_more`. Absent when none dropped any.
fn events(out: &mut String, end: &RunEnd, of: &ReportOf<'_>) {
    if end.events.is_empty() {
        return;
    }
    out.push_str(",\"events\":[");
    for (index, at) in end.events.iter().take(CHANNELS_MAX).enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push('{');
        place_fields(out, of, at.function, Some(at.node), Some(at.origin));
        let _ = write!(out, ",\"frame\":{},\"dropped\":{{", at.frame);
        for (index, (source, count)) in at.dropped.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            let _ = write!(out, "{}:{count}", quoted(&cut(of.names.resolve(*source))));
        }
        out.push_str("}}");
    }
    out.push(']');
    if end.events.len() > CHANNELS_MAX {
        let _ = write!(out, ",\"events_more\":{}", end.events.len() - CHANNELS_MAX);
    }
}

/// `,"lost_errors":[…]` (spec 7.5): each error that came out of an `err` output wired nowhere, with the node that lost it, what it calls
/// when it has no name, the error itself and how many times that node lost it, within `left` bytes, then `lost_errors_more`; whether some
/// were left out. Absent when the run lost none.
fn lost_errors(out: &mut String, end: &RunEnd, of: &ReportOf<'_>, json: Json<'_>, left: &mut usize) -> bool {
    // `,"lost_errors":[` … `],"lost_errors_more":N`.
    const FRAME: usize = 64;
    if end.lost.errors.is_empty() && end.lost.more == 0 {
        return false;
    }
    if *left < FRAME {
        return true;
    }
    let room = *left - FRAME;
    let start = out.len();
    out.push_str(",\"lost_errors\":[");
    let mut kept = 0_usize;
    for at in &end.lost.errors {
        let mut entry = String::from(if kept > 0 { ",{" } else { "{" });
        place_fields(&mut entry, of, at.function, Some(at.node), Some(at.origin));
        if let Some(calls) = &at.calls {
            let _ = write!(entry, ",\"calls\":{}", quoted(&cut(calls)));
        }
        let _ = write!(entry, ",\"count\":{},\"error\":", at.count);
        let value_room = room.saturating_sub(out.len() - start + entry.len() + 1);
        if value_room < VALUE_MIN
            || value_within(&mut entry, &json.typed(&Value::Error(Some(Arc::clone(&at.error))), TyId::ERROR), value_room.min(VALUE_BUDGET))
        {
            break;
        }
        entry.push('}');
        out.push_str(&entry);
        kept += 1;
    }
    out.push(']');
    let left_out = end.lost.errors.iter().skip(kept).fold(end.lost.more, |total, at| total.saturating_add(at.count));
    if left_out > 0 {
        let _ = write!(out, ",\"lost_errors_more\":{left_out}");
    }
    *left = left.saturating_sub(out.len() - start);
    left_out > 0
}

/// `,"waits":[…]` (spec 8.3): on a deadlock (`LC8010`) or an abort, each task that waited, in the global order, with what it
/// waited for, at most [`CHANNELS_MAX`], then `waits_more`.
fn waits(out: &mut String, end: &RunEnd, of: &ReportOf<'_>) {
    let deadlock = end.fault.as_ref().is_some_and(|fault| fault.fault.code == crate::fault::FaultCode::Deadlock);
    if !deadlock && end.status != Status::Aborted {
        return;
    }
    let function = |id: FunctionId| cut(of.program.functions.get(id.0 as usize).map_or("", |function| &*function.shown));
    let node = |name: Option<Name>| name.map_or_else(|| "null".to_owned(), |name| quoted(&cut(of.names.resolve(name))));
    let made = |made: &MadeAt| format!("{{\"function\":{},\"node\":{}}}", quoted(&function(made.function)), node(made.node));
    out.push_str(",\"waits\":[");
    for (index, wait) in end.waits.iter().take(CHANNELS_MAX).enumerate() {
        if index > 0 {
            out.push(',');
        }
        let _ = write!(out, "{{\"function\":{},\"node\":{}", quoted(&function(wait.function)), node(wait.node));
        loops(out, of, &wait.loops);
        let what = match &wait.what {
            WaitFor::Queue { made: at, full } => format!("{{\"queue\":{},\"state\":{}}}", made(at), quoted(if *full { "full" } else { "empty" })),
            WaitFor::Notifier { made: at } => format!("{{\"notifier\":{}}}", made(at)),
            WaitFor::Lock { made: at } => format!("{{\"lock\":{}}}", made(at)),
            WaitFor::Timeout { ns } => format!("{{\"timeout_ms\":{}}}", ms(*ns)),
            WaitFor::Events { sources } => {
                let names: Vec<String> = sources.iter().map(|source| quoted(&cut(of.names.resolve(*source)))).collect();
                format!("{{\"events\":[{}]}}", names.join(","))
            }
        };
        let _ = write!(out, ",\"for\":{what}}}");
    }
    out.push(']');
    if end.waits.len() > CHANNELS_MAX {
        let _ = write!(out, ",\"waits_more\":{}", end.waits.len() - CHANNELS_MAX);
    }
}

/// At most [`RESOURCES_MAX`] resources, their `callers` within what is left of `room`; whether some were left out or cut.
fn resource_list<'r>(out: &mut String, of: &ReportOf<'_>, resources: impl Iterator<Item = &'r Resource>, room: &mut usize) -> bool {
    out.push('[');
    let mut cut = false;
    for (shown, resource) in resources.enumerate() {
        if shown == RESOURCES_MAX {
            cut = true;
            break;
        }
        if shown > 0 {
            out.push(',');
        }
        cut |= resource_entry(out, of, resource, room);
    }
    out.push(']');
    cut
}

/// A resource: its type (`visa.sim.instrument`), what it designates (`SIM::DMM0`), where it was opened, and the calls that
/// led there, written as those of the origin of an error (commands.md 7), within `room`, which they use up; whether they
/// were cut.
fn resource_entry(out: &mut String, of: &ReportOf<'_>, resource: &Resource, room: &mut usize) -> bool {
    let info = resource.info.as_ref();
    let library = of.natives.get(resource.handle.library as usize).map_or("", |native| native.native.name());
    let kind = info.map_or("", |info| info.kind);
    let _ =
        write!(out, "{{\"type\":{},\"resource\":{}", quoted(&format!("{library}.{kind}")), quoted(&cut(info.map_or("", |info| &info.designates))));
    place(out, of, resource.function, resource.node, resource.origin);
    out.push_str(",\"callers\":");
    let start = out.len();
    let mut writer = ValueWriter::new(out, (*room).min(VALUE_BUDGET));
    write_callers(&mut writer, &resource.callers, resource.callers_len);
    let written = writer.finish();
    *room = room.saturating_sub(out.len() - start);
    out.push('}');
    written.cut
}

/// The digits of the largest count a report writes, a `u64`.
const COUNT_DIGITS: usize = 20;
/// What closes the commands of an instrument at most, the instrument and the list of instruments: `],"truncated":true,"more":N}]`.
const COMMANDS_CLOSE: usize = "],\"truncated\":true,\"more\":".len() + COUNT_DIGITS + "}]".len();
/// What closes its settings at most, the instrument and the list: `],"truncated":true,"settings_more":N}]`.
const SETTINGS_CLOSE: usize = "],\"truncated\":true,\"settings_more\":".len() + COUNT_DIGITS + "}]".len();
/// What the commands of an instrument with settings keep besides for them: `,"settings_more":N`, which is all that is said
/// of its settings when the list of them does not fit.
const SETTINGS_TAIL: usize = ",\"settings_more\":".len() + COUNT_DIGITS;

/// The items of a bounded list of an instrument, after its `[`, at most `max` and while what is written since `start`, with
/// `close` bytes left for what closes it, stays within `room`; then its `]`. How many it leaves out, `more` included.
fn bounded<T>(
    out: &mut String,
    items: &[T],
    more: u64,
    max: usize,
    (start, room, close): (usize, usize, usize),
    write: impl Fn(&mut String, &T),
) -> u64 {
    let mut kept = 0_usize;
    for item in items.iter().take(max) {
        let mut entry = String::new();
        if kept > 0 {
            entry.push(',');
        }
        write(&mut entry, item);
        if out.len() - start + entry.len() + close > room {
            break;
        }
        out.push_str(&entry);
        kept += 1;
    }
    out.push(']');
    more.saturating_add((items.len() - kept) as u64)
}

/// The commands each instrument received, within `left` bytes, their brackets and names included; whether some were left
/// out. An instrument that does not fit is counted in `instruments_more`.
fn instruments(out: &mut String, end: &RunEnd, left: &mut usize) -> bool {
    // `,"instruments":[` … `],"instruments_more":N`.
    const FRAME: usize = 64;
    if end.instruments.is_empty() {
        return false;
    }
    if *left < FRAME {
        return true;
    }
    let room = *left - FRAME;
    let start = out.len();
    let mut truncated = false;
    let mut shown = 0_usize;
    out.push_str(",\"instruments\":[");
    for log in end.instruments.iter().take(INSTRUMENTS_MAX) {
        let mut head = String::new();
        if shown > 0 {
            head.push(',');
        }
        let _ = write!(head, "{{\"resource\":{},\"commands\":[", quoted(&cut(&log.resource)));
        let close = if log.settings.is_empty() && log.settings_more == 0 { COMMANDS_CLOSE } else { COMMANDS_CLOSE + SETTINGS_TAIL };
        if out.len() - start + head.len() + close > room {
            break;
        }
        out.push_str(&head);
        let more = bounded(out, &log.commands, log.more, COMMANDS_MAX, (start, room, close), |entry, command| {
            let _ = write!(entry, "{{\"t_ms\":{},\"sent\":", ms(command.at));
            match &command.sent {
                Some(sent) => text(entry, &sent.kept, sent.length),
                None => entry.push_str("null"),
            }
            entry.push_str(",\"answer\":");
            match &command.answer {
                Some(answer) => text(entry, &answer.kept, answer.length),
                None => entry.push_str("null"),
            }
            if command.sent.iter().chain(&command.answer).any(|logged| logged.hex) {
                entry.push_str(",\"hex\":true");
            }
            entry.push('}');
        });
        if more > 0 {
            let _ = write!(out, ",\"truncated\":true,\"more\":{more}");
            truncated = true;
        }
        if settings(out, log, start, room, more > 0) {
            truncated = true;
        }
        out.push('}');
        shown += 1;
    }
    out.push(']');
    if end.instruments.len() > shown {
        let _ = write!(out, ",\"instruments_more\":{}", end.instruments.len() - shown);
        truncated = true;
    }
    *left = left.saturating_sub(out.len() - start);
    truncated
}

/// `,"settings":[…]` of an instrument (decision of the owner, 2026-11-20): each open with settings its device does not
/// expect, at most [`COMMANDS_MAX`] and within what is left of `room` since `start`, then `"settings_more": N` and
/// `"truncated": true` when `said` has not said it already; whether some were left out. Absent when there are none.
fn settings(out: &mut String, log: &crate::native::InstrumentLog, start: usize, room: usize, said: bool) -> bool {
    if log.settings.is_empty() && log.settings_more == 0 {
        return false;
    }
    let head = ",\"settings\":[";
    let more = if out.len() - start + head.len() + SETTINGS_CLOSE > room {
        log.settings_more.saturating_add(log.settings.len() as u64)
    } else {
        out.push_str(head);
        bounded(out, &log.settings, log.settings_more, COMMANDS_MAX, (start, room, SETTINGS_CLOSE), |entry, open| {
            let _ = write!(entry, "{{\"t_ms\":{}", ms(open.at));
            for differ in &open.differ {
                let value = |setting: crate::native::Setting| match setting {
                    crate::native::Setting::Integer(number) => number.to_string(),
                    crate::native::Setting::Text(text) => quoted(text),
                };
                let _ = write!(entry, ",{}:{{\"expected\":{},\"opened\":{}}}", quoted(differ.name), value(differ.expected), value(differ.opened));
            }
            entry.push('}');
        })
    };
    // The room for it is kept: by the commands, `SETTINGS_TAIL`, when they said `truncated`; by the list, otherwise.
    let tail = format!("{},\"settings_more\":{more}", if said { "" } else { ",\"truncated\":true" });
    if more > 0 && out.len() - start + tail.len() + "}]".len() <= room {
        out.push_str(&tail);
    }
    more > 0
}

/// What the libraries kept of the values the run gave them, in the order of `t_ms`, then of the libraries, within `left`
/// bytes, their brackets included; whether some were left out.
fn logs(out: &mut String, end: &RunEnd, of: &ReportOf<'_>, json: Json<'_>, left: &mut usize) -> bool {
    // `,"logs":{"entries":[` … `],"truncated":true,"more":N}`.
    const FRAME: usize = 80;
    if end.logs.iter().all(|(_, logs)| logs.entries.is_empty() && logs.more == 0) {
        return false;
    }
    if *left < FRAME {
        return true;
    }
    let room = *left - FRAME;
    let mut entries: Vec<(usize, &str, &LogEntry)> = Vec::new();
    for (index, (library, logs)) in end.logs.iter().enumerate() {
        entries.extend(logs.entries.iter().map(|entry| (index, library.as_str(), entry)));
    }
    entries.sort_by_key(|(index, _, entry)| (entry.at, *index));
    let start = out.len();
    out.push_str(",\"logs\":{\"entries\":[");
    let mut kept = 0_usize;
    for (_, library, entry) in &entries {
        let mut text = String::new();
        if kept > 0 {
            text.push(',');
        }
        let ty = input_type(of, library, &entry.function, entry.input);
        let type_text = ty.map_or_else(String::new, |ty| json.type_text(ty));
        let _ = write!(
            text,
            "{{\"library\":{},\"function\":{},\"t_ms\":{},\"type\":{},\"value\":",
            quoted(library),
            quoted(&entry.function),
            ms(entry.at),
            quoted(&type_text)
        );
        // What the value may take: what is left, less this entry and the `}` that closes it.
        let value_room = room.saturating_sub(out.len() - start + text.len() + 1);
        if value_room < VALUE_MIN {
            break;
        }
        let mut value = String::new();
        let mut writer = ValueWriter::new(&mut value, value_room.min(VALUE_BUDGET));
        json.typed(&entry.value, ty.unwrap_or(TyId::ERROR)).write_value(&mut writer);
        let written = writer.finish();
        if written.spent && value_room < VALUE_BUDGET {
            break;
        }
        text.push_str(&value);
        text.push('}');
        out.push_str(&text);
        kept += 1;
    }
    let more: u64 = end.logs.iter().map(|(_, logs)| logs.more).fold((entries.len() - kept) as u64, u64::saturating_add);
    let _ = write!(out, "],\"truncated\":{}", more > 0);
    if more > 0 {
        let _ = write!(out, ",\"more\":{more}");
    }
    out.push('}');
    *left = left.saturating_sub(out.len() - start);
    more > 0
}

/// The lines of the console, within `left` bytes, their brackets included: `{"lines":[{"t_ms":12.5,"text":"T = 23.5"}],
/// "truncated":false}`, then `more` for the lines counted, not kept (commands.md 7); whether some were left out. A text is cut as a
/// string is (commands.md 5). Absent when the program wrote none.
fn console(out: &mut String, lines: &ConsoleLines, left: &mut usize) -> bool {
    // `,"console":{"lines":[` … `],"truncated":true,"more":N}`.
    const FRAME: usize = 80;
    if lines.is_empty() {
        return false;
    }
    if *left < FRAME {
        return true;
    }
    let room = *left - FRAME;
    let start = out.len();
    out.push_str(",\"console\":{\"lines\":[");
    let mut kept = 0_usize;
    for line in lines.lines.iter() {
        let mut entry = String::new();
        if kept > 0 {
            entry.push(',');
        }
        let _ = write!(entry, "{{\"t_ms\":{},\"text\":", ms(line.at));
        text(&mut entry, &line.text.kept, line.text.length);
        entry.push('}');
        if out.len() - start + entry.len() > room {
            break;
        }
        out.push_str(&entry);
        kept += 1;
    }
    let more = lines.more.saturating_add((lines.lines.len() - kept) as u64);
    let _ = write!(out, "],\"truncated\":{}", more > 0);
    if more > 0 {
        let _ = write!(out, ",\"more\":{more}");
    }
    out.push('}');
    *left = left.saturating_sub(out.len() - start);
    more > 0
}

/// The type of an input of an `extern rust` function of a library, by its place in the signature.
fn input_type(of: &ReportOf<'_>, library: &str, function: &str, input: usize) -> Option<TyId> {
    let native = of.natives.iter().find(|native| native.native.name() == library)?;
    let declared = of.program.functions.iter().find(|declared| match &declared.body {
        Body::Native { library: id, function: name, .. } => native.libraries.contains(id) && of.names.resolve(*name) == function,
        Body::Region(_) => false,
    })?;
    declared.inputs.get(input).map(|port| port.ty)
}

/// What each resource of a run that ended was, by its handle: what a handle of its outputs shows.
struct Ended(HashMap<Handle, HandleInfo>);

impl Describe for Ended {
    fn describe(&self, handle: Handle) -> Option<HandleInfo> {
        self.0.get(&handle).cloned()
    }
}
