//! Decoded values over time, for the charts. Kept apart from the frame list,
//! whose 100 000 frames may cover less time than the user wants to see.

use std::collections::{BTreeMap, VecDeque};

use serde::{Deserialize, Serialize};

use crate::store::{Key, Record};
use crate::vesc::{self, Decoded, Field, MAX_FIELDS, Message};

/// About 120 MB. The oldest samples of all signals go first.
const CAPACITY: usize = 2_500_000;

/// One field of one kind of frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Signal {
    pub key: Key,
    pub field: usize,
}

impl Signal {
    /// `None` for signals that cannot be charted, such as outdated saved ones.
    pub fn describe(&self) -> Option<(&'static Message, &'static Field)> {
        let message = vesc::message(u8::try_from(self.key.id >> 8).ok()?, self.key.id as u8)?;
        let field = message.fields.get(self.field)?;
        field.is_numeric().then_some((message, field))
    }
}

struct Sample {
    time: f64,
    values: [f32; MAX_FIELDS],
}

pub struct History {
    series: BTreeMap<Key, VecDeque<Sample>>,
    count: usize,
    capacity: usize,
    /// How much time to keep, in seconds.
    seconds: f64,
    latest: f64,
    /// While set, newer samples are stored but not shown.
    hold: Option<f64>,
}

impl History {
    pub fn new(seconds: u32) -> Self {
        Self {
            series: BTreeMap::new(),
            count: 0,
            capacity: CAPACITY,
            seconds: f64::from(seconds),
            latest: 0.0,
            hold: None,
        }
    }

    pub fn push(&mut self, record: &Record) {
        self.latest = self.latest.max(record.time);
        let Decoded::Ok { values, .. } = vesc::decode(&record.frame) else { return };
        let mut sample = Sample { time: self.latest, values: [0.0; MAX_FIELDS] };
        for (slot, value) in sample.values.iter_mut().zip(values) {
            *slot = value as f32;
        }
        self.series.entry(record.key()).or_default().push_back(sample);
        self.count += 1;
        if self.count > self.capacity {
            self.expire();
        }
    }

    pub fn clear(&mut self) {
        self.series.clear();
        self.count = 0;
        self.latest = 0.0;
        self.hold = self.hold.map(|_| 0.0);
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.hold = paused.then_some(self.latest);
    }

    pub fn set_seconds(&mut self, seconds: u32) {
        let seconds = f64::from(seconds);
        let shorter = seconds < self.seconds;
        self.seconds = seconds;
        if shorter {
            self.expire();
            self.series.values_mut().for_each(VecDeque::shrink_to_fit);
        }
    }

    /// Time range covered by the recording, up to the paused moment if any.
    pub fn range(&self) -> Option<(f64, f64)> {
        let start = self.oldest()?;
        let end = self.end();
        (start <= end).then(|| (start.max(end - self.seconds), end))
    }

    fn oldest(&self) -> Option<f64> {
        self.series.values().filter_map(|s| Some(s.front()?.time)).min_by(f64::total_cmp)
    }

    fn end(&self) -> f64 {
        self.hold.unwrap_or(self.latest)
    }

    /// Drops what is too old. Cheap enough to call on every pass of the UI.
    pub fn expire(&mut self) {
        // Counted from the paused moment, so that a paused chart stays whole.
        let cutoff = self.end() - self.seconds;
        self.drop_while(|time| time < cutoff);
        while self.count > self.capacity
            && let Some(oldest) = self.oldest()
        {
            let cutoff = oldest + (self.latest - oldest) / 20.0;
            self.drop_while(|time| time <= cutoff);
        }
    }

    fn drop_while(&mut self, old: impl Fn(f64) -> bool) {
        let count = &mut self.count;
        self.series.retain(|_, samples| {
            while samples.front().is_some_and(|sample| old(sample.time)) {
                samples.pop_front();
                *count -= 1;
            }
            !samples.is_empty()
        });
    }

    /// Points to draw between `from` and `to`, plus one neighbour on each side
    /// so that the line reaches the edges. Large ranges are reduced to the
    /// minimum and maximum of each of `buckets` slices, which keeps every spike.
    pub fn points(&self, signal: Signal, from: f64, to: f64, buckets: usize) -> Vec<[f64; 2]> {
        let Some(samples) = self.series.get(&signal.key) else { return Vec::new() };
        let end = self.end();
        let shown = samples.partition_point(|s| s.time <= end);
        let first = samples.partition_point(|s| s.time < from).min(shown);
        let last = samples.partition_point(|s| s.time <= to).clamp(first, shown);
        let point = |s: &Sample| [s.time, f64::from(s.values[signal.field])];

        let mut points = Vec::new();
        if first > 0 {
            points.push(point(&samples[first - 1]));
        }
        let inside = samples.range(first..last).map(point);
        if last - first <= 2 * buckets {
            points.extend(inside);
        } else {
            // Slices sit at fixed times, so that a moving chart does not flicker.
            let width = (to - from) / buckets as f64;
            let mut slice = None;
            let (mut low, mut high) = ([0.0; 2], [0.0; 2]);
            let mut flush = |low: [f64; 2], high: [f64; 2]| {
                let (a, b) = if low[0] <= high[0] { (low, high) } else { (high, low) };
                points.push(a);
                if a != b {
                    points.push(b);
                }
            };
            for p in inside {
                let index = (p[0] / width).floor();
                if slice == Some(index) {
                    if p[1] < low[1] {
                        low = p;
                    }
                    if p[1] > high[1] {
                        high = p;
                    }
                } else {
                    if slice.is_some() {
                        flush(low, high);
                    }
                    slice = Some(index);
                    (low, high) = (p, p);
                }
            }
            flush(low, high);
        }
        if last < shown {
            points.push(point(&samples[last]));
        }
        points
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::{CanFrame, Direction};

    fn record(time: f64, erpm: i32) -> Record {
        let mut payload = [0; 8];
        payload[..4].copy_from_slice(&erpm.to_be_bytes());
        let frame = CanFrame::data(0x917, true, &payload).unwrap();
        Record { seq: 0, time, delta: None, direction: Direction::Rx, frame }
    }

    fn erpm() -> Signal {
        Signal { key: record(0.0, 0).key(), field: 0 }
    }

    #[test]
    fn keeps_only_the_chosen_time() {
        let mut history = History::new(10);
        for i in 0..=200 {
            history.push(&record(f64::from(i) * 0.1, i));
        }
        history.expire();
        let (start, end) = history.range().unwrap();
        assert!((start - 10.0).abs() < 1e-6 && (end - 20.0).abs() < 1e-6);
        let points = history.points(erpm(), start, end, 1000);
        assert_eq!(points.len(), history.count);
        assert_eq!(points.last().unwrap()[1], 200.0);

        history.set_seconds(5);
        assert!((history.range().unwrap().0 - 15.0).abs() < 0.11);

        // Other traffic moves time forward, so a silent signal expires too.
        let mut other = record(100.0, 0);
        other.frame = CanFrame::data(0x123, false, &[]).unwrap();
        history.push(&other);
        history.expire();
        assert_eq!((history.count, history.range()), (0, None));
    }

    #[test]
    fn pausing_freezes_the_end_and_keeps_the_start() {
        let mut history = History::new(10);
        history.push(&record(0.0, 1));
        history.push(&record(5.0, 2));
        history.set_paused(true);
        history.push(&record(50.0, 3));
        history.expire();
        assert_eq!(history.range(), Some((0.0, 5.0)));
        assert_eq!(history.points(erpm(), 0.0, 100.0, 100).len(), 2);
        history.set_paused(false);
        history.expire();
        assert_eq!(history.range(), Some((50.0, 50.0)));
        history.clear();
        assert_eq!(history.range(), None);
    }

    #[test]
    fn reducing_points_keeps_spikes() {
        let mut history = History::new(3600);
        for i in 0..50_000 {
            history.push(&record(f64::from(i) * 0.01, if i == 31_234 { 9999 } else { i % 7 }));
        }
        let points = history.points(erpm(), 0.0, 500.0, 300);
        assert!(points.len() <= 602, "{}", points.len());
        assert!(points.iter().any(|p| p[1] == 9999.0));
        assert!(points.is_sorted_by(|a, b| a[0] <= b[0]));

        // Zoomed in: every sample, and a neighbour on each side.
        let points = history.points(erpm(), 100.0, 100.1, 300);
        assert!(points[0][0] < 100.0 && points.last().unwrap()[0] > 100.1);
        assert!(points.len() >= 12);
        assert!(history.points(erpm(), 600.0, 700.0, 300).len() <= 1);
    }

    #[test]
    fn memory_is_bounded() {
        let mut history = History { capacity: 1000, ..History::new(3600) };
        for i in 0..5000 {
            history.push(&record(f64::from(i) * 0.01, i));
            assert!(history.count <= 1000);
        }
        assert!(history.count > 900);
        // Even if every sample has the same time.
        history.clear();
        for i in 0..3000 {
            history.push(&record(1.0, i));
            assert!(history.count <= 1000);
        }
    }

    #[test]
    fn outdated_signals_are_rejected() {
        let signal = |id, field| Signal { key: Key { id, ..erpm().key }, field };
        assert!(signal(0x917, 2).describe().is_some());
        assert!(signal(0x917, 3).describe().is_none());
        assert!(signal(0xFF17, 0).describe().is_none());
        assert!(signal(0x10917, 0).describe().is_none());
        assert!(signal(0x1F90, 3).describe().is_some());
        assert!(signal(0x1F90, 4).describe().is_none(), "has special values");
        assert!(signal(0x2101, 4).describe().is_none(), "removed from libVescCan");
        assert!(signal(0x2001, 0).describe().is_none(), "a choice is not a number");
    }
}
