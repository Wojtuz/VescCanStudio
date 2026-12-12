//! Bounded history of traffic, with the filtered views that the UI shows.

use std::collections::{BTreeMap, VecDeque};
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::frame::{CanFrame, Direction};
use crate::i18n::tr;
use crate::vesc::{self, Header};

pub const CAPACITY: usize = 100_000;

/// Frames with the same key share one row in the grouped view.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Key {
    pub extended: bool,
    pub id: u32,
    pub rtr: bool,
    pub direction: Direction,
}

#[derive(Clone, Copy, Debug)]
pub struct Record {
    /// Position in the whole session; stays valid when old records are evicted.
    pub seq: u64,
    /// Seconds since the first frame, measured when the computer received it.
    pub time: f64,
    /// Seconds since the previous frame with the same key.
    pub delta: Option<f64>,
    pub direction: Direction,
    pub frame: CanFrame,
}

impl Record {
    pub fn key(&self) -> Key {
        Key {
            extended: self.frame.extended,
            id: self.frame.id,
            rtr: self.frame.rtr,
            direction: self.direction,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Group {
    pub last: Record,
    pub count: u64,
    /// Smoothed time between frames.
    pub period: Option<f64>,
}

/// How the frames of one device are divided in the tree, in display order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Folder {
    Command,
    Status,
    /// libVescCan does not define this command.
    Unknown,
    /// Not a folder of frames: the latest values of every status, one per row.
    Data,
}

impl Folder {
    pub fn of(header: Header) -> Self {
        match vesc::message(header.command, header.vesc_id) {
            Some(message) if message.is_status => Self::Status,
            Some(_) => Self::Command,
            None => Self::Unknown,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Command => "Command",
            Self::Status => "Status",
            Self::Unknown => tr("Nieznane"),
            Self::Data => "Data",
        }
    }
}

/// Frames of one device. Only folders with frames are present.
pub type Folders<'a> = BTreeMap<Folder, Vec<&'a Group>>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Filter {
    /// Part of the hexadecimal ID or of the message name, any case.
    pub text: String,
    /// VESC ID, decimal or 0xXX; ignored while it is not a valid number.
    pub vesc_id: String,
    pub direction: Option<Direction>,
}

impl Filter {
    fn matches(&self, record: &Record) -> bool {
        if self.direction.is_some_and(|d| d != record.direction) {
            return false;
        }
        let header = Header::of(&record.frame);
        let id = self.vesc_id.trim();
        let id = match id.strip_prefix("0x").or_else(|| id.strip_prefix("0X")) {
            Some(hex) => u8::from_str_radix(hex, 16),
            None => id.parse(),
        };
        if let Ok(id) = id
            && header.is_none_or(|h| h.vesc_id != id)
        {
            return false;
        }
        let text = self.text.trim().to_uppercase();
        text.is_empty()
            || record.frame.id_hex().contains(&text)
            || header
                .and_then(|h| vesc::message(h.command, h.vesc_id))
                .is_some_and(|message| message.name.contains(&text))
    }
}

#[derive(Clone, Default)]
pub struct Store {
    start: Option<Instant>,
    next_seq: u64,
    records: VecDeque<Record>,
    groups: BTreeMap<Key, Group>,
    filter: Filter,
    /// Sequence numbers of matching records.
    view: VecDeque<u64>,
    pub rx: u64,
    pub tx: u64,
    /// Nominal bits seen so far, for estimating the bus load.
    pub bits: u64,
}

impl Store {
    pub fn push(&mut self, at: Instant, direction: Direction, frame: CanFrame) -> Record {
        let start = *self.start.get_or_insert(at);
        let mut record = Record {
            seq: self.next_seq,
            time: at.saturating_duration_since(start).as_secs_f64(),
            delta: None,
            direction,
            frame,
        };
        self.next_seq += 1;
        self.bits += u64::from(frame.nominal_bits());
        match direction {
            Direction::Rx => self.rx += 1,
            Direction::Tx => self.tx += 1,
        }

        self.groups
            .entry(record.key())
            .and_modify(|group| {
                let delta = record.time - group.last.time;
                record.delta = Some(delta);
                group.period = Some(group.period.map_or(delta, |p| p + (delta - p) * 0.1));
                group.count += 1;
                group.last = record;
            })
            .or_insert(Group { last: record, count: 1, period: None });

        if self.records.len() == CAPACITY {
            self.records.pop_front();
            let oldest = self.records.front().map_or(self.next_seq, |r| r.seq);
            while self.view.front().is_some_and(|seq| *seq < oldest) {
                self.view.pop_front();
            }
        }
        self.records.push_back(record);
        self.index(&record);
        record
    }

    fn index(&mut self, record: &Record) {
        if self.filter.matches(record) {
            self.view.push_back(record.seq);
        }
    }

    pub fn set_filter(&mut self, filter: &Filter) {
        if self.filter == *filter {
            return;
        }
        self.filter = filter.clone();
        self.view.clear();
        for i in 0..self.records.len() {
            let record = self.records[i];
            self.index(&record);
        }
    }

    /// Forgets all traffic but keeps the filter.
    pub fn clear(&mut self) {
        *self = Self { filter: std::mem::take(&mut self.filter), ..Self::default() };
    }

    /// Rows of the chronological view.
    pub fn len(&self) -> usize {
        self.view.len()
    }

    pub fn row(&self, row: usize) -> Option<&Record> {
        self.get(*self.view.get(row)?)
    }

    fn get(&self, seq: u64) -> Option<&Record> {
        let first = self.records.front()?.seq;
        self.records.get(usize::try_from(seq.checked_sub(first)?).ok()?)
    }

    /// Rows of the grouped view, ordered by ID.
    pub fn groups(&self) -> Vec<&Group> {
        self.groups.values().filter(|group| self.filter.matches(&group.last)).collect()
    }

    /// libVescCan frames by VESC ID, folder and command, then RX before TX.
    pub fn devices(&self) -> BTreeMap<u8, Folders<'_>> {
        let mut devices: BTreeMap<u8, Folders<'_>> = BTreeMap::new();
        // Already ordered by CAN ID, which for a given device means by command.
        for group in self.groups() {
            if let Some(header) = Header::of(&group.last.frame) {
                let folders = devices.entry(header.vesc_id).or_default();
                folders.entry(Folder::of(header)).or_default().push(group);
            }
        }
        devices
    }

    pub fn group(&self, key: Key) -> Option<&Group> {
        self.groups.get(&key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn ext(id: u32) -> CanFrame {
        CanFrame::data(id, true, &[0; 8]).unwrap()
    }

    fn sample() -> Store {
        let mut store = Store::default();
        let start = Instant::now();
        let standard = CanFrame::data(0x123, false, &[1]).unwrap();
        for (ms, direction, frame) in [
            (0, Direction::Rx, ext(0x917)),
            (5, Direction::Rx, standard),
            (20, Direction::Rx, ext(0x917)),
            (25, Direction::Tx, ext(0x117)),
            (30, Direction::Rx, ext(0x918)),
        ] {
            store.push(start + Duration::from_millis(ms), direction, frame);
        }
        store
    }

    #[test]
    fn devices_are_sorted_by_id_then_folder_then_command() {
        use Folder::{Command, Status, Unknown};
        let (rx, tx) = (Direction::Rx, Direction::Tx);
        let mut store = sample();
        assert_eq!((store.len(), store.rx, store.tx), (5, 4, 1));
        // 103 (SET_CONFIG) is a command whose number is above most statuses,
        // 63 is not defined, and the last ID is too large for libVescCan.
        for (direction, id) in
            [(rx, 0x3F17), (rx, 0x2A17), (tx, 0x6717), (tx, 0x917), (rx, 0x1B05), (rx, 0x12345)]
        {
            store.push(Instant::now(), direction, ext(id));
        }
        let rows = |store: &Store| {
            let mut rows = Vec::new();
            for (id, folders) in store.devices() {
                for (folder, groups) in folders {
                    for group in groups {
                        rows.push((id, folder, group.last.frame.id, group.last.direction));
                    }
                }
            }
            rows
        };
        let device_23 = [
            (23, Command, 0x117, tx),
            (23, Command, 0x6717, tx),
            (23, Status, 0x917, rx),
            (23, Status, 0x917, tx),
            (23, Status, 0x2A17, rx),
            (23, Unknown, 0x3F17, rx),
        ];
        let all = rows(&store);
        assert_eq!(all[0], (5, Status, 0x1B05, rx));
        assert_eq!(all[1..7], device_23);
        assert_eq!(all[7..], [(24, Status, 0x918, rx)]);
        store.set_filter(&Filter { vesc_id: "23".into(), ..Filter::default() });
        assert_eq!(rows(&store), device_23);
    }

    #[test]
    fn groups_track_count_and_period() {
        let store = sample();
        assert_eq!(store.groups().len(), 4);
        let record = store.row(2).unwrap();
        assert!((record.delta.unwrap() - 0.020).abs() < 1e-9);
        let group = store.group(record.key()).unwrap();
        assert_eq!(group.count, 2);
        assert!((group.period.unwrap() - 0.020).abs() < 1e-9);
        assert_eq!(group.last.seq, 2);
    }

    #[test]
    fn filters_apply_to_old_and_new_frames() {
        let mut store = sample();
        let set = |store: &mut Store, text: &str, id: &str, direction| {
            store.set_filter(&Filter { text: text.into(), vesc_id: id.into(), direction });
            (store.len(), store.groups().len())
        };
        assert_eq!(set(&mut store, "status_1", "", None), (3, 2));
        assert_eq!(set(&mut store, "", "23", None), (3, 2));
        assert_eq!(set(&mut store, "", "0x17", None), (3, 2));
        assert_eq!(set(&mut store, "", "0x", None), (5, 4));
        assert_eq!(set(&mut store, "", "not a number", None), (5, 4));
        assert_eq!(set(&mut store, "", "", Some(Direction::Tx)), (1, 1));
        assert_eq!(set(&mut store, "123", "", None), (1, 1));
        store.push(Instant::now(), Direction::Rx, CanFrame::data(0x123, false, &[]).unwrap());
        store.push(Instant::now(), Direction::Rx, ext(0x917));
        assert_eq!(store.len(), 2);
        store.clear();
        assert_eq!((store.len(), store.rx, store.bits), (0, 0, 0));
        assert_eq!(store.filter.text, "123");
    }

    #[test]
    fn history_is_bounded_and_rows_stay_consistent() {
        let mut store = Store::default();
        store.set_filter(&Filter { vesc_id: "1".into(), ..Filter::default() });
        let now = Instant::now();
        for i in 0..CAPACITY as u32 + 1000 {
            store.push(now, Direction::Rx, ext(0x900 + i % 2));
        }
        assert_eq!(store.records.len(), CAPACITY);
        assert_eq!(store.len(), CAPACITY / 2);
        for row in [0, 1, store.len() - 1] {
            let record = store.row(row).unwrap();
            assert_eq!(record.frame.id, 0x901);
        }
        assert_eq!(store.row(0).unwrap().seq, 1001);
        assert!(store.get(0).is_none());
    }
}
