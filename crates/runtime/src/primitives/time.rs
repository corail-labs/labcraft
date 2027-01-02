//! `time` (appendix A.2): the clock of the run, which the host keeps (cli.md 6.2).

use super::{Call, Host, Outcome, input, wrong};
use crate::fault::Fault;
use crate::value::Value;

/// `always` (spec 7.2): with an error on `err` it still reads the clock, and passes that error on.
pub fn now(call: &mut Call<'_>, host: &mut dyn Host) -> Result<Outcome, Fault> {
    let err = input(call, 0)?.clone();
    Ok(Outcome::Done(vec![Value::Timestamp(host.now()), err]))
}

/// From `since` to now, `always` as `now` is; beyond what an `i64` of nanoseconds holds, `LC8008`, with an error on `err` too.
pub fn elapsed(call: &mut Call<'_>, host: &mut dyn Host) -> Result<Outcome, Fault> {
    let Value::Timestamp(since) = *input(call, 0)? else { return Err(wrong("time.elapsed")) };
    let now = host.now();
    let elapsed = now
        .checked_sub(since)
        .ok_or_else(|| Fault::out_of_range("time.elapsed: the time since this timestamp is beyond what a duration holds (Q-25)"))?;
    Ok(Outcome::Done(vec![Value::Duration(elapsed), input(call, 1)?.clone()]))
}

/// The node sleeps on the clock of the run; a negative duration waits nothing, as in the proof of concept.
pub fn wait(call: &mut Call<'_>, _: &mut dyn Host) -> Result<Outcome, Fault> {
    let Value::Duration(ns) = *input(call, 0)? else { return Err(wrong("time.wait")) };
    Ok(Outcome::Wait(ns.max(0)))
}
