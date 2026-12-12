//! SLCAN over a USB serial port, as implemented by the CANable firmware.
//!
//! Two CANable quirks shape this file:
//! * There is no `L` command. Listen-only is `M1` before `O`, and the setting
//!   survives closing the channel, so the mode is always sent explicitly.
//! * An empty line makes CANable 2.0 transmit its previous frame again, so a
//!   bare carriage return must never be written.

use std::io::{self, Read, Write};
use std::time::{Duration, Instant};

use super::{BITRATES, Bus, BusEvent, SendError};
use crate::frame::CanFrame;
use crate::i18n::tr;
use crate::t;

/// Longest valid line is a 64-byte CAN FD frame (138 characters).
const MAX_LINE: usize = 160;
const WRITE_DEADLINE: Duration = Duration::from_millis(300);
const BELL: u8 = 0x07;

pub fn open(port: &str, bitrate: u32, listen_only: bool) -> Result<Box<dyn Bus>, String> {
    // USB CDC ignores the baud rate. Some firmware only talks when DTR is set.
    let serial = serialport::new(port, 115_200)
        .timeout(Duration::from_millis(2))
        .dtr_on_open(true)
        .open()
        .map_err(|e| {
            t!("Nie można otworzyć {}: {}{}", "Cannot open {}: {}{}", port, e, permission_hint(&e))
        })?;
    Ok(Box::new(Slcan::start(serial, bitrate, listen_only)?))
}

fn permission_hint(error: &serialport::Error) -> &'static str {
    let denied = matches!(error.kind, serialport::ErrorKind::Io(io::ErrorKind::PermissionDenied));
    match (denied, cfg!(target_os = "linux")) {
        (true, true) => {
            tr(". Dodaj użytkownika do grupy dialout (Arch: uucp) i zaloguj się ponownie")
        }
        (true, false) => tr(". Port może być używany przez inny program"),
        _ => "",
    }
}

struct Slcan<P: Read + Write> {
    port: P,
    parser: Parser,
}

impl<P: Read + Write> Slcan<P> {
    fn start(port: P, bitrate: u32, listen_only: bool) -> Result<Self, String> {
        let speed = BITRATES.iter().position(|b| *b == bitrate).ok_or_else(|| {
            t!("SLCAN nie obsługuje {} bit/s", "SLCAN does not support {} bit/s", bitrate)
        })?;
        let mut bus = Self { port, parser: Parser::default() };

        // The first C may be swallowed by a half-written line left in the
        // adapter. Closing a closed channel can be answered with BELL: ignore.
        bus.write_line("C")?;
        bus.write_line("C")?;
        bus.write_line(&format!("S{speed}"))?;
        bus.drain(Duration::from_millis(60))?;

        bus.write_line(if listen_only { "M1" } else { "M0" })?;
        let rejected = bus.drain(Duration::from_millis(100))?;
        if listen_only && rejected {
            // Opening anyway would put an active node on the bus.
            return Err(tr("Adapter odrzucił tryb nasłuchu (M1), kanał nie został otwarty").into());
        }
        bus.write_line("O")?;
        Ok(bus)
    }

    fn write_line(&mut self, line: &str) -> Result<(), String> {
        debug_assert!(!line.is_empty(), "an empty line repeats the last frame on CANable 2.0");
        let bytes = format!("{line}\r").into_bytes();
        let mut sent = 0;
        let deadline = Instant::now() + WRITE_DEADLINE;
        while sent < bytes.len() {
            match self.port.write(&bytes[sent..]) {
                Ok(n) => sent += n,
                Err(e) if is_transient(&e) => {}
                Err(e) => return Err(t!("Błąd zapisu do portu: {}", "Port write error: {}", e)),
            }
            if sent < bytes.len() && Instant::now() >= deadline {
                return Err(tr("Adapter nie odbiera danych (przekroczony czas zapisu)").into());
            }
        }
        Ok(())
    }

    fn read(&mut self) -> Result<Vec<Line>, String> {
        let mut buffer = [0; 4096];
        match self.port.read(&mut buffer) {
            // A serial port never reports end-of-file while it is connected.
            Ok(0) => Err(tr("Adapter został odłączony").into()),
            Ok(n) => Ok(self.parser.push(&buffer[..n])),
            Err(e) if is_transient(&e) => Ok(Vec::new()),
            Err(e) => Err(t!(
                "Utracono połączenie z adapterem: {}",
                "Lost the connection to the adapter: {}",
                e
            )),
        }
    }

    /// Discards input for `time`; true if the adapter reported an error.
    fn drain(&mut self, time: Duration) -> Result<bool, String> {
        let deadline = Instant::now() + time;
        let mut rejected = false;
        while Instant::now() < deadline {
            rejected |= self.read()?.contains(&Line::Rejected);
        }
        Ok(rejected)
    }
}

fn is_transient(error: &io::Error) -> bool {
    use io::ErrorKind::*;
    matches!(error.kind(), TimedOut | WouldBlock | Interrupted)
}

impl<P: Read + Write + Send> Bus for Slcan<P> {
    fn poll(&mut self, _timeout: Duration, out: &mut Vec<BusEvent>) -> Result<(), String> {
        out.extend(self.read()?.into_iter().map(|line| match line {
            Line::Frame(frame) => BusEvent::Rx(frame),
            Line::Rejected => BusEvent::Warning(tr("Adapter odrzucił polecenie (BELL)").into()),
            Line::Fd => BusEvent::Warning(tr("Pominięto ramkę CAN FD").into()),
            Line::Malformed => BusEvent::Warning(tr("Uszkodzona linia SLCAN").into()),
        }));
        Ok(())
    }

    fn send(&mut self, frame: &CanFrame, out: &mut Vec<BusEvent>) -> Result<(), SendError> {
        self.write_line(&encode(frame)).map_err(SendError::Fatal)?;
        // SLCAN has no transmit confirmation: this means "handed to the adapter".
        out.push(BusEvent::Tx(*frame));
        Ok(())
    }
}

impl<P: Read + Write> Drop for Slcan<P> {
    fn drop(&mut self) {
        let _ = self.write_line("C");
    }
}

fn encode(frame: &CanFrame) -> String {
    let kind = match (frame.extended, frame.rtr) {
        (true, false) => 'T',
        (false, false) => 't',
        (true, true) => 'R',
        (false, true) => 'r',
    };
    let mut line = format!("{kind}{}{}", frame.id_hex(), frame.dlc);
    for byte in frame.payload() {
        line.push_str(&format!("{byte:02X}"));
    }
    line
}

#[derive(Debug, PartialEq)]
enum Line {
    Frame(CanFrame),
    Rejected,
    Fd,
    Malformed,
}

#[derive(Default)]
struct Parser {
    line: Vec<u8>,
    /// Skip to the next line end after an overlong line.
    overflow: bool,
}

impl Parser {
    fn push(&mut self, bytes: &[u8]) -> Vec<Line> {
        let mut lines = Vec::new();
        for &byte in bytes {
            match byte {
                BELL => {
                    lines.push(Line::Rejected);
                    self.line.clear();
                    self.overflow = false;
                }
                b'\r' | b'\n' => {
                    if std::mem::take(&mut self.overflow) {
                        lines.push(Line::Malformed);
                    } else {
                        lines.extend(parse_line(&self.line));
                    }
                    self.line.clear();
                }
                _ if self.line.len() >= MAX_LINE => self.overflow = true,
                _ => self.line.push(byte),
            }
        }
        lines
    }
}

/// `None` for anything that is not a frame: acknowledgements, version strings…
fn parse_line(line: &[u8]) -> Option<Line> {
    let (&kind, rest) = line.split_first()?;
    let (extended, rtr) = match kind {
        b't' => (false, false),
        b'T' => (true, false),
        b'r' => (false, true),
        b'R' => (true, true),
        b'd' | b'D' | b'b' | b'B' => return Some(Line::Fd),
        _ => return None,
    };
    Some(parse_frame(rest, extended, rtr).map_or(Line::Malformed, Line::Frame))
}

fn parse_frame(rest: &[u8], extended: bool, rtr: bool) -> Option<CanFrame> {
    if !rest.iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    let rest = std::str::from_utf8(rest).ok()?;
    let id_len = if extended { 8 } else { 3 };
    let id = u32::from_str_radix(rest.get(..id_len)?, 16).ok()?;
    let dlc: u8 = rest.get(id_len..id_len + 1)?.parse().ok()?;
    if rtr {
        return CanFrame::remote(id, extended, dlc).ok();
    }
    // Anything after the payload is an optional adapter timestamp.
    let payload = rest.get(id_len + 1..id_len + 1 + 2 * usize::from(dlc))?;
    let bytes = crate::frame::parse_hex_bytes(payload).ok()?;
    CanFrame::data(id, extended, &bytes).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    struct Wire {
        written: Vec<u8>,
        incoming: Vec<u8>,
        bell_on: Option<&'static [u8]>,
        /// Accept at most this many bytes per write (0 = unlimited).
        chunk: usize,
    }

    #[derive(Clone, Default)]
    struct Mock(Arc<Mutex<Wire>>);

    impl Read for Mock {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let mut wire = self.0.lock().unwrap();
            if wire.incoming.is_empty() {
                drop(wire);
                std::thread::sleep(Duration::from_millis(1));
                return Err(io::ErrorKind::TimedOut.into());
            }
            let n = wire.incoming.len().min(buf.len());
            buf[..n].copy_from_slice(&wire.incoming[..n]);
            wire.incoming.drain(..n);
            Ok(n)
        }
    }

    impl Write for Mock {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            let mut wire = self.0.lock().unwrap();
            let n = if wire.chunk == 0 { buf.len() } else { buf.len().min(wire.chunk) };
            wire.written.extend(&buf[..n]);
            if wire.bell_on == Some(buf) {
                wire.incoming.push(BELL);
            }
            Ok(n)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn written(mock: &Mock) -> String {
        String::from_utf8(mock.0.lock().unwrap().written.clone()).unwrap()
    }

    #[test]
    fn handshake_matches_canable_firmware() {
        let mock = Mock::default();
        drop(Slcan::start(mock.clone(), 500_000, false).unwrap());
        assert_eq!(written(&mock), "C\rC\rS6\rM0\rO\rC\r");

        let mock = Mock::default();
        drop(Slcan::start(mock.clone(), 1_000_000, true).unwrap());
        assert_eq!(written(&mock), "C\rC\rS8\rM1\rO\rC\r");
        assert!(Slcan::start(Mock::default(), 123, false).is_err());
    }

    #[test]
    fn never_writes_an_empty_line() {
        let mock = Mock::default();
        let mut bus = Slcan::start(mock.clone(), 500_000, false).unwrap();
        let mut out = Vec::new();
        for frame in
            [CanFrame::data(0x117, true, &[]).unwrap(), CanFrame::remote(1, false, 0).unwrap()]
        {
            assert!(bus.send(&frame, &mut out).is_ok());
        }
        drop(bus);
        let text = written(&mock);
        assert!(!text.starts_with('\r') && !text.contains("\r\r"), "{text:?}");
    }

    #[test]
    fn refuses_to_open_when_listen_only_is_rejected() {
        let mock = Mock::default();
        mock.0.lock().unwrap().bell_on = Some(b"M1\r");
        assert!(Slcan::start(mock.clone(), 500_000, true).is_err());
        assert!(!written(&mock).contains('O'));

        // Closing an already closed channel may fail; that is harmless.
        let mock = Mock::default();
        mock.0.lock().unwrap().bell_on = Some(b"C\r");
        assert!(Slcan::start(mock, 500_000, true).is_ok());
    }

    #[test]
    fn partial_writes_are_completed() {
        let mock = Mock::default();
        let mut bus = Slcan::start(mock.clone(), 500_000, false).unwrap();
        mock.0.lock().unwrap().chunk = 3;
        mock.0.lock().unwrap().written.clear();
        let mut out = Vec::new();
        let frame = CanFrame::data(0x117, true, &[0, 0, 0xC7, 0x38]).unwrap();
        assert!(bus.send(&frame, &mut out).is_ok());
        assert_eq!(written(&mock), "T0000011740000C738\r");
        assert_eq!(out, [BusEvent::Tx(frame)]);
    }

    #[test]
    fn encode_and_parse_round_trip() {
        let frames = [
            CanFrame::data(0x1FFF_FFFF, true, &[1, 2, 3, 4, 5, 6, 7, 8]).unwrap(),
            CanFrame::data(0x7FF, false, &[0xAB]).unwrap(),
            CanFrame::data(0, false, &[]).unwrap(),
            CanFrame::remote(0x917, true, 8).unwrap(),
            CanFrame::remote(0x123, false, 2).unwrap(),
        ];
        for frame in frames {
            assert_eq!(parse_line(encode(&frame).as_bytes()), Some(Line::Frame(frame)));
        }
    }

    #[test]
    fn parses_a_stream_split_anywhere() {
        let stream = b"\rz\rt1232BEEF\rT0000091780000006400190\x07V1013\rt12\rT00000917400\xFF\r\
                       D000001178\rt1230ABCD\r";
        let mut expected = Parser::default().push(stream);
        assert_eq!(
            expected.drain(..2).collect::<Vec<_>>(),
            [Line::Frame(CanFrame::data(0x123, false, &[0xBE, 0xEF]).unwrap()), Line::Rejected]
        );
        assert_eq!(
            expected,
            [
                Line::Malformed,
                Line::Malformed,
                Line::Fd,
                // Four digits after an empty payload are a timestamp.
                Line::Frame(CanFrame::data(0x123, false, &[]).unwrap()),
            ]
        );
        let whole = Parser::default().push(stream);
        let mut parser = Parser::default();
        let bytewise: Vec<Line> = stream.iter().flat_map(|b| parser.push(&[*b])).collect();
        assert_eq!(whole, bytewise);
    }

    #[test]
    fn recovers_after_an_overlong_line() {
        let mut parser = Parser::default();
        assert!(parser.push(&[b't'; 10_000]).is_empty());
        assert!(parser.line.len() <= MAX_LINE);
        assert_eq!(parser.push(b"\r"), [Line::Malformed]);
        assert_eq!(parser.push(b"t0000\r").len(), 1);
        assert!(matches!(parser.push(b"t0000\r")[0], Line::Frame(_)));
    }

    /// The real serial port code, with a pseudoterminal as the adapter.
    #[cfg(unix)]
    #[test]
    fn talks_to_a_real_serial_port() {
        use serialport::{SerialPort, TTYPort};

        // `port` only keeps the pseudoterminal alive. It must not be locked
        // (not even shared), or the application could not open it.
        let (mut adapter, port) = TTYPort::pair().unwrap();
        adapter.set_timeout(Duration::from_millis(500)).unwrap();
        let expect = |adapter: &mut TTYPort, text: &str| {
            let mut buffer = vec![0; text.len()];
            adapter.read_exact(&mut buffer).unwrap();
            assert_eq!(String::from_utf8(buffer).unwrap(), text);
        };

        let mut bus = open(&port.name().unwrap(), 500_000, false).unwrap();
        expect(&mut adapter, "C\rC\rS6\rM0\rO\r");

        adapter.write_all(b"T0000091780000006400190").unwrap();
        let mut out = Vec::new();
        bus.poll(Duration::ZERO, &mut out).unwrap();
        assert!(out.is_empty(), "the line is not complete yet");
        adapter.write_all(b"007\r").unwrap();
        let deadline = Instant::now() + Duration::from_secs(1);
        while out.is_empty() && Instant::now() < deadline {
            bus.poll(Duration::ZERO, &mut out).unwrap();
        }
        let frame = CanFrame::data(0x917, true, &[0, 0, 0, 0x64, 0, 0x19, 0, 7]).unwrap();
        assert_eq!(out, [BusEvent::Rx(frame)]);

        assert!(bus.send(&frame, &mut out).is_ok());
        expect(&mut adapter, "T0000091780000006400190007\r");
        drop(bus);
        expect(&mut adapter, "C\r");
    }

    #[test]
    fn rejects_invalid_frames() {
        for line in ["t8000", "T200000000", "t1239", "t123", "t1232BE", "T+00001170", "t123A"] {
            assert_eq!(parse_line(line.as_bytes()), Some(Line::Malformed), "{line}");
        }
    }
}
