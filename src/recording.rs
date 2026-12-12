//! Recordings of raw frames in the candump log format (`candump -L`), which
//! other CAN tools can open too. One line per frame:
//! `(1765500000.123456) rx 00000917#0000096A00360126`.
//! The interface name says whether the frame was received or sent.

use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::frame::{CanFrame, Direction, parse_hex_bytes};

/// Unwritten lines are put on the disk at least this often, so that a crash
/// loses little.
const FLUSH: Duration = Duration::from_secs(1);

/// Next to the program, so that it can be found without searching.
pub fn folder() -> PathBuf {
    let exe = std::env::current_exe().ok();
    let dir = exe.as_deref().and_then(Path::parent).map(Path::to_path_buf);
    dir.unwrap_or_default().join("recordings")
}

/// Recordings in `folder`, newest first.
pub fn list(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(folder) else { return Vec::new() };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "log"))
        .collect();
    files.sort();
    files.reverse();
    files
}

pub struct Recorder {
    file: BufWriter<File>,
    pub path: PathBuf,
    /// Wall-clock time of `start`, in seconds since 1970.
    epoch: f64,
    start: Instant,
    pub frames: u64,
    flushed: Instant,
}

impl Recorder {
    pub fn start(folder: &Path) -> io::Result<Self> {
        fs::create_dir_all(folder)?;
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        let path = folder.join(format!("VescCanStudio-{}.log", file_time(now.as_secs())));
        Ok(Self {
            file: BufWriter::new(File::create_new(&path)?),
            path,
            epoch: now.as_secs_f64(),
            start: Instant::now(),
            frames: 0,
            flushed: Instant::now(),
        })
    }

    pub fn write(&mut self, at: Instant, direction: Direction, frame: &CanFrame) -> io::Result<()> {
        let time = self.epoch + at.saturating_duration_since(self.start).as_secs_f64();
        writeln!(self.file, "{}", line(time, direction, frame))?;
        self.frames += 1;
        Ok(())
    }

    pub fn flush_if_due(&mut self) -> io::Result<()> {
        if self.flushed.elapsed() >= FLUSH {
            self.flushed = Instant::now();
            self.file.flush()?;
        }
        Ok(())
    }

    pub fn finish(mut self) -> io::Result<PathBuf> {
        self.file.flush()?;
        Ok(self.path)
    }
}

pub fn line(time: f64, direction: Direction, frame: &CanFrame) -> String {
    let interface = match direction {
        Direction::Rx => "rx",
        Direction::Tx => "tx",
    };
    let data =
        if frame.rtr { format!("R{}", frame.dlc) } else { frame.payload_hex().replace(' ', "") };
    format!("({time:.6}) {interface} {}#{data}", frame.id_hex())
}

/// Lines of other tools work too; their interfaces count as received.
pub fn parse(line: &str) -> Option<(f64, Direction, CanFrame)> {
    let mut parts = line.split_whitespace();
    let time = parts.next()?.strip_prefix('(')?.strip_suffix(')')?.parse().ok()?;
    let direction = if parts.next()? == "tx" { Direction::Tx } else { Direction::Rx };
    let (id, data) = parts.next()?.split_once('#')?;
    let extended = id.len() > 3;
    let id = u32::from_str_radix(id, 16).ok()?;
    let frame = match data.strip_prefix('R') {
        Some(dlc) => CanFrame::remote(id, extended, dlc.parse().unwrap_or(0)),
        None => CanFrame::data(id, extended, &parse_hex_bytes(data).ok()?),
    };
    Some((time, direction, frame.ok()?))
}

/// `2026-12-12_01-50-00`, in UTC, because the local zone needs a library.
fn file_time(seconds: u64) -> String {
    let (days, rest) = (seconds / 86_400, seconds % 86_400);
    // Days to a civil date (Howard Hinnant's algorithm).
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let (h, m, s) = (rest / 3600, rest % 3600 / 60, rest % 60);
    format!("{year:04}-{month:02}-{day:02}_{h:02}-{m:02}-{s:02}UTC")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_round_trip() {
        let frames = [
            (Direction::Rx, CanFrame::data(0x917, true, &[0, 0, 9, 0x6A]).unwrap()),
            (Direction::Tx, CanFrame::data(0x123, false, &[]).unwrap()),
            (Direction::Rx, CanFrame::remote(0x7FF, false, 3).unwrap()),
        ];
        for (direction, frame) in frames {
            let text = line(1765500000.25, direction, &frame);
            assert_eq!(parse(&text), Some((1765500000.25, direction, frame)), "{text}");
        }
        assert_eq!(line(1.5, Direction::Rx, &frames[0].1), "(1.500000) rx 00000917#0000096A");
        // candump -L from Linux.
        let (_, direction, frame) = parse("(1436509052.249713) can0 044#2A366C2BBA").unwrap();
        assert_eq!(
            (direction, frame.id, frame.extended, frame.dlc),
            (Direction::Rx, 0x44, false, 5)
        );
        assert_eq!(parse("garbage"), None);
    }

    #[test]
    fn file_names_carry_the_utc_date() {
        assert_eq!(file_time(0), "1970-01-01_00-00-00UTC");
        assert_eq!(file_time(1_765_503_000), "2025-12-12_01-30-00UTC");
    }

    #[test]
    fn a_recording_is_written_and_listed() {
        let folder = std::env::temp_dir().join(format!("vcs-rec-{}", std::process::id()));
        let mut recorder = Recorder::start(&folder).unwrap();
        let frame = CanFrame::data(0x101, true, &[1, 2]).unwrap();
        recorder.write(Instant::now(), Direction::Tx, &frame).unwrap();
        let path = recorder.finish().unwrap();
        assert_eq!(list(&folder), std::slice::from_ref(&path));
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.ends_with(" tx 00000101#0102\n"), "{text}");
        fs::remove_dir_all(folder).unwrap();
    }
}
