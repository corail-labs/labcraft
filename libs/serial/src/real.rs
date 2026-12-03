//! Real serial ports, over the crate `serial2` (`docs/io.md`, sections 7 and 11). Each function here blocks, and runs in the
//! `Blocking` work of its call, away from the thread of the diagram. A port is a real stream of `runtime::stream`, behind a
//! mutex that its work owns while it runs; the runtime releases a port only once no call of the run is in progress
//! (`docs/architecture.md`, 10.6), so a release never waits for that mutex long.

use std::io::ErrorKind;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use labcraft_runtime::io::{CLOSED, INVALID_ARGUMENT, TIMEOUT, UNSUPPORTED};
use labcraft_runtime::stream::real::{Buffered, Stop, Wire, code, locked};
use labcraft_runtime::stream::{Failure, Need, Taken};
use serial2::{CharSize, FlowControl, SerialPort};

use labcraft_runtime::io::endpoint::{com_number, serial_port};

use crate::endpoint::{PORT_BUSY, PORT_NOT_FOUND};
use crate::settings::{Flow, Parity, Settings, StopBits};

/// What a read that only takes what the system holds already waits for it: the shortest timeout `serial2` takes on Windows.
const AT_ONCE: Duration = Duration::from_millis(1);

/// The category of an error of the open (`libs/serial/README.md`, `open`), from its kind alone, so that it is the same on
/// every system: a port that does not exist is not found; one open elsewhere, which Windows says as access denied, or that
/// the system will not give (no right to it on Linux), is busy; a setting the system refuses is an invalid argument, and so
/// is the `Other` of `serial2`, which it gives only for settings (outside Windows, when the system set something else than
/// asked, which it reads back); a timeout is `io.timeout`; any other error, such as a name that is no port (a file that is
/// not a terminal), is not found.
pub(crate) fn open_category(kind: ErrorKind) -> &'static str {
    match kind {
        ErrorKind::NotFound => PORT_NOT_FOUND,
        ErrorKind::PermissionDenied | ErrorKind::ResourceBusy => PORT_BUSY,
        ErrorKind::InvalidInput | ErrorKind::InvalidData | ErrorKind::Unsupported | ErrorKind::Other => INVALID_ARGUMENT,
        ErrorKind::TimedOut | ErrorKind::WouldBlock => TIMEOUT,
        _ => PORT_NOT_FOUND,
    }
}

fn open_error(error: &std::io::Error, endpoint: &str) -> Failure {
    // Outside Windows, a refused right is seldom another program: say what usually grants it, so that "busy" does not
    // send the user looking for one.
    let hint = if !cfg!(windows) && error.kind() == ErrorKind::PermissionDenied {
        " (the system refuses this user the port: on Linux, the group that owns it, often `dialout`, grants it)"
    } else {
        ""
    };
    let refused = if error.kind() == ErrorKind::Other { "the system refuses these settings: " } else { "" };
    Failure { category: open_category(error.kind()), code: code(error), message: format!("{endpoint}: {refused}{error}{hint}") }
}

/// The ports the system has (`libs/serial/README.md`, `list`): their names, as an endpoint writes them (`COM3`), sorted in
/// code point order, each once; on macOS only the `/dev/cu.*` ones. A name that is not UTF-8 cannot be opened by a text,
/// and is left out. A system that cannot list them gives `io.unsupported`, code 0 as io.md 7 says, its error in the message.
pub(crate) fn list() -> Result<Vec<String>, Failure> {
    let found =
        SerialPort::available_ports().map_err(|error| Failure::new(UNSUPPORTED, format!("this system does not list its serial ports: {error}")))?;
    let mut ports: Vec<String> = found
        .iter()
        .filter_map(|path| path.to_str())
        .filter(|name| !cfg!(target_os = "macos") || name.starts_with("/dev/cu."))
        .filter_map(serial_port)
        .collect();
    ports.sort();
    ports.dedup();
    Ok(ports)
}

/// A port as a stream reads it, with the timeouts it was given last, in whole milliseconds as `serial2` gives them to the
/// system: each is given again only when it changes; the settings it was given last, for its lines and its writes; and,
/// for `DtrDsr` outside Windows, when the bytes of its last write were out, from which the next write keeps [`GUARD`].
pub(crate) struct Wired {
    port: SerialPort,
    read_ms: Option<u128>,
    write_ms: Option<u128>,
    settings: Settings,
    drained_at: Option<Instant>,
}

/// The longest pause between two looks at DSR while it is down ([`wait_for_dsr`]).
const DSR_PAUSE: Duration = Duration::from_millis(16);

/// `DtrDsr` outside Windows (README, `flow`; decision of the owner, 2026-12-03, #473): how long after the bytes of a write
/// are out the device may still lower DSR for them. An Agilent E3645A at 9600 baud keeps it up 8 to 12 ms after the drain
/// (Linux under WSL, through USB/IP), then lowers it while it handles the command.
pub(crate) const GUARD: Duration = Duration::from_millis(30);

/// What the `DtrDsr` handshake outside Windows needs of a port: its DSR line, and a clock to wait on. A real port reads the
/// line and the clock of the system; a test scripts both.
pub(crate) trait Handshake {
    /// Whether DSR is up.
    fn dsr(&self) -> std::io::Result<bool>;
    /// The time now.
    fn now(&self) -> Instant;
    /// Waits `pause`.
    fn sleep(&self, pause: Duration);
}

impl Handshake for SerialPort {
    fn dsr(&self) -> std::io::Result<bool> {
        self.read_dsr()
    }

    #[expect(clippy::disallowed_methods, reason = "never built for WASM, where the clock traps: a real port needs the real clock")]
    fn now(&self) -> Instant {
        Instant::now()
    }

    fn sleep(&self, pause: Duration) {
        std::thread::sleep(pause);
    }
}

/// `DtrDsr` outside Windows, before a write (README, `flow`): waits up to `wait` for the device to be ready, so that a
/// device that lowers its DTR while it is busy gets nothing until it is ready; `TimedOut` when DSR stays down, which the
/// write counts against its timeout as any other; else what is left of `wait`, for the write itself.
///
/// `drained_at` is when the bytes of the previous write were out. Until [`GUARD`] after it, DSR is looked at each
/// millisecond, even while it is up, since the device may not have lowered it yet; the guard ends with `wait`, so a DSR
/// that stays up never makes the write fail. Once DSR is down, it is looked at again after 1 ms, then after twice as long
/// each time up to [`DSR_PAUSE`]: a device busy for a few milliseconds is not kept waiting, and one that stays down costs
/// some sixty looks a second. A write that comes after the guard only waits for DSR to be up, as the first one. That the
/// system reads DSR on this port was checked when the flow control was set ([`set_lines`]), so an error here is the port
/// going away.
pub(crate) fn wait_for_dsr(lines: &impl Handshake, wait: Duration, drained_at: Option<Instant>) -> std::io::Result<Duration> {
    let since = lines.now();
    let left = |now: Instant| wait.saturating_sub(now.saturating_duration_since(since)).max(AT_ONCE);
    let guard_end = drained_at.and_then(|at| at.checked_add(GUARD)).unwrap_or(since);
    let guard_end = since.checked_add(wait).map_or(guard_end, |end_of_wait| guard_end.min(end_of_wait));
    while lines.dsr()? {
        let now = lines.now();
        if now >= guard_end {
            return Ok(left(now));
        }
        lines.sleep(AT_ONCE.min(guard_end.saturating_duration_since(now)));
    }
    let mut pause = AT_ONCE;
    loop {
        if lines.now().saturating_duration_since(since) >= wait {
            return Err(std::io::Error::new(ErrorKind::TimedOut, "DSR stayed down"));
        }
        lines.sleep(pause);
        pause = (pause * 2).min(DSR_PAUSE);
        if lines.dsr()? {
            return Ok(left(lines.now()));
        }
    }
}

impl Wired {
    fn new(port: SerialPort, settings: Settings) -> Self {
        Wired { port, read_ms: None, write_ms: None, settings, drained_at: None }
    }

    /// `DtrDsr` outside Windows, after a write: the system takes the bytes before they go out, so the next write would look
    /// at DSR before the device had them. Waits until they are out (`tcdrain`, which ends: no flow control of the system
    /// holds them), and notes when, for the guard of the next write ([`wait_for_dsr`]); but not after a part of a write
    /// (`whole` false), whose rest follows and which the device has not started to handle: the guard of the write before
    /// it still holds.
    fn drained(&mut self, whole: bool) -> std::io::Result<()> {
        self.port.flush()?;
        if whole {
            self.drained_at = Some(self.port.now());
        }
        Ok(())
    }
}

impl Wire for Wired {
    fn read_within(&mut self, buffer: &mut [u8], wait: Duration) -> std::io::Result<usize> {
        let wait = wait.max(AT_ONCE);
        if self.read_ms != Some(wait.as_millis()) && self.port.set_read_timeout(wait).is_ok() {
            self.read_ms = Some(wait.as_millis());
        }
        self.port.read(buffer)
    }

    fn read_now(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        self.read_within(buffer, AT_ONCE)
    }

    fn write_within(&mut self, data: &[u8], wait: Duration) -> std::io::Result<usize> {
        let mut wait = wait.max(AT_ONCE);
        if !cfg!(windows) && self.settings.flow == Flow::DtrDsr {
            wait = wait_for_dsr(&self.port, wait, self.drained_at)?;
        }
        if self.write_ms != Some(wait.as_millis()) && self.port.set_write_timeout(wait).is_ok() {
            self.write_ms = Some(wait.as_millis());
        }
        let written = self.port.write(data)?;
        if !cfg!(windows) && self.settings.flow == Flow::DtrDsr {
            self.drained(written == data.len())?;
        }
        Ok(written)
    }

    /// `serial2` returns from a read as soon as it has one byte, and gives all the system holds when it holds some
    /// (`ReadIntervalTimeout` and `ReadTotalTimeoutMultiplier` at `MAXDWORD` on Windows; `poll`, then one `read`, elsewhere):
    /// a read shorter than the buffer took what was there, and a board that prints without end no longer keeps the drain.
    fn ends_drain(&self, read: usize, offered: usize) -> bool {
        read < offered
    }
}

/// The port of a `Blocking` work.
pub(crate) type Shared = Arc<Mutex<Buffered<Wired>>>;

/// A real port.
pub(crate) struct Port {
    state: Shared,
    broken: Arc<AtomicBool>,
}

/// Gives `port` these settings, each in the call `serial2` has for it.
fn apply(settings: Settings, port: &mut serial2::Settings) -> std::io::Result<()> {
    port.set_baud_rate(settings.baud)?;
    port.set_char_size(match settings.data_bits {
        5 => CharSize::Bits5,
        6 => CharSize::Bits6,
        7 => CharSize::Bits7,
        _ => CharSize::Bits8,
    });
    port.set_stop_bits(match settings.stop_bits {
        StopBits::One => serial2::StopBits::One,
        StopBits::Two => serial2::StopBits::Two,
    });
    port.set_parity(match settings.parity {
        Parity::None => serial2::Parity::None,
        Parity::Odd => serial2::Parity::Odd,
        Parity::Even => serial2::Parity::Even,
    });
    port.set_flow_control(match settings.flow {
        Flow::None | Flow::DtrDsr => FlowControl::None,
        Flow::Software => FlowControl::XonXoff,
        Flow::Hardware => FlowControl::RtsCts,
    });
    #[cfg(windows)]
    windows_lines(settings, port);
    Ok(())
}

/// The lines and the handshakes on Windows, in the DCB that the open and each `configure` give the system (README, `flow`,
/// `dtr` and `rts`). `serial2` holds DTR and RTS down for every flow control, and gives RTS/CTS `RTS_CONTROL_TOGGLE`; here a
/// line is up or down as asked, or driven by its handshake: `HANDSHAKE` on DTR with output flow on DSR for `DtrDsr`, on RTS
/// with output flow on CTS for `Hardware`. The bits are those of the DCB of Win32: `fOutxCtsFlow` bit 2, `fOutxDsrFlow` bit
/// 3, `fDtrControl` bits 4 and 5, `fRtsControl` bits 12 and 13; a control is 0 down, 1 up, 2 handshake.
#[cfg(windows)]
fn windows_lines(settings: Settings, port: &mut serial2::Settings) {
    let dcb = port.as_raw_dbc_mut();
    dcb._bitfield = dcb_lines(dcb._bitfield, settings);
}

/// The bits of a DCB with the lines and handshakes of `settings` ([`windows_lines`]), the others kept.
#[cfg(any(windows, test))]
pub(crate) fn dcb_lines(bits: u32, settings: Settings) -> u32 {
    const OUTX_CTS: u32 = 1 << 2;
    const OUTX_DSR: u32 = 1 << 3;
    const DTR_AT: u32 = 4;
    const RTS_AT: u32 = 12;
    const HANDSHAKE: u32 = 2;
    let up = |line: bool| u32::from(line);
    let (dtr, dsr) = if settings.flow == Flow::DtrDsr { (HANDSHAKE, OUTX_DSR) } else { (up(settings.dtr), 0) };
    let (rts, cts) = if settings.flow == Flow::Hardware { (HANDSHAKE, OUTX_CTS) } else { (up(settings.rts), 0) };
    let kept = bits & !(OUTX_CTS | OUTX_DSR | 0b11 << DTR_AT | 0b11 << RTS_AT);
    kept | cts | dsr | dtr << DTR_AT | rts << RTS_AT
}

/// The lines outside Windows, where the settings do not hold them (README, `dtr` and `rts`): the system raises both as it
/// opens the port, and leaves them as they are when the settings change. So each line is set only when it is to differ from
/// what it is in `now` (both up after an open), and `now` follows each line as it is set, so that a call that fails halfway
/// leaves `now` saying what the port has; a port whose lines never change asks nothing of the system. A line that a
/// handshake drives is `true` here (`serial_lines_refused` of the runtime): raising it is what the handshake starts from.
/// `DtrDsr` needs DSR read before each write: a port whose system does not read it (a pseudo-terminal) is refused here, as a
/// setting the system does not take, rather than at its first write as a port gone. On Windows the DCB does it all
/// ([`windows_lines`]).
fn set_lines(port: &SerialPort, settings: Settings, now: &mut Settings) -> std::io::Result<()> {
    if cfg!(windows) {
        *now = settings;
        return Ok(());
    }
    let (dtr, rts) = lines_to_set(settings, *now);
    now.flow = settings.flow;
    if settings.flow == Flow::DtrDsr {
        port.read_dsr()
            .map_err(|error| std::io::Error::new(ErrorKind::Unsupported, format!("the system does not read DSR on this port: {error}")))?;
    }
    if let Some(dtr) = dtr {
        port.set_dtr(dtr)?;
        now.dtr = dtr;
    }
    if let Some(rts) = rts {
        port.set_rts(rts)?;
        now.rts = rts;
    }
    Ok(())
}

/// Which lines [`set_lines`] sets, outside Windows, to go from `now` to `settings`: DTR and RTS, each when it is to change.
/// RTS also when the flow control leaves `Hardware`, under which the system moves RTS itself (it lowers it to hold the input
/// back), so that the line is what `rts` says and not what the handshake left.
pub(crate) fn lines_to_set(settings: Settings, now: Settings) -> (Option<bool>, Option<bool>) {
    let left_hardware = now.flow == Flow::Hardware && settings.flow != Flow::Hardware;
    let dtr = (settings.dtr != now.dtr).then_some(settings.dtr);
    let rts = (settings.rts != now.rts || left_hardware).then_some(settings.rts);
    (dtr, rts)
}

/// What an open does: a raw port, then its settings.
fn for_open(settings: Settings) -> impl FnOnce(serial2::Settings) -> std::io::Result<serial2::Settings> {
    move |mut port: serial2::Settings| {
        port.set_raw();
        apply(settings, &mut port)?;
        Ok(port)
    }
}

impl Port {
    /// Opens the port `name` (`COM3`, `/dev/ttyUSB0`) with its settings. A `COM` name names no port outside Windows (io.md 2),
    /// and is not found without asking the system, which would read it as a file of the current folder.
    pub(crate) fn open(name: &str, settings: Settings, timeout: Duration, endpoint: &str) -> Result<Port, Failure> {
        if !cfg!(windows) && com_number(name).is_some() {
            return Err(Failure::new(PORT_NOT_FOUND, format!("{endpoint}: a `COM` name names no port on this system")));
        }
        let port = SerialPort::open(name, for_open(settings)).map_err(|error| open_error(&error, endpoint))?;
        let mut now = Settings { dtr: true, rts: true, ..settings };
        set_lines(&port, settings, &mut now).map_err(|error| open_error(&error, endpoint))?;
        let broken = Arc::new(AtomicBool::new(false));
        let state = Buffered::new(Wired::new(port, now), endpoint.to_owned(), timeout, Arc::clone(&broken));
        Ok(Port { state: Arc::new(Mutex::new(state)), broken })
    }

    pub(crate) fn handle(&self) -> Shared {
        Arc::clone(&self.state)
    }

    pub(crate) fn broken(&self) -> bool {
        self.broken.load(Ordering::Relaxed)
    }
}

/// Empties the input (`settle`): what the system holds, and what waits in the port.
pub(crate) fn discard(shared: &Shared) {
    let mut state = locked(shared);
    let _ = state.wire.port.discard_input_buffer();
    state.forget();
}

/// `configure`: gives the open port these settings, as `open` gave them, without closing it. It reads the settings the port
/// has, changes the five, and sets them again in one call (`serial2`: `get_configuration`, `set_configuration`), so that the
/// port stays raw: no close, no new open, which is what toggles DTR and resets a board; then the lines, which move only when
/// asked to ([`set_lines`], [`windows_lines`]); no call to empty the input, so the bytes that wait stay, in the system and in
/// the buffer of the port. A setting the system refuses is
/// `io.invalid_argument`: the kinds an open says as one (`open_category`), and the `Other` of `serial2` when the system set
/// something else than asked (it reads the settings back, outside Windows). A port whose settings cannot be read, or any
/// other error, went away: `io.closed`, and the port is closed, as for a read.
pub(crate) fn reconfigure(shared: &Shared, settings: Settings) -> Result<(), Failure> {
    let mut state = locked(shared);
    let mut port = match state.wire.port.get_configuration() {
        Ok(port) => port,
        Err(error) => return Err(broke(&state, &error)),
    };
    let result = apply(settings, &mut port).and_then(|()| state.wire.port.set_configuration(&port)).and_then(|()| {
        // The settings are the port's now, but for its lines and the flow control they leave, which `set_lines` follows.
        let wire = &mut state.wire;
        wire.settings = Settings { dtr: wire.settings.dtr, rts: wire.settings.rts, flow: wire.settings.flow, ..settings };
        set_lines(&wire.port, settings, &mut wire.settings)
    });
    result.map_err(|error| {
        if error.kind() == ErrorKind::Other || open_category(error.kind()) == INVALID_ARGUMENT {
            Failure {
                category: INVALID_ARGUMENT,
                code: code(&error),
                message: format!("{}: the system refuses these settings: {error}", state.endpoint),
            }
        } else {
            broke(&state, &error)
        }
    })
}

/// A port that went away under a call that is not a read or a write: it is marked, so that the call closes it.
fn broke(state: &Buffered<Wired>, error: &std::io::Error) -> Failure {
    state.broken.store(true, Ordering::Relaxed);
    gone(Some(error), &state.endpoint)
}

/// `io.closed` when the port went away, with the error of the system if there was one.
fn gone(error: Option<&std::io::Error>, endpoint: &str) -> Failure {
    match error {
        Some(error) => Failure { category: CLOSED, code: code(error), message: format!("{endpoint}: the port went away: {error}") },
        None => Failure::new(CLOSED, format!("{endpoint}: the port went away")),
    }
}

/// Writes every byte within the timeout of the port, counted from `since`, the start of the call.
pub(crate) fn write(shared: &Shared, data: &[u8], since: Instant) -> Result<(), Failure> {
    let mut state = locked(shared);
    state.write_all(data, since).map_err(|stop| match stop {
        Stop::TimedOut(failure) => failure,
        // The port took none of the bytes: it went away, and is closed, as for a read.
        Stop::Ended => {
            state.broken.store(true, Ordering::Relaxed);
            gone(None, &state.endpoint)
        }
        Stop::Error(error) => gone(Some(&error), &state.endpoint),
    })
}

/// A read that started at `since`: what `need` takes of the bytes that wait, waiting for more up to the timeout of the port;
/// `io.timeout` then, taking nothing. A port that went away gives what had arrived, then `io.closed`, and is closed.
pub(crate) fn read(shared: &Shared, need: &Need, since: Instant) -> Result<Taken, Failure> {
    let mut state = locked(shared);
    state.read(need, since).map_err(|stop| match stop {
        Stop::TimedOut(failure) => failure,
        Stop::Ended => {
            state.broken.store(true, Ordering::Relaxed);
            gone(None, &state.endpoint)
        }
        Stop::Error(error) => gone(Some(&error), &state.endpoint),
    })
}
