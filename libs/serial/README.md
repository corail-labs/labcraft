# `serial`: serial ports

*Status: built for release 0.5.0 (M4, [docs/io.md](../../docs/io.md)): its declarations are in this folder, and its native
bodies in the crate `labcraft-serial` (`src/`). Values marked (proposed) are starting points.*

`serial` talks to a device on a serial port in raw bytes: an Arduino or an ESP32 board, a USB-serial adapter, an
instrument with a protocol of its own. Its functions are native (`extern rust`, spec 4.1), over the crate `serial2`
(`BSD-2-Clause OR Apache-2.0`, taken under Apache-2.0; tried on 2026-11-19, io.md 11). Endpoints, consent,
simulation and what a run reaches are in [docs/io.md](../../docs/io.md).

## Functions

```text
fn serial.list(err: error = none) -> (ports: [string], err: error)
fn serial.open(port: string, baud: u32 = 9600, data_bits: u8 = 8,
               parity: serial.Parity = serial.Parity.None,
               stop_bits: serial.StopBits = serial.StopBits.One,
               flow: serial.Flow = serial.Flow.None,
               dtr: bool = true, rts: bool = true,
               timeout: duration = 2 s, settle: duration = 0 s,
               err: error = none) -> (port: serial.port, err: error)
fn serial.configure(port: serial.port, baud: u32 = 9600, data_bits: u8 = 8,
                    parity: serial.Parity = serial.Parity.None,
                    stop_bits: serial.StopBits = serial.StopBits.One,
                    flow: serial.Flow = serial.Flow.None,
                    dtr: bool = true, rts: bool = true,
                    err: error = none) -> (port: serial.port, err: error)
fn serial.write(port: serial.port, data: bytes,
                err: error = none) -> (port: serial.port, err: error)
fn serial.write_line(port: serial.port, text: string, terminator: string = "\n",
                     err: error = none) -> (port: serial.port, err: error)
fn serial.read(port: serial.port, count: i32,
               err: error = none) -> (data: bytes, port: serial.port, err: error)
fn serial.read_until(port: serial.port, terminator: bytes, max: i32 = 65536,
                     err: error = none) -> (data: bytes, port: serial.port, err: error)
fn serial.read_line(port: serial.port, terminator: string = "\n", max: i32 = 65536,
                    err: error = none) -> (text: string, port: serial.port, err: error)
fn serial.read_available(port: serial.port, max: i32 = 65536,
                         err: error = none) -> (data: bytes, port: serial.port, err: error)
fn serial.close(port: serial.port, err: error = none) -> (err: error)   // always (spec 7.2)
```

```text
type serial.Parity = enum { None, Odd, Even }
type serial.StopBits = enum { One, Two }
type serial.Flow = enum { None, Software, Hardware, DtrDsr }     // XON/XOFF; RTS/CTS; DTR/DSR
```

`serial.port` is an opaque type and a resource (`resources = ["port"]`, spec 8.1); `close` is `always`. The writes and
the reads are those of `net`, with the same rules ([libs/net](../net/README.md), "Writing" and "Reading"), on a port
instead of a connection.

- **`list`** gives the ports the system has, sorted in code point order, each once: `COM3` on Windows, a path elsewhere.
  On macOS, only the `/dev/cu.*` ports, the ones to open, not their `/dev/tty.*` twins. The list may hold ports with
  nothing behind them, virtual ones among them: the system does not say which. It gives no USB information (VID, PID),
  which `serial2` does not read (io.md 11). Listing reaches no device, and needs no consent. Without `--sim` it gives the
  ports of the system, in deterministic mode too (decision of the owner, 2026-11-20); under `--sim`, the ports of the
  devices of the section `serial` of the file, never the system's, nor those of `visa` instruments (io.md 6). On a host without serial ports (the browser) it gives `io.unsupported`, with
  `--sim` too, as `open` does; so does a system that cannot list its ports, code 0.
- **`open`** opens the port, endpoint `serial:PORT` (io.md 2), with its settings; `data_bits` is 5 to 8, `baud` above 0,
  any rate the system takes. The port keeps `timeout` for each of its reads and writes. It fails with
  `serial.port_not_found`, `serial.port_busy` (open elsewhere, or already open in this run), `io.invalid_argument` (a
  setting out of range, or one the system refuses, such as 5 data bits with two stop bits on Windows), `io.timeout`, or
  the errors of io.md 3 and 4. The message of `serial.port_not_found` helps with the name: for a `COM` name on a system
  that has no `COM` ports, it says to name the port by its path (`/dev/ttyS2`, or `ASRL/dev/ttyS2::INSTR` through
  `visa`); under `--sim`, for the port of a `visa` instrument of the file, it comes after the timeout of the open, as for a
  port the file does not describe (io.md 3), and says to open it with `visa.open`.
- **`flow`**: `None`; `Software`, XON/XOFF; `Hardware`, RTS/CTS: the port holds RTS up while it can receive, and sends
  only while CTS is up; `DtrDsr` (0.5.0, #467), the same with DTR and DSR, the handshake of many instruments (an Agilent
  E3645A power supply, which lowers its DTR while it handles a command). On Windows the system does both handshakes. Linux
  and macOS have none on DTR/DSR, so `serial` does it: DTR stays up, and each write waits for DSR to be up before it
  sends, within the timeout of the port, else `io.timeout`; after it, the write waits until its bytes are out. A device
  may lower DSR some milliseconds after a command is in, not at once: an Agilent E3645A at 9600 baud keeps it up 8 to
  12 ms after the bytes are out (measured on Linux under WSL, through USB/IP), and loses a command sent in that time.
  So a write that comes less than a **guard window of 30 ms** after the bytes of the previous write were out looks at
  DSR until those 30 ms are over; if DSR falls during them, the write waits for it to rise again, within the timeout of
  the port, as above (decision of the owner, 2026-12-03, #473). The guard ends with the timeout: a DSR that stays up
  never makes a write fail. A write that comes later pays nothing more: it only waits for DSR to be up. The wait is
  for each write, not for each byte, which is enough for commands shorter than the buffer of the device; a port whose
  system does not read DSR (a pseudo-terminal) refuses `DtrDsr` with `io.invalid_argument`.
- **`dtr` and `rts`** (0.5.0, decision of the owner, 2026-12-02, #290): the state of the DTR and RTS lines, up by default
  on every system, as most terminals leave them, and as a device with a handshake needs them. A line that the flow
  control drives (`rts` with `Hardware`, `dtr` with `DtrDsr`) belongs to the handshake: `false` there is
  `io.invalid_argument`. On Windows a line set `false` stays down from the open. On Linux and macOS the system raises
  both lines as it opens the port, before they can be set, so `false` lowers them right after: a short pulse remains.
- **`settle`**: many boards (an Arduino, an ESP32) reset when the DTR line of their port rises, and what they print as
  they start is not an answer. `open` then waits `settle`, and empties the input, before it gives the port. On the
  clock of the run, so a simulated board waits too. With `dtr` up, the default, an Arduino Uno resets at the open: on
  Linux (WSL 2, 2026-11-29) its banner came 1.80 s after the open, and `settle` 2 s was the first to get its answer 3
  times out of 3; on Windows (2026-12-02) it came 1.60 s after the open, `settle` 0 s and 1 s read it instead of the
  answer, and `settle` 2 s got the answer 3 times out of 3. With `dtr: false` on Windows, it does not reset (`settle` 0 s,
  an answer in 17 to 19 ms, 2026-11-21, and 12 ms on 2026-12-02); on Linux the pulse of the open resets it
  anyway.
- **`configure`** (0.5.0, decision of the owner, 2026-11-26) gives an open port other settings, in the ranges of
  `open`, without closing it: the bytes that wait in its input stay there. Its `dtr` and `rts` set the lines as `open`
  does, up by default: a board reset by DTR resets when `configure` raises a line that was down, and not when the line
  stays up. It fails as `open` does for a setting out of range, and with `io.closed` on a port closed or never opened.
  Outside Windows, the system gives the new settings once the bytes written have gone out: with `flow` `Hardware` and a
  device that holds CTS low, the call does not end. `visa.set_serial` is written over it
  ([libs/visa](../visa/README.md)).

## What `serial` guarantees

- **Each call is atomic on its port** (io.md 7), as `net` is on its connection.
- **A port is open once in a run**: a second `open` of the same port, while the first is open, is `serial.port_busy`.
  Between two programs, it is up to the system: Windows refuses a second open; Linux and macOS may let two programs
  open one port, and `serial2` asks them for no exclusive open (the trial of 2026-11-19); asking for one (`TIOCEXCL`)
  would take `unsafe` or another crate, and is not in 0.5.0.
- **After an abort or a fault**, the ports the run still holds are closed (spec 8.2).
- **A board unplugged** while open gives `io.closed` to the next call on its port.

## Simulation

The section `serial` of a simulation file holds an array `device`, each one an endpoint `serial:…` and its exchanges,
with the settings it expects if any, in the format of [io.md 6](../../docs/io.md). Its codes:

| Code | Severity | When |
|---|---|---|
| `serial:S001` | error | A key that the format does not have; fix: the nearest key |
| `serial:S002` | error | A value of the wrong TOML type |
| `serial:S003` | error | A device without `endpoint`, or one that is not `serial:PORT` (io.md 2) |
| `serial:S004` | error | An endpoint defined again, at the second one (`serial:com3` is `serial:COM3`) |
| `serial:S005` | error | A time below 0 or above one day; a setting out of the range of `open` (`parity = "mark"`) |
| `serial:S006` | error | A request or a response given in both forms or, for a request, in neither; an empty request; hexadecimal that is not pairs of digits; more than 65,536 bytes *(proposed)* |
| `serial:S007` | error | A request that equals another request of the same device, or is the start of one (io.md 6) |
| `serial:S008` | error | More than 256 devices, or 10,000 exchanges in one device *(proposed)* |

`parity` is `"none"`, `"odd"` or `"even"`, `stop_bits` 1 or 2, `flow` `"none"`, `"software"`, `"hardware"` or
`"dtr_dsr"`. A simulated device has no lines: it takes any `dtr` and `rts`, and a file does not name them. A device
has one fault, `hang_ms` (decision of the owner, 2026-11-20): `refused` and `close_ms` are `net`'s, and `serial:S001`
here. An open with settings the device does not expect gets no response from it, and the report says so in the field
`settings` of its endpoint in `instruments` ([commands.md](../../docs/commands.md) 7). A device judges the settings the
port has when each write is made: after a `configure` to those it expects, it answers the writes that follow. A
`configure` to settings it does not expect is said in `settings` as such an open is (0.5.0).

An endpoint is described by one library of the file: a `serial.device` and a `visa` instrument on the same port
(`serial:COM3` and `ASRL3::INSTR`) refuse the run with `LC8112` ([io.md](../../docs/io.md) 6).
