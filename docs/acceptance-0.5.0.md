# 0.5.0 acceptance scenarios

*Last updated: 2026-12-03. Status: the scenarios pass for 0.5.0 (tag `v0.5.0`) on Windows; on Linux, in a virtual
machine (WSL 2) that reaches the serial adapter through USB/IP, the command line passes scenario 1 point 5, scenario 2
points 1 and 3 and scenario 5 point 4, the rest not played there. What got in the way is written under each scenario.*

Release 0.5.0, the first real bench ([roadmap](roadmap.md), "Releases"), is the slice of the theme M4 that reaches real
hardware: a program drawn in the IDE talks to a real device over TCP and to another over a serial port; the same
program runs on a `--sim` file without changing a line; an attached agent touches the hardware only after the human
has said yes. These scenarios say when that is true. Each gives its setup, what is expected, and how it is verified.
The contract is [io.md](io.md), with the pages of the libraries it names ([libs/net](../libs/net/README.md),
[libs/serial](../libs/serial/README.md), [libs/file](../libs/file/README.md),
[libs/console](../libs/console/README.md), [libs/visa](../libs/visa/README.md)) and, for the window,
[ide.md](ide.md) (4 and 8).

Values marked *proposed* are starting points, to adjust when the scenarios are played.

## Common conditions

- **The conditions of M0 and M1 hold** ([acceptance-m0.md](acceptance-m0.md), [acceptance-m1.md](acceptance-m1.md)):
  never a crash, deterministic runs by default, the file is the truth, and the expected values of a test are worked out
  by hand, by the documents or by another tool, never by the program under test.
- **The bench.** Two devices that LabCraft did not make:
  - over TCP, **a Modbus TCP server written independently of LabCraft** (pymodbus, for example), on another machine or
    in a virtual machine, holding known values in its holding registers. A real Modbus device may replace it; a server
    written for the tests of this repository (`modbus_server` of `labcraft-harness`) may not, since it was written from
    the same reading of the protocol as `examples/modbus_tcp`;
  - over a serial port, **a bench power supply that speaks SCPI over RS-232**, reached by `visa` with its `ASRL` name,
    its output without a load.
- **The program of the bench**, `first_bench`, does what the table says. It is drawn in scenario 1, and the file drawn
  becomes `examples/first_bench.lcf` in the pull request of the tag, with its simulation file
  `examples/first_bench.toml`: a device of `net` on `tcp:10.0.0.7:502` that answers the read of two holding registers
  from 0, and an instrument of `visa` named `ASRL3::INSTR`, which accepts `SYST:REM`, `OUTP ON` and `OUTP OFF`, sets
  `voltage` by `VOLT` and measures it by `MEAS:VOLT?`, with no noise. These names stay generic, as every example does;
  the bench of the trial uses a copy of the file with its own names (a host, `ASRL<n>::INSTR` on Windows,
  `ASRL/dev/ttyUSB0::INSTR` on Linux, io.md 2), one per system, and the program does not change.

  | Input | Output |
  |---|---|
  | `host: string = "10.0.0.7"`, `port: u16 = 502`, `unit: u8 = 1`: the Modbus server | `registers: [u16]`: the two holding registers from 0 |
  | `supply: string = "ASRL3::INSTR"`: the VISA name of the supply | `identity: string`: its answer to `*IDN?` |
  | `path: string = "results.txt"`: the file of results | `measured: f64`: its answer to `MEAS:VOLT?` |
  | | `err: error` |

  It calls `modbus_tcp.read_from(host, port, unit, first: 0, count: 2)` (the folder `examples/modbus_tcp` is a
  library of the project); opens the supply with `visa.open`, gives it the serial settings it expects with
  `visa.set_serial`, writes `SYST:REM`, asks `*IDN?` with `visa.query`, writes `VOLT 5` and `OUTP ON`, waits 500 ms
  *(proposed)* with `time.wait` so that the output settles, reads `MEAS:VOLT?` with `scpi.query_f64`, writes
  `OUTP OFF` and closes. The two devices are independent branches: neither waits for the other. Then it makes one line
  that holds the registers and the measure, appends it and an end of line to `path` with `file.append_text`, which
  writes the text as it is given and adds no end of line (libs/file), whose `err` is the error of
  both branches, so that the file gets a line only when both devices answered (spec 7.2), and writes it with
  `console.write_line`, which has no `err` and so writes it in any case (io.md 5).
- **By hand, on Windows and on Linux** *(proposed)*: the IDE and `labcraft-cli` of the release candidate, both built
  from the same commit. On Linux, a virtual machine that reaches the serial adapter through USB/IP is enough. macOS is
  not required for 0.5.0.
- **Automated** in the tests of the workspace, against simulated devices and servers on `127.0.0.1` (io.md 7,
  "Tests"), for what does not need the bench; what does is played by the owner before the tag, and what it gave is
  written under the scenario, as in acceptance-m1.md.

## Scenario 1: a bench drawn by hand

**Setup.** A new project, with `examples/modbus_tcp` copied into it as the folder `modbus_tcp`. The owner draws
`first_bench` from the table above alone, with the mouse and the keys, in the `Diagram` view, without opening the
`Text` view. The server and the supply are on, and reached by the machine.

**Expected.**

1. Every step goes through a gesture of notation 2.4 or a key of 2.6, as in scenario 1 of acceptance-m1.md; the file
   passes `labcraft-cli check` with no error.
2. Run from the `Run` panel with **Real hardware** (io.md 9), with the arguments of the bench: no question is asked
   (a run of the user reaches what it opens, io.md 4); `registers` are the values the server holds; `identity` is the
   identity of the supply; `measured` is within the accuracy that the supply's maker gives for 5 V; `err` is none.
3. The supply showed the change: remote mode, 5 V on its display while the output was on, the output off at the end.
4. `results.txt`, in the project, has one more line, and the tab `Console` of the panel `Run` shows the same line.
5. `labcraft-cli run --real-time` with the same arguments, from a terminal, gives the same `registers` and
   `identity`, `measured` within the same accuracy, `err` none, writes its line to
   stderr, and its report lists in `instruments` what was written to and read from both endpoints (io.md 6).

**Verified** by hand, by the owner, before the tag; the time it took and what got in the way are written under the
scenario and in the pull request of the tag.

**Checked on 2026-12-03** by the owner, on Windows 11, with the desktop app and `labcraft-cli` built from `b25cfa2`:
the server was pymodbus 3.6.9 in a virtual machine (WSL 2), its holding registers 0 to 9 set to
`[1, 2, 300, 4000, 65535, 0, 1234, 42, 32768, 7]`; the supply, a bench supply with an RS-232 port and a DTR/DSR
handshake, on a USB serial adapter, warmed up for more than an hour. The expected values were written before the runs,
from the configuration of the server, the answer of the supply to `*IDN?` read with another tool, and the accuracy its
maker gives for 5 V: 5 V ± 20 mV (programming and readback).

- **Point 1**: `first_bench` was drawn with the mouse and the keys in about 15 minutes, by the owner's estimate, and
  `check` passed with no error at the end. Two
  steps had no gesture that worked: a constant of a library set on an input (`serial.StopBits.Two`) did not bring its
  `use serial` line, so `check` gave `LC2001` (#474, fixed before the tag by #485: the constant brings its `use` line);
  and the fields of the template of `string.format` had no terminal until wired, so they could not be wired by hand
  (#475, fixed before the tag by #486: each field has its terminal). The second was done that day through
  `labcraft-cli exec wire.connect`; after #485 and #486, the owner drew both again with the mouse alone, in a build
  with both. `examples/first_bench.lcf` is the drawing, with that redrawing and the generic names of the common
  conditions; it runs in CI on its simulation file, and was not run again on the bench. Also in the way:
  **Real hardware** is the last entry of the list of the `Run` panel, below the simulation files of the shipped
  libraries.
- **Points 2 and 3**: from the `Run` panel, **Real hardware**: `[1, 2]`, the identity of the supply, `5.0073` V, `err`
  none, in 1.45 s; the supply showed remote mode, 5 V while the output was on, and the output off at the end.
- **Point 4**: the line appended to `results.txt` was checked after the run of point 5, and the tab `Console` showed it
  in the runs of scenario 3, from the same window; not both after one run from the `Run` panel.
- **Point 5**: `labcraft-cli run --json --real-time`: `[1, 2]`, the identity, 5.006897 V, `err` none, exit 0, in
  1.14 s; the line on stderr; `instruments` lists the serial endpoint (`SYST:REM`, `*IDN?` and its answer, `VOLT 5`,
  `OUTP ON`, `MEAS:VOLT?` and `+5.00689700E+00`, `OUTP OFF`) and the TCP endpoint (the request
  `000100000006010300000002` and its answer); two resources opened, none left open.
- **On Linux** (WSL 2, Ubuntu 22.04, the same adapter through USB/IP, `/dev/ttyUSB0`): point 5 first failed, `*IDN?`
  never answered (#473): with `serial.Flow.DtrDsr`, DSR stays high for 8 to 12 ms after a command is written out, then
  the supply lowers it while it works, and the next command went out in that gap. With #479 (a guard of 30 ms before reading DSR, outside Windows), point 5 passed, and
  `*IDN?` with `DtrDsr` 5 times out of 5. The IDE under WSLg was not tried.

## Scenario 2: the same program on the simulator

**Setup.** `first_bench` as drawn in scenario 1, not changed; the copy of `examples/first_bench.toml` that names the
devices of the bench (common conditions).

**Expected.**

1. `labcraft-cli run --sim first_bench.toml` with the arguments of scenario 1, in the default deterministic mode,
   gives `registers` and `measured` as the file describes them, `identity` as its `idn`, `err` none; two runs give the
   same report, except `clock.real_ms`, which the report always carries (commands.md 7).
2. With the devices of the bench on and reached, a run under `--sim` touches neither: the server sees no connection,
   the supply stays in local mode. A simulation file that does not describe the supply gives
   `visa.resource_not_found`, never the supply (io.md 3).
3. Without `--sim`, in deterministic mode, the first open of a real endpoint gives `io.needs_real_time`, code 0, whose
   message says to run with `--real-time`; nothing is sent to either device.
4. The same holds from the IDE: the simulation file chosen in the `Run` panel, then **Real hardware**, on the same
   file, which the project keeps unchanged between the two runs.

**Verified.** Points 1 and 3, in CI, with `examples/first_bench.toml` and its generic names: a test of
`labcraft-cli run` that copies `examples/` into a temporary folder and runs there, since `file` writes real files
under `--sim` too (io.md 5) and must not write into the repository; its expected values are worked out by hand from
the simulation file and the documents, and the test checks the line appended to `path`. Not a case of
`tests/acceptance/runs/`, whose runs use the repository as the project and also run in WASM, where `file` gives
`io.unsupported`. Points 2 and 4, by hand, on the bench of scenario 1.

**Checked on 2026-12-03** on the bench of scenario 1, with the builds of scenario 1. Point 1: `[230, 25]`, `SIM,PSU,0,1.0`,
5.0, `err` none, 500 ms simulated, and two runs gave the same report but for `clock.real_ms`; on Linux too. Point 2:
the log of the server shows no connection for a run under `--sim`, and the supply stayed in local mode. Point 3:
`io.needs_real_time`, code 0, whose message says to run with `--real-time`, the TCP endpoint among its `others`; no
`instruments`, no line in `results.txt`; on Linux too. Point 4: in the IDE, `first_bench.toml` chosen in the `Run`
panel gave the values of the simulation, the supply in local mode; then **Real hardware** on the same file gave
`[1, 2]` and 5.0070 V, and the server saw that one connection. In CI, the test is `apps/labcraft-cli/tests/first_bench.rs`;
a simulation file without the supply giving `visa.resource_not_found` is a test of `apps/labcraft-cli/tests/visa_tcp.rs`.

## Scenario 3: the agent asks first

**Setup.** The IDE open on the project of scenario 1; an agent attached (ide.md 8), under the policy **All**. The agent
runs `first_bench` with the arguments of the bench, in real time and without `--sim` (`run_start`).

**Expected.**

1. The run waits, and the window asks, over whatever the user is doing, once per endpoint: one question for
   `tcp:HOST:PORT` and one for the serial endpoint of the supply, each naming the client, the project and the endpoint;
   the policy All does not skip them (io.md 4).
2. **Refuse** on both: `err` is `io.not_allowed`, code 0, whose message names the endpoint and the question of the
   window; nothing was sent to either device (the report's `instruments` has no exchange on them, the server saw no
   connection, the supply stays in local mode); the file of results gets no line, since its `err` holds the refusal;
   the console still shows the line, as `console.write_line` has no `err`.
3. **For this run** on both: the run gives what scenario 1 gave. The next run of the agent asks again.
4. **Until the window closes**: the next runs of the agent do not ask; disconnecting the agent, or changing its
   policy, forgets the answer, and its next run asks again.
5. Escape is Refuse. With no answer in 60 s *(proposed)*, the question is refused, and the run asks nothing more: its
   other questions are refused at once (io.md 4).
6. With **For this run** on both and `path` outside the project, the window also asks for the folder of `path`, and
   Refuse gives `io.not_allowed` with no file written (io.md 5).
7. Headless (`labcraft-cli mcp`, no window): with no `--allow-hardware`, `io.not_allowed` and no question; with
   `--allow-hardware` for the TCP endpoint alone, the registers are read and the supply gives `io.not_allowed`; with both,
   the run gives what scenario 1 gave.

**Verified.** In CI, as commands and their results, in the tests of `mcp`, `engine` and the window, against a TCP
server on `127.0.0.1` that the test starts: the questions, the answers and how long they hold, Escape and the 60 s,
`io.not_allowed` and the folder of `path`, and `--allow-hardware` for TCP. The CI has no serial port (io.md 7,
"Tests"), so what reaches the supply is by hand, before the tag: points 1 to 4, 6 and 7 with an agent attached to the
desktop app on the bench of scenario 1; the transcript of the agent goes with the pull request of the tag.

**Checked on 2026-12-03** on the bench of scenario 1, with a test agent attached to the desktop app over MCP, under the
policy All, the owner answering in the window. Points 1 and 2: one question per endpoint, each naming the client, the
project and the endpoint; Refuse on both gave `io.not_allowed`, code 0, "the run has no right to reach … it was not
allowed in the window", the other endpoint in its `others`; the server saw nothing, `results.txt` got no line, the
tab `Console` showed it, the supply stayed in local mode. Point 3: **For this run** gave what scenario 1 gave, and the
next run asked again. Point 4: after **Until the window closes**, the next run asked nothing; after a new connection of
the agent, and after its policy changed, it asked again. Point 5: Escape gave `io.not_allowed`; with no answer, both
endpoints gave `io.not_allowed` after 63.5 s (60 s and the question of the connection), the second at once; the message
is that of a Refuse and does not say that no answer came. Point 6: `path` outside the project, Refuse on its folder:
the values of scenario 1, `err` `io.not_allowed` naming the file, nothing written. Point 7: headless, without
`--allow-hardware`, `io.not_allowed` on both, whose message names the flag to give; with the TCP endpoint alone,
`[1, 2]`, the supply `io.not_allowed`, no line; with both, what scenario 1 gave and one line.

## Scenario 4: Modbus TCP against a server LabCraft did not write

**Setup.** The server of the bench, its holding registers 0 to 9 set to known values, the other addresses absent.

**Expected.**

1. `modbus_tcp.read_from` with `first: 0`, `count: 10` gives the ten values, in order.
2. A read that reaches an address the server does not hold gives `modbus_tcp.exception` with the exception code of the
   Modbus specification for an illegal data address (2).
3. A `unit` that the server does not serve gives what the server answers for it: an exception it sends, or
   `io.timeout` if it sends nothing; the report shows the frames written and read.

**Verified** by hand, before the tag; the expected values come from the configuration of the server and the Modbus
specification, not from a run. The example is tested in CI against a simulated server (io.md 10).

**Checked on 2026-11-30** on Windows 11, with `labcraft-cli` built from `d01a9eb`, against the server of scenario 1.
Point 1: the ten values, in order, from the request `…0103 0000 000a`. Point 2: `first: 5`, `count: 6` gave
`modbus_tcp.exception`, code 2, from the answer `83 02`. Point 3: `unit: 2` gave `io.timeout` after 2 s, the request
in `instruments`: that server drops a request for a unit it does not serve, without an answer (its log says so), which
the scenario allows.

## Scenario 5: when the hardware goes wrong

**Setup.** The bench of scenario 1; `first_bench`, or a short program that queries the supply in a loop.

**Expected.**

1. The server stopped: `net.connection_refused` or `io.timeout` on the wire of the Modbus branch
   (`net.host_not_found` when its name is unknown; a machine that is down, reached by its address, gives
   `io.timeout`), and the branch of
   the supply still runs to its end (io.md 7, "A real call never stops the other branches").
2. The cable of the supply pulled during a run: the call that waits ends with `io.timeout` or `io.closed`, an error on
   a wire, never a crash and never a run that hangs.
3. A run aborted while a call to the supply waits ends as any abort (spec 8.2): the port is closed, and the next run
   opens it again with no `serial.port_busy`.
4. A port name that names no port gives `visa.resource_not_found` (through `visa`) or `serial.port_not_found`
   (through `serial`), never a crash.

**Verified** by hand, before the tag. In CI, the same categories against simulated devices and their faults (io.md 6:
`refused`, `close_ms` and `hang_ms` for `net`, `hang_ms` for `serial`); `io.closed` on a serial port, which no
simulated fault gives, by hand only.

**Checked on 2026-11-30**, without the supply, with `labcraft-cli` built from `d01a9eb`, **and on 2026-12-03**, with
the builds of scenario 1, on the bench of scenario 1; for points 2 and 3, a short
program that sends `MEAS:VOLT?` to the supply 150 times, every 200 ms.

- **Point 1**: the server stopped, the Modbus branch gave `io.timeout`, "no connection within 2 s", and the branch of
  the supply ran to its end, the values right, no line written. On Windows a refused connection takes about 2.1 s to
  fail, as the system tries again after the reset, so with the timeout of 2 s of `net.connect` it is `io.timeout`; with
  `timeout: 5 s`, `net.connection_refused`, code 10061 (`libs/net/README.md` says so since #443). An unknown name
  (`no-such-host.invalid`) gave `net.host_not_found` in 37 ms; an address that no machine holds, `io.timeout` in 2 s.
- **Point 2**: the RS-232 cable pulled: `io.timeout` on the `MEAS:VOLT?` left without an answer, the run ended at
  15.3 s, exit 1, nothing left open. The USB adapter pulled: `io.closed`, "the session is closed", with `io.closed`
  code 22, "the port went away", in its `others`, from `visa.read` through `visa.query` and `scpi.query_f64`; nothing
  left open.
- **Point 3**: `--timeout 2s` with no pause between the queries: aborted at 2000 ms while a `MEAS:VOLT?` waited, exit
  3, the warning that the instruments are in an unknown state, nothing left open; the next run opened the port at
  once, with no `serial.port_busy`.
- **Point 4**: `ASRL99::INSTR` gave `visa.resource_not_found` with `serial.port_not_found` in its `others`, and
  `serial.open("COM99")` `serial.port_not_found`; on Linux, `ASRL99::INSTR`, `ASRL/dev/ttyUSB9::INSTR` and
  `serial.open("/dev/ttyUSB9")` gave the same categories. No crash.

A device left in a bad state stays so: after a session that lost an answer, the supply sent it with the next one. A
program that takes over such a device empties its input first (`settle`) or sends `*CLS`.

## Not covered by these scenarios

UDP, the browser (which gives `io.unsupported` for a transport it lacks), macOS, the lines of a serial port, the mixed
bench and what io.md 11 leaves for later. `file` and `console` beyond what scenario 1 writes, `net` and `serial` on
their own, and the questions of the window for each kind of path have their own tests, as ordinary tests of their
crates.

## Summary

| Scenario | In CI | By hand, before the tag |
|---|---|---|
| 1. A bench drawn by hand | | The owner draws `first_bench` and runs it on the bench |
| 2. The same program on `--sim` | A test of `run` in a copy of `examples/`, with and without `--sim` | Nothing reaches the bench under `--sim`; the IDE |
| 3. The agent asks first | Headless and attached, as commands, against `127.0.0.1` | An agent attached, on the supply too |
| 4. Modbus TCP, independent server | The example against a simulated server | Registers, exception 2, a unit not served |
| 5. Hardware that goes wrong | The categories against simulated faults | Server stopped, cable pulled, abort, wrong name |
