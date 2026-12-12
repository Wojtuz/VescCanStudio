//! Plays a recording back as if it came from an adapter, at its own pace.
//! Nothing goes onto a real bus: frames sent meanwhile are only shown.

use std::path::Path;
use std::time::{Duration, Instant};

use super::{Bus, BusEvent, SendError};
use crate::frame::{CanFrame, Direction};
use crate::i18n::tr;
use crate::recording;
use crate::t;

pub struct Replay {
    frames: Vec<(Duration, Direction, CanFrame)>,
    next: usize,
    start: Instant,
    ended: bool,
}

impl Replay {
    pub fn open(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| {
            t!("Nie można otworzyć nagrania: {}", "Cannot open the recording: {}", e)
        })?;
        Self::from_text(&text)
    }

    fn from_text(text: &str) -> Result<Self, String> {
        let lines: Vec<_> = text.lines().filter_map(recording::parse).collect();
        let Some(&(first, ..)) = lines.first() else {
            return Err(tr("Nagranie nie zawiera ramek").into());
        };
        let frames = lines
            .into_iter()
            .map(|(time, direction, frame)| {
                (Duration::from_secs_f64((time - first).max(0.0)), direction, frame)
            })
            .collect();
        Ok(Self { frames, next: 0, start: Instant::now(), ended: false })
    }
}

impl Bus for Replay {
    fn poll(&mut self, timeout: Duration, out: &mut Vec<BusEvent>) -> Result<(), String> {
        let due = |r: &Self| r.frames.get(r.next).map(|(at, ..)| r.start + *at);
        if let Some(due) = due(self) {
            let now = Instant::now();
            if due > now {
                std::thread::sleep(timeout.min(due - now));
            }
        } else {
            std::thread::sleep(timeout);
        }
        let now = Instant::now();
        while let Some((at, direction, frame)) = self.frames.get(self.next)
            && self.start + *at <= now
        {
            out.push(match direction {
                Direction::Rx => BusEvent::Rx(*frame),
                Direction::Tx => BusEvent::Tx(*frame),
            });
            self.next += 1;
        }
        if self.next == self.frames.len() && !self.ended {
            self.ended = true;
            out.push(BusEvent::Warning(tr("Koniec nagrania").into()));
        }
        Ok(())
    }

    fn send(&mut self, frame: &CanFrame, out: &mut Vec<BusEvent>) -> Result<(), SendError> {
        out.push(BusEvent::Tx(*frame));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_come_back_in_order_and_at_their_pace() {
        let text = "(100.000000) rx 00000917#01\n\
                    not a frame\n\
                    (100.050000) tx 00000101#02\n\
                    (100.200000) rx 123#03\n";
        let mut replay = Replay::from_text(text).unwrap();
        let mut out = Vec::new();
        replay.poll(Duration::ZERO, &mut out).unwrap();
        assert!(matches!(out[..], [BusEvent::Rx(f)] if f.payload() == [1]));
        let start = Instant::now();
        while out.len() < 4 {
            replay.poll(Duration::from_millis(5), &mut out).unwrap();
        }
        let elapsed = start.elapsed();
        assert!(elapsed >= Duration::from_millis(190), "{elapsed:?}");
        assert!(matches!(out[1], BusEvent::Tx(f) if f.id == 0x101));
        assert!(matches!(out[2], BusEvent::Rx(f) if f.id == 0x123 && !f.extended));
        assert!(matches!(out[3], BusEvent::Warning(_)), "the end is reported");
        assert!(Replay::from_text("nothing").is_err());
    }
}
