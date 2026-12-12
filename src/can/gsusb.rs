//! candleLight and other gs_usb adapters, driven directly over USB.
//!
//! The protocol is the one used by Linux's `gs_usb` driver and implemented by
//! candleLight_fw. Only channel 0 and classic CAN are used.

use std::time::Duration;

use nusb::descriptors::TransferType;
use nusb::transfer::{
    Bulk, ControlIn, ControlOut, ControlType, Direction as UsbDirection, In, Out, Recipient,
};
use nusb::{DeviceInfo, Endpoint, Interface, MaybeFuture};

use super::{Bus, BusEvent, BusState, SendError};
use crate::frame::CanFrame;
use crate::i18n::tr;
use crate::t;

/// Vendor and product IDs accepted by the Linux driver.
const KNOWN_IDS: &[(u16, u16)] = &[
    (0x1D50, 0x606F), // candleLight, CANable
    (0x1209, 0x2323), // candleLight
    (0x1CD2, 0x606F), // CES CANext FD
    (0x16D0, 0x10B8), // ABE CANdebugger FD
    (0x16D0, 0x0F30), // Xylanta SAINT3
    (0x1209, 0xCA01), // CANnectivity
];

const REQ_HOST_FORMAT: u8 = 0;
const REQ_BITTIMING: u8 = 1;
const REQ_MODE: u8 = 2;
const REQ_BT_CONST: u8 = 4;

const MODE_RESET: u32 = 0;
const MODE_START: u32 = 1;
const FLAG_LISTEN_ONLY: u32 = 1;

const ID_EXTENDED: u32 = 0x8000_0000;
const ID_REMOTE: u32 = 0x4000_0000;
const ID_ERROR: u32 = 0x2000_0000;
const FRAME_OVERFLOW: u8 = 1;
const FRAME_FD: u8 = 2;

const RX_ECHO_ID: u32 = 0xFFFF_FFFF;
const FRAME_LEN: usize = 20;
/// Frames the adapter may hold at once; the same limit as the Linux driver.
const TX_SLOTS: usize = 10;
const RX_TRANSFERS: usize = 32;
const CONTROL_TIMEOUT: Duration = Duration::from_millis(1000);

pub fn is_supported(device: &DeviceInfo) -> bool {
    KNOWN_IDS.contains(&(device.vendor_id(), device.product_id()))
}

pub fn open(info: &DeviceInfo, bitrate: u32, listen_only: bool) -> Result<Box<dyn Bus>, String> {
    let device = info.open().wait().map_err(|e| open_error(&e))?;
    // macOS leaves vendor-specific devices unconfigured.
    if device.active_configuration().is_err() {
        device.set_configuration(1).wait().map_err(|e| {
            t!("Nie można skonfigurować adaptera: {}", "Cannot configure the adapter: {}", e)
        })?;
    }
    let (number, address_in, address_out) = {
        let config = device.active_configuration().map_err(|e| {
            t!(
                "Nie można odczytać konfiguracji adaptera: {}",
                "Cannot read the adapter configuration: {}",
                e
            )
        })?;
        config
            .interface_alt_settings()
            .filter(|i| i.class() == 0xFF && i.alternate_setting() == 0)
            .find_map(|i| {
                let bulk = |direction| {
                    i.endpoints()
                        .find(|e| {
                            e.transfer_type() == TransferType::Bulk && e.direction() == direction
                        })
                        .map(|e| e.address())
                };
                Some((i.interface_number(), bulk(UsbDirection::In)?, bulk(UsbDirection::Out)?))
            })
            .ok_or(tr("To urządzenie nie ma interfejsu gs_usb"))?
    };
    // On Linux this takes the device over from the kernel's gs_usb driver (its
    // canX disappears); nusb hands it back when the interface is dropped.
    let interface = device.detach_and_claim_interface(number).wait().map_err(|e| open_error(&e))?;

    let mut bus = GsUsb {
        rx: interface.endpoint(address_in).map_err(|e| open_error(&e))?,
        tx: interface.endpoint(address_out).map_err(|e| open_error(&e))?,
        interface,
        slots: [None; TX_SLOTS],
        flags: if listen_only { FLAG_LISTEN_ONLY } else { 0 },
    };
    bus.control_out(REQ_HOST_FORMAT, 1, &0x0000_BEEFu32.to_le_bytes())?;
    let limits = bus.read_limits()?;
    if listen_only && limits.features & FLAG_LISTEN_ONLY == 0 {
        return Err(tr("Ten adapter nie obsługuje trybu nasłuchu").into());
    }
    let timing = limits.timing(bitrate).ok_or_else(|| {
        t!("Adapter nie potrafi ustawić {} bit/s", "The adapter cannot set {} bit/s", bitrate)
    })?;
    bus.set_mode(MODE_RESET, 0)?;
    bus.control_out(REQ_BITTIMING, 0, &timing.to_bytes())?;

    let packet = bus.rx.max_packet_size().max(1);
    for _ in 0..RX_TRANSFERS {
        let buffer = bus.rx.allocate(packet);
        bus.rx.submit(buffer);
    }
    bus.set_mode(MODE_START, bus.flags)?;
    Ok(Box::new(bus))
}

fn open_error(error: &nusb::Error) -> String {
    let hint = if cfg!(windows) {
        "Zamknij inne programy używające adaptera. Jeśli to nie pomoże, w Zadig ustaw \
         sterownik WinUSB dla interfejsu candleLight."
    } else if cfg!(target_os = "linux") {
        "Zamknij inne programy używające adaptera i sprawdź regułę udev (opis w README)."
    } else {
        "Zamknij inne programy używające adaptera i podłącz go ponownie."
    };
    t!("Nie można otworzyć adaptera: {}. {}", "Cannot open the adapter: {}. {}", error, hint)
}

struct GsUsb {
    rx: Endpoint<Bulk, In>,
    tx: Endpoint<Bulk, Out>,
    interface: Interface,
    /// Frames sent to the adapter that it has not confirmed yet.
    slots: [Option<CanFrame>; TX_SLOTS],
    flags: u32,
}

impl GsUsb {
    fn control_out(&self, request: u8, value: u16, data: &[u8]) -> Result<(), String> {
        let setup = ControlOut {
            control_type: ControlType::Vendor,
            recipient: Recipient::Interface,
            request,
            value,
            index: self.interface.interface_number().into(),
            data,
        };
        self.interface.control_out(setup, CONTROL_TIMEOUT).wait().map_err(|e| {
            t!(
                "Adapter odrzucił konfigurację ({}): {}",
                "The adapter rejected the configuration ({}): {}",
                request,
                e
            )
        })
    }

    fn read_limits(&self) -> Result<Limits, String> {
        let setup = ControlIn {
            control_type: ControlType::Vendor,
            recipient: Recipient::Interface,
            request: REQ_BT_CONST,
            value: 0,
            index: self.interface.interface_number().into(),
            length: 40,
        };
        let data = self.interface.control_in(setup, CONTROL_TIMEOUT).wait().map_err(|e| {
            t!(
                "Nie można odczytać parametrów adaptera: {}",
                "Cannot read the adapter parameters: {}",
                e
            )
        })?;
        Limits::parse(&data).ok_or_else(|| tr("Adapter zwrócił niepełne parametry").into())
    }

    fn set_mode(&self, mode: u32, flags: u32) -> Result<(), String> {
        let mut data = [0; 8];
        data[..4].copy_from_slice(&mode.to_le_bytes());
        data[4..].copy_from_slice(&flags.to_le_bytes());
        self.control_out(REQ_MODE, 0, &data)
    }
}

impl Bus for GsUsb {
    fn poll(&mut self, timeout: Duration, out: &mut Vec<BusEvent>) -> Result<(), String> {
        while self.tx.pending() > 0 {
            let Some(done) = self.tx.wait_next_complete(Duration::ZERO) else { break };
            done.status.map_err(|e| t!("Błąd wysyłania USB: {}", "USB send error: {}", e))?;
        }
        let mut wait = timeout;
        // Bounded, so that a saturated bus cannot starve transmission.
        for _ in 0..RX_TRANSFERS {
            let Some(done) = self.rx.wait_next_complete(wait) else { break };
            done.status.map_err(|e| {
                t!(
                    "Utracono połączenie z adapterem: {}",
                    "Lost the connection to the adapter: {}",
                    e
                )
            })?;
            match parse(&done.buffer) {
                Some(Incoming::Echo(slot)) => {
                    out.extend(self.slots.get_mut(slot).and_then(Option::take).map(BusEvent::Tx));
                }
                Some(Incoming::Event(event, overflow)) => {
                    if overflow {
                        out.push(BusEvent::Warning(
                            tr("Adapter zgubił ramki (przepełnienie)").into(),
                        ));
                    }
                    out.extend(event);
                }
                None => {}
            }
            self.rx.submit(done.buffer);
            wait = Duration::ZERO;
        }
        Ok(())
    }

    fn send(&mut self, frame: &CanFrame, _out: &mut Vec<BusEvent>) -> Result<(), SendError> {
        let slot = self.slots.iter().position(Option::is_none).ok_or(SendError::Busy)?;
        self.slots[slot] = Some(*frame);
        self.tx.submit(encode(slot as u32, frame).to_vec().into());
        Ok(())
    }

    /// Without an ACK on the bus the adapter keeps retrying. Restart it, so that
    /// stale setpoints cannot go out once another node appears.
    fn abort_tx(&mut self) -> Result<(), String> {
        if self.slots.iter().any(Option::is_some) {
            self.set_mode(MODE_RESET, 0)?;
            self.set_mode(MODE_START, self.flags)?;
            self.slots = [None; TX_SLOTS];
        }
        Ok(())
    }
}

impl Drop for GsUsb {
    fn drop(&mut self) {
        let _ = self.set_mode(MODE_RESET, 0);
    }
}

fn encode(echo_id: u32, frame: &CanFrame) -> [u8; FRAME_LEN] {
    let mut id = frame.id;
    if frame.extended {
        id |= ID_EXTENDED;
    }
    if frame.rtr {
        id |= ID_REMOTE;
    }
    let mut raw = [0; FRAME_LEN];
    raw[..4].copy_from_slice(&echo_id.to_le_bytes());
    raw[4..8].copy_from_slice(&id.to_le_bytes());
    raw[8] = frame.dlc;
    raw[12..].copy_from_slice(frame.padded());
    raw
}

#[derive(Debug, PartialEq)]
enum Incoming {
    Echo(usize),
    /// The event (if any) and whether the adapter lost frames before it.
    Event(Option<BusEvent>, bool),
}

/// One transfer carries one frame, optionally followed by a timestamp or
/// padding.
fn parse(raw: &[u8]) -> Option<Incoming> {
    let word = |at: usize| Some(u32::from_le_bytes(raw.get(at..at + 4)?.try_into().ok()?));
    let echo_id = word(0)?;
    let id = word(4)?;
    let &[dlc, channel, flags, _] = raw.get(8..12)? else { return None };
    if channel != 0 {
        return None;
    }
    if echo_id != RX_ECHO_ID {
        return Some(Incoming::Echo(echo_id as usize));
    }
    let overflow = flags & FRAME_OVERFLOW != 0;
    if flags & FRAME_FD != 0 {
        let warning = BusEvent::Warning(tr("Pominięto ramkę CAN FD").into());
        return Some(Incoming::Event(Some(warning), overflow));
    }
    let data = raw.get(12..FRAME_LEN)?;
    if id & ID_ERROR != 0 {
        return Some(Incoming::Event(parse_error(id, data).map(BusEvent::State), overflow));
    }
    let extended = id & ID_EXTENDED != 0;
    let id = id & 0x1FFF_FFFF;
    let dlc = dlc.min(8);
    let frame = if word(4)? & ID_REMOTE != 0 {
        CanFrame::remote(id, extended, dlc)
    } else {
        CanFrame::data(id, extended, &data[..dlc as usize])
    };
    Some(Incoming::Event(frame.ok().map(BusEvent::Rx), overflow))
}

/// Error frames use the layout of Linux's `can/error.h`.
fn parse_error(id: u32, data: &[u8]) -> Option<BusState> {
    const CONTROLLER: u32 = 0x004;
    const BUS_OFF: u32 = 0x040;
    const RESTARTED: u32 = 0x100;

    if id & BUS_OFF != 0 {
        return Some(BusState::BusOff);
    }
    if id & CONTROLLER != 0 {
        if data[1] & 0x30 != 0 {
            return Some(BusState::Passive);
        }
        if data[1] & 0x0C != 0 {
            return Some(BusState::Warning);
        }
        if data[1] & 0x40 != 0 {
            return Some(BusState::Active);
        }
    }
    (id & RESTARTED != 0).then_some(BusState::Active)
}

/// Bit timing limits reported by the adapter (`gs_device_bt_const`).
#[derive(Debug)]
struct Limits {
    features: u32,
    clock: u32,
    tseg1: (u32, u32),
    tseg2: (u32, u32),
    sjw_max: u32,
    brp: (u32, u32),
    brp_step: u32,
}

#[derive(Debug, PartialEq, Clone, Copy)]
struct Timing {
    prop: u32,
    phase1: u32,
    phase2: u32,
    sjw: u32,
    brp: u32,
}

impl Timing {
    fn to_bytes(self) -> Vec<u8> {
        [self.prop, self.phase1, self.phase2, self.sjw, self.brp]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect()
    }
}

impl Limits {
    fn parse(data: &[u8]) -> Option<Self> {
        let word =
            |i: usize| Some(u32::from_le_bytes(data.get(4 * i..4 * i + 4)?.try_into().ok()?));
        Some(Self {
            features: word(0)?,
            clock: word(1)?,
            tseg1: (word(2)?, word(3)?),
            tseg2: (word(4)?, word(5)?),
            sjw_max: word(6)?,
            brp: (word(7)?, word(8)?),
            brp_step: word(9)?,
        })
    }

    /// Exact bitrate with the sample point closest to the CiA recommendation.
    fn timing(&self, bitrate: u32) -> Option<Timing> {
        let target = match bitrate {
            800_001.. => 750,
            500_001.. => 800,
            _ => 875i64,
        };
        let mut best: Option<(i64, Timing)> = None;
        for brp in (self.brp.0.max(1)..=self.brp.1).step_by(self.brp_step.max(1) as usize) {
            let divider = u64::from(brp) * u64::from(bitrate);
            if divider == 0 || u64::from(self.clock) % divider != 0 {
                continue;
            }
            let quanta = (u64::from(self.clock) / divider) as i64;
            for tseg2 in i64::from(self.tseg2.0.max(1))..=i64::from(self.tseg2.1) {
                let tseg1 = quanta - 1 - tseg2;
                if tseg1 < i64::from(self.tseg1.0.max(1)) || tseg1 > i64::from(self.tseg1.1) {
                    continue;
                }
                let error = ((1 + tseg1) * 1000 / quanta - target).abs();
                if best.is_none_or(|(e, _)| error < e) {
                    let prop = tseg1 / 2;
                    let sjw = (tseg2 / 2).clamp(1, i64::from(self.sjw_max.max(1)));
                    best = Some((
                        error,
                        Timing {
                            prop: prop as u32,
                            phase1: (tseg1 - prop) as u32,
                            phase2: tseg2 as u32,
                            sjw: sjw as u32,
                            brp,
                        },
                    ));
                }
            }
        }
        best.map(|(_, timing)| timing)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::can::BITRATES;

    fn received(id: u32, dlc: u8, flags: u8, data: [u8; 8]) -> Vec<u8> {
        let mut raw = RX_ECHO_ID.to_le_bytes().to_vec();
        raw.extend(id.to_le_bytes());
        raw.extend([dlc, 0, flags, 0]);
        raw.extend(data);
        raw
    }

    #[test]
    fn encodes_the_wire_layout() {
        let frame = CanFrame::data(0x117, true, &[0, 0, 0xC7, 0x38]).unwrap();
        assert_eq!(
            encode(3, &frame),
            [3, 0, 0, 0, 0x17, 1, 0, 0x80, 4, 0, 0, 0, 0, 0, 0xC7, 0x38, 0, 0, 0, 0]
        );
        let remote = CanFrame::remote(0x123, false, 2).unwrap();
        assert_eq!(encode(0, &remote)[4..9], [0x23, 1, 0, 0x40, 2]);
    }

    #[test]
    fn parses_received_frames() {
        let data = [1, 2, 3, 4, 5, 6, 7, 8];
        let frame = CanFrame::data(0x917, true, &data).unwrap();
        let expected = Some(Incoming::Event(Some(BusEvent::Rx(frame)), false));
        let mut raw = received(0x8000_0917, 8, 0, data);
        assert_eq!(parse(&raw), expected);
        // With a hardware timestamp.
        raw.extend([9; 4]);
        assert_eq!(parse(&raw), expected);

        let standard = CanFrame::data(0x123, false, &[1, 2]).unwrap();
        assert_eq!(
            parse(&received(0x123, 2, FRAME_OVERFLOW, data)),
            Some(Incoming::Event(Some(BusEvent::Rx(standard)), true))
        );
        let remote = CanFrame::remote(0x123, false, 2).unwrap();
        assert_eq!(
            parse(&received(0x4000_0123, 2, 0, [0; 8])),
            Some(Incoming::Event(Some(BusEvent::Rx(remote)), false))
        );
    }

    #[test]
    fn recognises_echoes_and_other_channels() {
        let frame = CanFrame::data(0x117, true, &[1]).unwrap();
        assert_eq!(parse(&encode(7, &frame)), Some(Incoming::Echo(7)));
        let mut other = received(0x123, 1, 0, [0; 8]);
        other[9] = 1;
        assert_eq!(parse(&other), None);
    }

    #[test]
    fn truncated_transfers_are_ignored() {
        let raw = received(0x123, 8, 0, [0; 8]);
        for len in 0..FRAME_LEN {
            assert_eq!(parse(&raw[..len]), None, "{len}");
        }
    }

    #[test]
    fn decodes_bus_state() {
        let state = |id: u32, ctrl: u8| match parse(&received(
            ID_ERROR | id,
            8,
            0,
            [0, ctrl, 0, 0, 0, 0, 0, 0],
        )) {
            Some(Incoming::Event(Some(BusEvent::State(state)), false)) => Some(state),
            Some(Incoming::Event(None, false)) => None,
            other => panic!("{other:?}"),
        };
        assert_eq!(state(0x40, 0), Some(BusState::BusOff));
        assert_eq!(state(0x04, 0x20), Some(BusState::Passive));
        assert_eq!(state(0x04, 0x08), Some(BusState::Warning));
        assert_eq!(state(0x04, 0x40), Some(BusState::Active));
        assert_eq!(state(0x100, 0), Some(BusState::Active));
        assert_eq!(state(0x20, 0), None);
    }

    #[test]
    fn finds_exact_timings_for_real_adapters() {
        // (clock, tseg1 max, tseg2 max, sjw max, brp max): STM32F0 and STM32G4.
        for (clock, tseg1, tseg2, sjw, brp) in
            [(48_000_000, 16, 8, 4, 1024), (160_000_000, 256, 128, 128, 512)]
        {
            let limits = Limits {
                features: 0,
                clock,
                tseg1: (1, tseg1),
                tseg2: (1, tseg2),
                sjw_max: sjw,
                brp: (1, brp),
                brp_step: 1,
            };
            for &bitrate in BITRATES {
                let Some(t) = limits.timing(bitrate) else {
                    // 160 MHz is not a multiple of 750 kbit/s.
                    assert_eq!((clock, bitrate), (160_000_000, 750_000));
                    continue;
                };
                let quanta = 1 + t.prop + t.phase1 + t.phase2;
                assert_eq!(clock / (t.brp * quanta), bitrate);
                assert_eq!(clock % (t.brp * quanta), 0);
                assert!((1..=tseg1).contains(&(t.prop + t.phase1)));
                assert!((1..=tseg2).contains(&t.phase2));
                assert!((1..=sjw).contains(&t.sjw) && t.sjw <= t.phase2);
                let sample_point = 1000 * (1 + t.prop + t.phase1) / quanta;
                assert!((700..=900).contains(&sample_point), "{bitrate}: {sample_point}");
            }
        }
    }

    #[test]
    fn limits_need_the_whole_structure() {
        let mut data = Vec::new();
        for value in 1..=10u32 {
            data.extend(value.to_le_bytes());
        }
        let limits = Limits::parse(&data).unwrap();
        assert_eq!((limits.features, limits.clock, limits.brp_step), (1, 2, 10));
        assert!(Limits::parse(&data[..39]).is_none());
    }
}
