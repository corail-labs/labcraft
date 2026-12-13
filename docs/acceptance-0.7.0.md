# 0.7.0 acceptance scenarios: several loops

*Last updated: 2026-12-07. Status: written before the code of 0.7.0 (step 0 of [architecture.md](architecture.md),
14.6); nothing here passes yet.*

Release 0.7.0, several loops ([roadmap](roadmap.md), "Releases"), is the communication part of the theme M2:
acquisition, HMI and log in loops that talk to each other. These scenarios say when that is true; `ref<T>` and its
access structure, request and reply, the library of actors and the generics stay in the theme. Each scenario gives its
setup, what is expected, and how it is verified. The contract is in the spec (sections 6.2, 6.3, 6.5, 8, 8.1, 8.3, 14
and appendix A.5), [cli.md](cli.md) (5 and 6.4), [commands.md](commands.md) (7, 8 and 9.10),
[visual-notation.md](visual-notation.md) (4.1 and 5.3) and [architecture.md](architecture.md) (14).

Values marked *proposed* are starting points, to adjust when the scenarios are automated.

## Common conditions

- **The conditions of M0, M1 and 0.6.0 hold** ([acceptance-m0.md](acceptance-m0.md),
  [acceptance-m1.md](acceptance-m1.md), [acceptance-0.6.0.md](acceptance-0.6.0.md)): never a crash, deterministic runs
  by default, expected values worked out by hand or by another tool, every edit a command of `engine`, the file is the
  truth.
- **The example.** `examples/soak_bench/` holds the soak test of `examples/soak/` written as three loops in one
  function: the **HMI** waits on the panel with an `events` structure (spec 6.5); the **acquisition** holds the
  session of the supply, reads the set point and the stop from two notifiers, measures and enqueues each measure; the
  **log** dequeues each measure and appends it to a file with `file.append_text`. After the acquisition loop, `queue.close` (an `always`)
  and `OUTP OFF`. The simulation file of the supply of 0.6.0 goes with it.
- **Automated** in the tests of the workspace and the `fuzz` workflow, except what a person plays and what only a real
  instrument gives: scenario 2 and the look of scenario 9, done by hand before the tag.
- **WASM** (D-22): the runtime, with queues, notifiers and `events`, passes its tests in a `wasm32-unknown-unknown`
  build; nothing in them depends on a thread.

## Scenario 1: Stop ends the three loops, and nothing is lost

**Setup.** `labcraft-cli run examples/soak_bench --sim supply.toml --set stop=true@12.1s` (a run case of
`tests/acceptance/runs/`); and the same run from the operator window of 0.6.0, Stop pressed by hand.

**Expected.**

1. The HMI loop ends on the `stop` arm; the acquisition sees `quit` at the end of its iteration and ends; the queue is
   closed after it; the log empties the queue, receives `queue.closed` and ends. The run ends `ok`, not `aborted`.
2. The log file holds exactly one line per measure enqueued, in order: its count of lines equals the output `count`.
3. `OUTP OFF` reaches the supply after the last measure (the log of the simulated supply shows it).
4. When the run ends, nothing waits: the report lists no queue left open (`queues`, commands.md 7).
5. The same run with another `--schedule-seed` gives the same file and the same outputs (spec 8, the statement of determinism).

**Verified** in CI by the run case, its `expected.json` worked out by the oracle agent from the documents alone; and
by hand, by the owner, in the operator window before the tag.

## Scenario 2: the same test on a real supply

**Setup.** As scenario 1, on the Keysight E3645A of 0.5.0, chosen by the `Real hardware` entry of the `Run` panel.

**Expected.** Points 1 to 4 of scenario 1 hold on the real supply. A change of the voltage control during the run is
applied by the acquisition at its next iteration, without polling in the HMI loop (it waits on `events`).

**Verified** by hand, by the owner, before the tag.

## Scenario 3: a failure ends everything too

**Setup.** As scenario 1, with a simulation file whose supply stops answering `MEAS:CURR?` at 5 s (`faults.hang`), and
no Stop.

**Expected.** The acquisition ends on `io.timeout` and sends `quit`; the HMI wakes on its `quit` arm (a notifier as the
source of an arm) and ends; the log empties the queue and ends. The run ends with the error of the acquisition on its
`err`, merged as spec 7.4 says; `OUTP OFF` is sent all the same. Nothing waits at the end.

**Verified** in CI by a run case.

## Scenario 4: events

**Setup.** Run cases driving the HMI loop of the example, and small functions of their own, with `--set` at given
times.

**Expected.**

1. A change of `voltage` by `--set` (or `run.set_element`) wakes the `voltage(x)` arm once, with the value set.
2. A `ui.set` of the program, on any element, wakes no arm.
3. A `latched` or `released` button gives one event per press; a `held` button two, the press and the release; a
   `switch` one per change.
4. With no event, the `timeout` arm runs after its duration on the simulated clock; without a `timeout` arm, the
   structure waits until an event, Stop or Abort.
5. Events that arrive while the loop is busy wait in order; past the bound of the structure (*proposed*: 64), the
   oldest is dropped, and the report counts it.
6. A second `events` in one loop is refused by `check` (`LC4009`), and so is an arm on an indicator (`LC4011`).

**Verified** in CI by run cases and type-error cases, worked out by the oracle agent.

## Scenario 5: queues and notifiers

**Expected.**

1. `queue.enqueue` on a full queue waits, then fails with `queue.timeout` after its timeout; `queue.dequeue` on an empty
   queue the same.
2. After `queue.close`, every element already in the queue is still dequeued, in order; then `dequeue` fails with
   `queue.closed`; `enqueue` fails with `queue.closed` at once.
3. Two loops that dequeue the same queue receive each element once, in the order of the lock rule (2026-11-29).
4. A queue whose handle is the default value fails with `core.invalid_queue`; a capacity below 1 with
   `queue.invalid_capacity`.
5. `notifier.latest` gives the last value sent, or `initial:` before any; each `notifier.wait` node receives a value it
   has not seen, once, and waits for the next otherwise.
6. Sharing the handle of a queue between two loops gives no `LC4102`; `queue.new` without a type that anything gives
   is `LC3019`.

**Verified** in CI by run cases and type-error cases.

## Scenario 6: a `for` that stops early

**Expected.** `for x in values … until cond` ends after the iteration where `cond` is true; `collect` keeps that
iteration; carries and `last` are those of that iteration; without `until`, nothing changes. `until` in a
`for parallel` is refused by `check` (`LC4004`). The warning of the carry trap (#14, `LC4107`) is given in a `for` as in
a `loop`.

**Verified** in CI by run cases and type-error cases.

## Scenario 7: a deadlock is named, and the promise of `atomic` holds

**Expected.**

1. A wait on a queue, a notifier or an `events` inside a function marked `atomic`, or in a function it calls, is an
   error of `check` (`LC4010`, spec 8.1).
2. A queue read without a timeout that no `queue.close` reaches gives a warning of `check` (`LC4108`).
3. A run in simulation where every task waits and none is ready or asleep ends with the fault `LC8010`, which names
   each loop and what it waits on (`waits` of the report); the same program in real time ends only by `--timeout` or
   Abort, and the report of the abort names the waits.

**Verified** in CI by type-error cases and run cases.

## Scenario 8: a run replays

**Setup.** The run of scenario 1 with `Record values` on.

**Expected.** The trace holds every event with its time and the arm that handled it. Replaying the trace on the
simulation (`labcraft-cli run --replay`, `replay` of `run.start`; cli.md 6.4) gives the same outputs, the same file and
the same order of arms. (On a real bench, the same trace replays
on the simulation: the events that the operator made are the input of the replay.)

**Verified** in CI on the simulation; by hand once on the real supply, with the trace of scenario 2.

## Scenario 9: the three loops are drawn and edited

**Setup.** `examples/soak_bench/` open in the IDE.

**Expected.**

1. The diagram shows the three loops; the queue as a double wire, the notifiers as dashed wires, in the colour of
   channels (a setting); the `events` structure with its mark and one tab per arm, like a `match`; the `until` terminal
   of a `for` like that of a `loop`.
2. Every construct can be made by gestures and by commands, step by step, each written incomplete with holes `?` where
   the text cannot omit a place (commands.md 9.1): `queue.new` and `notifier.new` from the `Palette` (their libraries)
   with their type from a list (`node.set_types`); `Surround with ▸ events`; `structure.add_arm` on an `events`; the
   `until` of a `for` (`structure.add_until`).
3. The text and the diagram stay in step after each gesture (the canonical form of spec 5.2).

**Verified** in CI by headless command tests and the snapshots of the diagram (reference images validated by eye
once); by hand, the gestures, by the owner before the tag.

## Not covered by these scenarios

`ref<T>` and its access structure (Q-19), request and reply (`reply<T>`), the library of actors (after 0.8.0, with the
generics), templates of patterns, other variants of queues (lossy), user events other than a notifier, the SRQ of
instruments and the events of a connection ([io.md](io.md) 7), probes and the depth of a queue in the debugger (M5),
parallelism marked in the text (#11), a `csv` library (a contributor issue).

## Summary

| Scenario | In CI | By hand, before the tag |
|---|---|---|
| 1 Stop ends the three loops | run case | operator window |
| 2 on a real supply | — | E3645A |
| 3 a failure ends everything | run case | — |
| 4 events | run and type-error cases | — |
| 5 queues and notifiers | run and type-error cases | — |
| 6 `for … until` | run and type-error cases | — |
| 7 deadlock, `atomic` | type-error and run cases | — |
| 8 replay | simulation | real supply, once |
| 9 drawing and editing | commands, snapshots | gestures, look |
