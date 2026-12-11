//! A simulated bus, so the application can be tried without hardware.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use super::{Bus, BusEvent, SendError};
use crate::frame::CanFrame;
use crate::vesc::{self, Decoded};

const STEP: Duration = Duration::from_millis(20);

pub struct Demo {
    next: Instant,
    tick: u64,
    /// Last setpoint per (command, VESC ID); the simulated motors follow it.
    setpoints: HashMap<(u8, u8), f64>,
}

impl Demo {
    pub fn new() -> Self {
        Self { next: Instant::now(), tick: 0, setpoints: HashMap::new() }
    }

    fn step(&mut self, out: &mut Vec<BusEvent>) {
        let t = self.tick as f64 * STEP.as_secs_f64();
        let mut status = |command, id, values: &[f64]| {
            let message = vesc::message(command, id).expect("demo uses known messages");
            out.extend(vesc::encode(message, id, values).map(BusEvent::Rx));
        };
        for id in [23, 24] {
            let phase = t + f64::from(id);
            let erpm = self.setpoints.get(&(3, id)).copied();
            let current = self.setpoints.get(&(1, id)).copied();
            let erpm = erpm.unwrap_or(3000.0 + 800.0 * phase.sin());
            let current = current.unwrap_or(4.0 + 2.0 * (1.5 * phase).sin());
            status(9, id, &[erpm, current.clamp(-3000.0, 3000.0), 0.3 + 0.1 * phase.sin()]);
            if self.tick.is_multiple_of(5) {
                status(
                    16,
                    id,
                    &[42.0 + phase.sin(), 37.0, current.clamp(-3000., 3000.) / 2., 180.0],
                );
            }
            if self.tick.is_multiple_of(10) {
                status(27, id, &[t * 100.0, 48.2 - 0.4 * phase.sin()]);
            }
        }
        if self.tick.is_multiple_of(2) {
            status(41, 40, &[90.0 + 40.0 * t.sin(), 500.0 * t.cos(), 1.2, 35.0, 0.0]);
            let half = t / 2.0;
            status(42, 80, &[half.cos(), 0.0, 0.0, half.sin()]);
        }
        if self.tick.is_multiple_of(25) {
            status(30, 60, &[250.0 + 20.0 * t.sin(), 220.0, 100.0, 7.2, 35.0]);
            // Left and center battery discharge; there is none on the right.
            status(31, 0x90, &[23.6, -3.2 + 0.4 * t.sin(), 25.0, 84.0, 96.0, 4.0, 0.0]);
            status(31, 0x91, &[23.1, -2.9 - 0.4 * t.sin(), 26.0, 71.0, 254.0, 4.0, 0.0]);
            let hotswap = f64::from(0b0100_1011);
            let state = [hotswap, 0.0, 31.0, 1.0, 2.0, 255.0, 4.0, 6.0, 6.0, 1.0];
            status(43, vesc::HOTSWAP, &state);
            status(235, vesc::HOTSWAP, &[1.0, 0.0, hotswap]);
            status(235, 90, &[1.0, 3.0, 0.0]);
            status(32, 90, &[2.0, 8.0]);
            let heartbeat = [0xDE, 0xAD, (self.tick / 25) as u8];
            out.extend(CanFrame::data(0x123, false, &heartbeat).map(BusEvent::Rx));
            out.extend(CanFrame::data(0x3F05, true, &[1, 2, 3, 4]).map(BusEvent::Rx));
        }
        self.tick += 1;
    }
}

impl Bus for Demo {
    fn poll(&mut self, timeout: Duration, out: &mut Vec<BusEvent>) -> Result<(), String> {
        let now = Instant::now();
        if now < self.next {
            std::thread::sleep(timeout.min(self.next - now));
        }
        if Instant::now() >= self.next {
            self.step(out);
            self.next = (self.next + STEP).max(Instant::now());
        }
        Ok(())
    }

    fn send(&mut self, frame: &CanFrame, out: &mut Vec<BusEvent>) -> Result<(), SendError> {
        if let Decoded::Ok { header, values, .. } = vesc::decode(frame) {
            self.setpoints.insert((header.command, header.vesc_id), values[0]);
        }
        out.push(BusEvent::Tx(*frame));
        Ok(())
    }
}
