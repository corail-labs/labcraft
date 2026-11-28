//! Endpoints (`docs/io.md`, section 2), as one text that compares: `tcp:HOST:PORT` and `udp:HOST:PORT`, the host in lower
//! case for its ASCII letters, an IPv6 address in brackets whether it was given with them or not, the port in decimal without
//! zeros in front; `serial:PORT`, `COM<n>` upper case and any other name as it is; and the VISA names that reduce to one.
//! The name a program gives, the name a simulation file gives and the name of `--allow-hardware` reduce to the same text,
//! so that one consent covers them.

use std::net::{IpAddr, Ipv6Addr};

/// The longest DNS name, in bytes.
const MAX_NAME: usize = 253;

/// A host (decision of the owner, 2026-11-19): an IP address, IPv4, or IPv6 with or without brackets (io.md 2), or a DNS
/// name of at most 253 bytes of ASCII letters, digits, `-`, `.` and `_`. It is given back without its brackets; any other
/// text is no host.
pub fn host(host: &str) -> Option<&str> {
    if let Some(inner) = host.strip_prefix('[').and_then(|inner| inner.strip_suffix(']')) {
        return inner.parse::<Ipv6Addr>().is_ok().then_some(inner);
    }
    let name =
        !host.is_empty() && host.len() <= MAX_NAME && host.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_'));
    (name || host.parse::<IpAddr>().is_ok()).then_some(host)
}

/// The host as an endpoint writes it, from a host without brackets.
fn written_host(host: &str) -> String {
    let lower = host.to_ascii_lowercase();
    if lower.contains(':') { format!("[{lower}]") } else { lower }
}

/// A port written in decimal, zeros in front allowed (`0502` is 502, io.md 2), from 1 to 65,535; any other text is none
/// (`+502` is no port, though Rust would read it).
fn port(digits: &str) -> Option<u16> {
    if !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok().filter(|port| *port != 0)
}

/// The text of a TCP or UDP endpoint, from a host without brackets that [`host`] read.
pub fn tcp_or_udp_text(udp: bool, host: &str, port: u16) -> String {
    format!("{}:{}:{port}", if udp { "udp" } else { "tcp" }, written_host(host))
}

/// `tcp:HOST:PORT` or `udp:HOST:PORT`, as an endpoint writes it, and whether it is UDP; `None` for any other text.
pub fn tcp_or_udp(text: &str) -> Option<(String, bool)> {
    let (udp, rest) = match (text.strip_prefix("tcp:"), text.strip_prefix("udp:")) {
        (Some(rest), _) => (false, rest),
        (None, Some(rest)) => (true, rest),
        (None, None) => return None,
    };
    let (bare, digits) = match rest.strip_prefix('[') {
        Some(inner) => inner.split_once("]:").filter(|(bare, _)| bare.parse::<Ipv6Addr>().is_ok())?,
        None => rest.rsplit_once(':').and_then(|(given, digits)| Some((host(given)?, digits)))?,
    };
    Some((tcp_or_udp_text(udp, bare, port(digits)?), udp))
}

/// `COM<n>`, `n` a number from 1 written without zeros in front, in any case: its number, written in decimal.
pub fn com_number(name: &str) -> Option<&str> {
    let prefix = name.get(..3)?;
    let digits = name.get(3..)?;
    let leading = digits.bytes().next()?;
    (prefix.eq_ignore_ascii_case("com") && (b'1'..=b'9').contains(&leading) && digits.bytes().all(|byte| byte.is_ascii_digit())).then_some(digits)
}

/// A serial port as an endpoint writes it (io.md 2): `COM<n>` upper case, any other name as it is. A name is not empty and
/// holds no control character (the smallest rule that io.md 2 leaves: a name it compares exactly, with no character that no
/// system takes in a port name); any other text is no name.
pub fn serial_port(name: &str) -> Option<String> {
    if name.is_empty() || name.chars().any(char::is_control) {
        return None;
    }
    Some(match com_number(name) {
        Some(number) => format!("COM{number}"),
        None => name.to_owned(),
    })
}

/// `serial:PORT`, as an endpoint writes it (`serial:com3` is `serial:COM3`); `None` for any other text.
pub fn serial(text: &str) -> Option<String> {
    Some(format!("serial:{}", serial_port(text.strip_prefix("serial:")?)?))
}

/// `text` without `suffix`, compared without case, as VISA reads its words.
fn strip_suffix_ignore_case<'a>(text: &'a str, suffix: &str) -> Option<&'a str> {
    let at = text.len().checked_sub(suffix.len())?;
    let (head, tail) = (text.get(..at)?, text.get(at..)?);
    tail.eq_ignore_ascii_case(suffix).then_some(head)
}

/// `text` without `prefix`, compared without case.
fn strip_prefix_ignore_case<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let (head, tail) = (text.get(..prefix.len())?, text.get(prefix.len()..)?);
    head.eq_ignore_ascii_case(prefix).then_some(tail)
}

/// The endpoint a VISA name reduces to (io.md 2), its VISA words without case: `TCPIP[n]::HOST::PORT::SOCKET` to
/// `tcp:HOST:PORT`, the host as [`host`] reads it, an IPv6 address in brackets only, since `::` also separates the words
/// (`TCPIP0::fe80::1::SOCKET` is the host `fe80` and the port 1); `ASRL<n>::INSTR`, `n` from 1,
/// to `serial:COM<n>`; `ASRL<path>::INSTR`, a path that starts with `/`, to `serial:<path>`, compared exactly. `None` for
/// any other text: `ASRL0::INSTR`, and the VISA forms that come later (VXI-11, HiSLIP, USB, GPIB), which the library tells
/// apart.
pub fn of_visa(name: &str) -> Option<String> {
    Some(match visa_target(name)? {
        VisaTarget::Tcp { host, port } => tcp_or_udp_text(false, &host, port),
        VisaTarget::Serial(port) => format!("serial:{port}"),
    })
}

/// What a VISA name reaches, before it is written as an endpoint: what `visa.resolve` gives (libs/visa, "Where a name goes").
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VisaTarget {
    /// The host in lower case for its ASCII letters, without brackets (`fe80::1`), as `net.connect` takes it.
    Tcp { host: String, port: u16 },
    /// The port as `serial.open` takes it: `COM3`, or a path as it is.
    Serial(String),
}

/// The target of a VISA name, read as [`of_visa`] reads it; `None` for any other text.
pub fn visa_target(name: &str) -> Option<VisaTarget> {
    if let Some(rest) = strip_suffix_ignore_case(name, "::SOCKET") {
        let rest = strip_prefix_ignore_case(rest, "TCPIP")?;
        let (board, rest) = rest.split_once("::")?;
        if !board.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        let (given, digits) = rest.rsplit_once("::")?;
        if given.contains(':') && !given.starts_with('[') {
            return None;
        }
        return Some(VisaTarget::Tcp { host: host(given)?.to_ascii_lowercase(), port: port(digits)? });
    }
    let inner = strip_prefix_ignore_case(strip_suffix_ignore_case(name, "::INSTR")?, "ASRL")?;
    if inner.starts_with('/') {
        return serial_port(inner).map(VisaTarget::Serial);
    }
    let leading = inner.bytes().next()?;
    ((b'1'..=b'9').contains(&leading) && inner.bytes().all(|byte| byte.is_ascii_digit())).then(|| VisaTarget::Serial(format!("COM{inner}")))
}

/// A VISA name of a form that comes later in the theme (io.md 2 and 11), which gives `io.unsupported`, not
/// `resource_not_found`: `GPIB…`, `USB…`, and a `TCPIP…` name that is no `::SOCKET` (VXI-11, HiSLIP, `::INSTR` written or
/// implied), each with its board number, their words without case.
pub fn visa_later(name: &str) -> bool {
    let board = |rest: &str| rest.split_once("::").is_some_and(|(digits, _)| digits.bytes().all(|byte| byte.is_ascii_digit()));
    let interface = |prefix: &str| strip_prefix_ignore_case(name, prefix).is_some_and(board);
    interface("GPIB") || interface("USB") || (interface("TCPIP") && strip_suffix_ignore_case(name, "::SOCKET").is_none())
}

/// The endpoint of `text`: an endpoint of io.md 2 or a VISA name that reduces to one, as `--allow-hardware` takes it
/// (io.md 4); `None` for any other text. Names are exact: no wildcard.
pub fn of_text(text: &str) -> Option<String> {
    tcp_or_udp(text).map(|(endpoint, _)| endpoint).or_else(|| serial(text)).or_else(|| of_visa(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The values of the issue #232 and of io.md 2, read from the document, not from this code.
    #[test]
    fn every_form_of_io_md_2_reduces_to_its_endpoint() {
        let cases = [
            ("tcp:10.0.0.5:5025", "tcp:10.0.0.5:5025"),
            ("TCPIP0::10.0.0.5::5025::SOCKET", "tcp:10.0.0.5:5025"),
            ("tcpip0::10.0.0.5::5025::socket", "tcp:10.0.0.5:5025"),
            ("TCPIP::10.0.0.5::5025::SOCKET", "tcp:10.0.0.5:5025"),
            ("tcp:LOCALHOST:502", "tcp:localhost:502"),
            ("TCPIP0::h::0502::SOCKET", "tcp:h:502"),
            ("TCPIP0::DMM.Local::5025::SOCKET", "tcp:dmm.local:5025"),
            ("tcp:[fe80::1]:502", "tcp:[fe80::1]:502"),
            ("tcp:FE80::1:502", "tcp:[fe80::1]:502"),
            ("TCPIP0::[fe80::1]::502::SOCKET", "tcp:[fe80::1]:502"),
            ("TCPIP0::fe80::1::SOCKET", "tcp:fe80:1"),
            ("udp:10.0.0.5:0502", "udp:10.0.0.5:502"),
            ("serial:com3", "serial:COM3"),
            ("serial:COM3", "serial:COM3"),
            ("ASRL3::INSTR", "serial:COM3"),
            ("asrl12::instr", "serial:COM12"),
            ("serial:/dev/ttyUSB0", "serial:/dev/ttyUSB0"),
            ("ASRL/dev/ttyUSB0::INSTR", "serial:/dev/ttyUSB0"),
            ("serial:COM03", "serial:COM03"),
        ];
        for (given, endpoint) in cases {
            assert_eq!(of_text(given).as_deref(), Some(endpoint), "{given}");
        }
    }

    #[test]
    fn a_text_that_is_no_endpoint_and_no_such_visa_name_is_none() {
        for given in [
            "banana",
            "ASRL0",
            "ASRL0::INSTR",
            "ASRL03::INSTR",
            "ASRL::INSTR",
            "tcp:10.0.0.5",
            "tcp:10.0.0.5:0",
            "tcp:10.0.0.5:65536",
            "tcp:10.0.0.5:+502",
            "tcp:10.0.0.*:502",
            "tcp::502",
            "serial:",
            "serial:COM\u{7}",
            "TCPIP0::10.0.0.5::0::SOCKET",
            "TCPIP0::fe80::1::502::SOCKET",
            "TCPIPX::10.0.0.5::5025::SOCKET",
            "TCPIP0::10.0.0.5::INSTR",
            "TCPIP0::10.0.0.5::hislip0::INSTR",
            "USB0::0x1234::0x5678::SN::INSTR",
            "GPIB0::5::INSTR",
            "SIM::DMM0",
            "",
        ] {
            assert_eq!(of_text(given), None, "{given:?}");
        }
    }

    /// io.md 2 and 11: the forms that come later are told apart from the names that reach nothing, and none of them reaches
    /// an endpoint, so `visa_target` and `visa_later` never both say yes.
    #[test]
    fn a_form_of_visa_name_that_comes_later_is_no_target() {
        let later = [
            "TCPIP0::10.0.0.5::INSTR",
            "tcpip::10.0.0.5::inst0::instr",
            "TCPIP0::10.0.0.5::inst0",
            "GPIB0::5",
            "TCPIP0::10.0.0.5::hislip0::INSTR",
            "USB0::0x1234::0x5678::SN::INSTR",
            "gpib0::5::instr",
            "GPIB::5::INSTR",
        ];
        for name in later {
            assert!(visa_later(name) && visa_target(name).is_none(), "{name}");
        }
        let not_later = [
            "TCPIP0::10.0.0.5::5025::SOCKET",
            "ASRL3::INSTR",
            "ASRL0::INSTR",
            "TCPIPX::h::INSTR",
            "TCPIP0::10.0.0.5::0::SOCKET",
            "GPIBX::5::INSTR",
            "hello",
            "SIM::DMM0",
            "",
        ];
        for name in not_later {
            assert!(!visa_later(name), "{name}");
        }
    }

    #[test]
    fn a_name_is_never_resolved() {
        assert_ne!(of_text("tcp:localhost:502"), of_text("tcp:127.0.0.1:502"));
    }
}
