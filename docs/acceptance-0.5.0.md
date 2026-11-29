# 0.5.0 acceptance scenarios

*Last updated: 2026-11-29. Status: written, not yet played; release 0.5.0 is tagged when they pass.*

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
  | `host: string`, `port: u16 = 502`, `unit: u8 = 1`: the Modbus server | `registers: [u16]`: the two holding registers from 0 |
  | `supply: string`: the VISA name of the supply (`ASRL3::INSTR`) | `identity: string`: its answer to `*IDN?` |
  | `path: string = "results.txt"`: the file of results | `measured: f64`: its answer to `MEAS:VOLT?` |
  | | `err: error` |

  It calls `modbus_tcp.read_from(host, port, unit, first: 0, count: 2)` (the folder `examples/modbus_tcp` is a
  library of the project); opens the supply with `visa.open`, gives it the serial settings it expects with
  `visa.set_serial`, writes `SYST:REM`, asks `*IDN?` with `visa.query`, writes `VOLT 5` and `OUTP ON`, waits 500 ms
  *(proposed)* with `time.wait` so that the output settles, reads `MEAS:VOLT?` with `scpi.query_f64`, writes
  `OUTP OFF` and closes. The two devices are independent branches: neither waits for the other. Then it makes one line
  that holds the registers and the measure, appends it to `path` with `file.append_text`, whose `err` is the error of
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

## Scenario 5: when the hardware goes wrong

**Setup.** The bench of scenario 1; `first_bench`, or a short program that queries the supply in a loop.

**Expected.**

1. The server stopped: `net.connection_refused` or `io.timeout` on the wire of the Modbus branch
   (`net.host_not_found` when its machine is down or its name unknown), and the branch of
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
