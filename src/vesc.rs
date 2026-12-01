//! libVescCan messages: names, units and limits live here, while every byte is
//! encoded and decoded by the C library through `native/bridge.c`.

use crate::frame::CanFrame;

unsafe extern "C" {
    fn vcs_decode(command: u8, id: u8, data: *const u8, len: u8, out: *mut f64) -> i32;
    fn vcs_encode(command: u8, id: u8, input: *const f64, data: *mut u8) -> i32;
}

pub const MAX_FIELDS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// Decimal places to show.
    Real(usize),
    Int,
    Choice(&'static [&'static str]),
    Flags(&'static [&'static str]),
}

#[derive(Debug)]
pub struct Field {
    pub label: &'static str,
    pub unit: &'static str,
    /// Encodable range. Values outside it would overflow inside libVescCan.
    pub min: f64,
    pub max: f64,
    pub kind: Kind,
}

#[derive(Debug)]
pub struct Message {
    pub command: u8,
    pub name: &'static str,
    pub len: u8,
    pub is_status: bool,
    pub fields: &'static [Field],
}

const fn real(
    label: &'static str,
    unit: &'static str,
    min: f64,
    max: f64,
    decimals: usize,
) -> Field {
    Field { label, unit, min, max, kind: Kind::Real(decimals) }
}

const fn int(label: &'static str, unit: &'static str, min: f64, max: f64) -> Field {
    Field { label, unit, min, max, kind: Kind::Int }
}

const fn choice(label: &'static str, options: &'static [&'static str]) -> Field {
    Field {
        label,
        unit: "",
        min: 0.0,
        max: (options.len() - 1) as f64,
        kind: Kind::Choice(options),
    }
}

const fn flags(label: &'static str, max: f64, bits: &'static [&'static str]) -> Field {
    Field { label, unit: "", min: 0.0, max, kind: Kind::Flags(bits) }
}

/// Symmetric range of an i16 sent with `scale`.
const fn i16f(label: &'static str, unit: &'static str, scale: f64, decimals: usize) -> Field {
    real(label, unit, -32767.0 / scale, 32767.0 / scale, decimals)
}

/// Same for an i32. The library multiplies in f32, and its two roundings can push
/// a value just below 2^31 over the edge, where the sign flips. Stay clear of it.
const fn i32f(label: &'static str, unit: &'static str, scale: f64, decimals: usize) -> Field {
    real(label, unit, -2_147_483_000.0 / scale, 2_147_483_000.0 / scale, decimals)
}

const fn command(command: u8, name: &'static str, len: u8, fields: &'static [Field]) -> Message {
    Message { command, name, len, is_status: false, fields }
}

const fn status(command: u8, name: &'static str, len: u8, fields: &'static [Field]) -> Message {
    Message { command, name, len, is_status: true, fields }
}

pub const SET_POS: u8 = 4;

/// Sorted the way they should appear in the transmit form.
/// Field order must match `native/bridge.c`.
pub static MESSAGES: &[Message] = &[
    command(0, "SET_DUTY", 4, &[real("Duty (−1…1)", "", -1.0, 1.0, 3)]),
    command(1, "SET_CURRENT", 4, &[real("Prąd", "A", -2000.0, 2000.0, 3)]),
    command(2, "SET_CURRENT_BRAKE", 4, &[real("Prąd hamowania", "A", -2000.0, 2000.0, 3)]),
    command(3, "SET_RPM", 4, &[i32f("Prędkość", "ERPM", 1.0, 0)]),
    command(SET_POS, "SET_POS", 4, &[real("Pozycja", "°", -2147.0, 2147.0, 4)]),
    command(5, "SET_ORIGIN", 1, &[choice("Punkt zero", &["tymczasowy", "trwały"])]),
    command(
        6,
        "SET_POS_SPEED_LOOP",
        8,
        &[
            real("Pozycja", "°", -214_000.0, 214_000.0, 3),
            real("Prędkość", "ERPM", -327_670.0, 327_670.0, 0),
            real("Przyspieszenie", "ERPM/s²", 0.0, 655_350.0, 0),
        ],
    ),
    command(10, "SET_CURRENT_REL", 4, &[real("Prąd wzgl. (−1…1)", "", -1.0, 1.0, 3)]),
    command(11, "SET_CURRENT_BRAKE_REL", 4, &[real("Hamowanie wzgl. (−1…1)", "", -1.0, 1.0, 3)]),
    command(12, "SET_CURRENT_HANDBRAKE", 4, &[real("Hamulec ręczny", "A", -2000.0, 2000.0, 3)]),
    command(
        13,
        "SET_CURRENT_HANDBRAKE_REL",
        4,
        &[real("Hamulec ręczny wzgl. (−1…1)", "", -1.0, 1.0, 3)],
    ),
    command(33, "MUX_CONFIG_1", 2, &[STATE, MODE, POWER, BAND, int("Kanał", "", 0.0, 7.0)]),
    command(34, "MUX_CAMSEL", 1, &[int("Kamera", "", 0.0, 255.0)]),
    status(
        9,
        "STATUS_1",
        8,
        &[
            i32f("Prędkość", "ERPM", 1.0, 0),
            i16f("Prąd", "A", 10.0, 1),
            i16f("Duty", "", 1000.0, 3),
        ],
    ),
    status(
        14,
        "STATUS_2",
        8,
        &[i32f("Zużyte", "Ah", 10_000.0, 4), i32f("Odzyskane", "Ah", 10_000.0, 4)],
    ),
    status(
        15,
        "STATUS_3",
        8,
        &[i32f("Zużyte", "Wh", 10_000.0, 4), i32f("Odzyskane", "Wh", 10_000.0, 4)],
    ),
    status(
        16,
        "STATUS_4",
        8,
        &[
            i16f("Temp. FET", "°C", 10.0, 1),
            i16f("Temp. silnika", "°C", 10.0, 1),
            i16f("Prąd wej.", "A", 10.0, 1),
            i16f("Pozycja PID", "°", 50.0, 2),
        ],
    ),
    status(27, "STATUS_5", 6, &[i32f("Tachometr", "EREV", 6.0, 2), i16f("Napięcie", "V", 10.0, 1)]),
    status(
        28,
        "STATUS_6",
        8,
        &[
            i16f("ADC1", "V", 1000.0, 3),
            i16f("ADC2", "V", 1000.0, 3),
            i16f("ADC3", "V", 1000.0, 3),
            i16f("PPM", "", 1000.0, 3),
        ],
    ),
    // 64-bit on the wire; the limit only keeps the form usable.
    status(29, "STATUS_7", 8, &[real("Pozycja dokładna", "°", -1e9, 1e9, 4)]),
    status(
        30,
        "STATUS_8",
        8,
        &[
            i16f("Waga A", "g", 10.0, 1),
            i16f("Waga B", "g", 10.0, 1),
            i16f("Waga C", "g", 10.0, 1),
            real("pH", "", 0.0, 25.5, 1),
            real("Odległość", "cm", 0.0, 255.0, 0),
        ],
    ),
    status(
        31,
        "STATUS_9",
        8,
        &[
            real("Napięcie", "V", 0.0, 65.535, 3),
            i16f("Prąd", "A", 1000.0, 3),
            real("Temp.", "°C", -128.0, 127.0, 0),
            real("Naładowanie", "%", 0.0, 100.0, 0),
            int("Status baterii", "", 0.0, 255.0),
            flags(
                "Hotswap",
                255.0,
                &["master", "slaveA", "slaveB", "drive_stop", "gpio1", "gpio2", "gpio3", "gpio4"],
            ),
        ],
    ),
    status(
        32,
        "STATUS_10",
        3,
        &[
            choice(
                "Komunikacja",
                &["Created", "Opening", "Opened", "Closing", "Closed", "Faulted"],
            ),
            flags(
                "Tryb",
                2047.0,
                &[
                    "ESTOP",
                    "STOP",
                    "CONFIG",
                    "DRIVE",
                    "ROBOTIC_ARM",
                    "DEEP_SAMPLER",
                    "SURFACE_SAMPLER",
                    "DRIVE_AUTONOMY",
                    "ROBOTIC_ARM_AUTONOMY",
                    "DEEP_SAMPLER_AUTONOMY",
                    "SURFACE_SAMPLER_AUTONOMY",
                ],
            ),
        ],
    ),
    status(
        35,
        "MUX_STATUS",
        7,
        &[
            STATE,
            MODE,
            POWER,
            BAND,
            int("Kanał", "", 0.0, 7.0),
            int("Kamera", "", 0.0, 255.0),
            i16f("Temp. VTX", "°C", 10.0, 1),
            i16f("Temp. płytki", "°C", 10.0, 1),
        ],
    ),
    status(
        41,
        "STATUS_11",
        8,
        &[
            i16f("Pozycja", "°", 10.0, 1),
            real("Prędkość", "ERPM", -327_670.0, 327_670.0, 0),
            i16f("Prąd", "A", 100.0, 2),
            real("Temp. silnika", "°C", -128.0, 127.0, 0),
            choice(
                "Błąd",
                &[
                    "OK",
                    "przegrzanie",
                    "za duży prąd",
                    "za wysokie napięcie",
                    "za niskie napięcie",
                    "enkoder",
                    "przegrzanie MOSFET",
                    "utyk",
                ],
            ),
        ],
    ),
    status(
        42,
        "STATUS_12",
        8,
        &[
            real("W", "", -1.0, 1.0, 4),
            real("X", "", -1.0, 1.0, 4),
            real("Y", "", -1.0, 1.0, 4),
            real("Z", "", -1.0, 1.0, 4),
        ],
    ),
];

const STATE: Field = choice("Zasilanie", &["wył.", "wł."]);
const MODE: Field = choice("Tryb", &["wszystkie wył.", "wybrana", "sąsiednie", "wszystkie wł."]);
const POWER: Field = choice("Moc", &["25 mW", "200 mW", "400 mW", "800 mW"]);
const BAND: Field = choice("Pasmo", &["A", "B", "F", "R"]);

pub fn message(command: u8) -> Option<&'static Message> {
    MESSAGES.iter().find(|m| m.command == command)
}

impl Field {
    /// Numbers can be charted; choices and flags cannot.
    pub fn is_numeric(&self) -> bool {
        matches!(self.kind, Kind::Real(_) | Kind::Int)
    }

    pub fn format(&self, value: f64) -> String {
        let text = match self.kind {
            Kind::Real(decimals) => format!("{value:.decimals$}"),
            Kind::Int => format!("{value:.0}"),
            Kind::Choice(options) => match options.get(value as usize) {
                Some(name) => (*name).to_owned(),
                None => format!("nieznane ({value:.0})"),
            },
            Kind::Flags(bits) => {
                let raw = value as u32;
                let mut names: Vec<String> = (0..32)
                    .filter(|bit| raw & (1 << bit) != 0)
                    .map(|bit| match bits.get(bit as usize) {
                        Some(name) => (*name).to_owned(),
                        None => format!("bit{bit}"),
                    })
                    .collect();
                if names.is_empty() {
                    names.push("brak".into());
                }
                names.join(" | ")
            }
        };
        if self.unit.is_empty() { text } else { format!("{text} {}", self.unit) }
    }
}

/// The libVescCan view of a CAN header: `command << 8 | vesc_id`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    pub command: u8,
    pub vesc_id: u8,
}

impl Header {
    /// `None` if the frame cannot be a libVescCan frame at all.
    pub fn of(frame: &CanFrame) -> Option<Self> {
        (frame.extended && !frame.rtr && frame.id <= 0xFFFF)
            .then_some(Self { command: (frame.id >> 8) as u8, vesc_id: frame.id as u8 })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Decoded {
    /// Not a libVescCan frame: standard ID, remote frame or ID above 0xFFFF.
    Foreign,
    Unknown(Header),
    BadLength {
        header: Header,
        message: &'static Message,
        got: u8,
    },
    Ok {
        header: Header,
        message: &'static Message,
        values: Vec<f64>,
        extra_bytes: u8,
    },
}

impl PartialEq for Message {
    fn eq(&self, other: &Self) -> bool {
        self.command == other.command
    }
}

pub fn decode(frame: &CanFrame) -> Decoded {
    let Some(header) = Header::of(frame) else { return Decoded::Foreign };
    let Some(message) = message(header.command) else { return Decoded::Unknown(header) };

    // Devices may append reserved bytes to a status (VESC firmware pads
    // STATUS_5 to 8). Commands must match exactly, because stock VESC reuses
    // IDs 5 and 6 for its fragmented transport, which is always longer.
    let fits = frame.dlc == message.len || (message.is_status && frame.dlc > message.len);
    if !fits {
        return Decoded::BadLength { header, message, got: frame.dlc };
    }

    let mut out = [0.0; MAX_FIELDS];
    // SAFETY: `padded` is 8 bytes and `out` holds MAX_FIELDS doubles, which is
    // what the bridge documents; it keeps no pointers.
    let count = unsafe {
        vcs_decode(
            header.command,
            header.vesc_id,
            frame.padded().as_ptr(),
            message.len,
            out.as_mut_ptr(),
        )
    };
    if count != message.fields.len() as i32 {
        return Decoded::Unknown(header);
    }
    Decoded::Ok {
        header,
        message,
        values: out[..message.fields.len()].to_vec(),
        extra_bytes: frame.dlc - message.len,
    }
}

pub fn encode(message: &Message, vesc_id: u8, values: &[f64]) -> Result<CanFrame, String> {
    if values.len() != message.fields.len() {
        return Err("Nieprawidłowa liczba pól".into());
    }
    let mut input = [0.0; MAX_FIELDS];
    for ((field, value), slot) in message.fields.iter().zip(values).zip(&mut input) {
        if !value.is_finite() || *value < field.min || *value > field.max {
            return Err(format!(
                "{}: dozwolony zakres to {} … {}",
                field.label, field.min, field.max
            ));
        }
        if !matches!(field.kind, Kind::Real(_)) && value.fract() != 0.0 {
            return Err(format!("{}: wymagana liczba całkowita", field.label));
        }
        *slot = *value;
    }
    let mut data = [0u8; 8];
    // SAFETY: both buffers have the 8 elements the bridge documents, and every
    // value was range-checked above.
    let len = unsafe { vcs_encode(message.command, vesc_id, input.as_ptr(), data.as_mut_ptr()) };
    if len != i32::from(message.len) {
        return Err("libVescCan nie zakodowało tej ramki".into());
    }
    CanFrame::data(
        u32::from(message.command) << 8 | u32::from(vesc_id),
        true,
        &data[..len as usize],
    )
}

impl Decoded {
    pub fn name(&self) -> String {
        match self {
            Self::Foreign => "—".into(),
            Self::Unknown(header) => format!("nieznana komenda {}", header.command),
            Self::BadLength { message, .. } | Self::Ok { message, .. } => message.name.into(),
        }
    }

    /// One line with every decoded value, or the reason there are none.
    pub fn summary(&self) -> String {
        match self {
            Self::Foreign => "ramka spoza libVescCan".into(),
            Self::Unknown(_) => "brak definicji w libVescCan".into(),
            Self::BadLength { message, got, .. } => {
                format!("zła długość: {got} B, oczekiwano {} B", message.len)
            }
            Self::Ok { message, values, extra_bytes, .. } => {
                let mut parts: Vec<String> = message
                    .fields
                    .iter()
                    .zip(values)
                    .map(|(field, value)| format!("{}: {}", field.label, field.format(*value)))
                    .collect();
                if *extra_bytes > 0 {
                    parts.push(format!("(+{extra_bytes} B zapasu)"));
                }
                parts.join("   ")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(frame: &CanFrame) -> Vec<f64> {
        match decode(frame) {
            Decoded::Ok { values, .. } => values,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn readme_example_set_current() {
        let frame = encode(message(1).unwrap(), 23, &[51.0]).unwrap();
        assert_eq!((frame.id, frame.extended), (0x0117, true));
        assert_eq!(frame.payload(), [0x00, 0x00, 0xC7, 0x38]);
    }

    #[test]
    fn golden_bytes() {
        // (command, values, payload): computed by hand from the scale tables.
        let cases: &[(u8, &[f64], &[u8])] = &[
            (1, &[-1.0], &[0xFF, 0xFF, 0xFC, 0x18]),
            (6, &[90.0, -1000.0, 500_000.0], &[0x00, 0x0D, 0xBB, 0xA0, 0xFF, 0x9C, 0xC3, 0x50]),
            (9, &[-1000.0, 2.5, 0.5], &[0xFF, 0xFF, 0xFC, 0x18, 0x00, 0x19, 0x01, 0xF4]),
            (29, &[-1.0], &[0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xF0, 0xBD, 0xC0]),
            (31, &[48.0, -2.0, -5.0, 80.0, 0.0, 9.0], &[0xBB, 0x80, 0xF8, 0x30, 0xFB, 80, 0, 9]),
            (32, &[2.0, 1025.0], &[2, 0x04, 0x01]),
            (33, &[1.0, 2.0, 3.0, 1.0, 5.0], &[0b0000_0101, 0b0101_0111]),
        ];
        for (command, input, payload) in cases {
            let frame = encode(message(*command).unwrap(), 7, input).unwrap();
            assert_eq!(frame.payload(), *payload, "command {command}");
            for (got, want) in values(&frame).iter().zip(*input) {
                assert!((got - want).abs() < 1e-3, "command {command}: {got} != {want}");
            }
        }
    }

    /// Also proves that field counts, lengths and orders agree with the bridge.
    #[test]
    fn every_message_round_trips_across_its_range() {
        for message in MESSAGES {
            for position in [0.0, 0.3, 0.5, 0.8, 1.0] {
                let input: Vec<f64> = message
                    .fields
                    .iter()
                    .enumerate()
                    .map(|(i, f)| {
                        // Different position per field, to catch swapped fields.
                        let t = if position == 0.0 || position == 1.0 {
                            position
                        } else {
                            (position + 0.13 * i as f64) % 1.0
                        };
                        let value = f.min + (f.max - f.min) * t;
                        if matches!(f.kind, Kind::Real(_)) { value } else { value.round() }
                    })
                    .collect();
                let frame = encode(message, 200, &input).unwrap();
                assert_eq!(frame.dlc, message.len);
                for ((got, want), field) in values(&frame).iter().zip(&input).zip(message.fields) {
                    let tolerance = match field.kind {
                        Kind::Real(_) => (field.max - field.min) / 200.0,
                        _ => 0.0,
                    };
                    assert!(
                        (got - want).abs() <= tolerance,
                        "{} {}: {got} != {want}",
                        message.name,
                        field.label
                    );
                }
            }
        }
    }

    #[test]
    fn command_ids_are_unique() {
        for (i, a) in MESSAGES.iter().enumerate() {
            assert!(MESSAGES[i + 1..].iter().all(|b| a.command != b.command));
        }
    }

    #[test]
    fn unsigned_fields_do_not_turn_negative() {
        let voltage = CanFrame::data(0x1F01, true, &[0xC3, 0x50, 0, 0, 0, 0, 0, 0]).unwrap();
        assert!((values(&voltage)[0] - 50.0).abs() < 1e-3);
        // 32.767 V and its neighbours sit on the signed boundary.
        for volts in [32.766, 32.767, 32.768, 32.769] {
            let frame = encode(message(31).unwrap(), 1, &[volts, 0., 0., 0., 0., 0.]).unwrap();
            assert!((values(&frame)[0] - volts).abs() < 0.0015, "{volts}");
        }
        // SET_POS_SPEED_LOOP acceleration and STATUS_10 control mode.
        let high = CanFrame::data(0x0601, true, &[0, 0, 0, 0, 0, 0, 0xFF, 0xFE]).unwrap();
        assert_eq!(values(&high)[2], 655_340.0);
        let mode = CanFrame::data(0x2001, true, &[0, 0x80, 0x01]).unwrap();
        assert_eq!(values(&mode)[1], f64::from(0x8001));
    }

    #[test]
    fn rejects_values_that_would_overflow() {
        let current = message(1).unwrap();
        for bad in [f64::NAN, f64::INFINITY, 1e9, -1e9] {
            assert!(encode(current, 1, &[bad]).is_err());
        }
        assert!(encode(message(34).unwrap(), 1, &[1.5]).is_err());
        assert!(encode(current, 1, &[]).is_err());
    }

    #[test]
    fn lengths_are_checked() {
        let padded = CanFrame::data(0x1B01, true, &[0, 0, 0, 6, 1, 0xE0, 0, 0]).unwrap();
        match decode(&padded) {
            Decoded::Ok { values, extra_bytes, .. } => {
                assert_eq!(extra_bytes, 2);
                assert!((values[0] - 1.0).abs() < 1e-6 && (values[1] - 48.0).abs() < 1e-6);
            }
            other => panic!("{other:?}"),
        }
        let short = CanFrame::data(0x0901, true, &[0; 7]).unwrap();
        assert!(matches!(decode(&short), Decoded::BadLength { got: 7, .. }));
        // VESC's CAN_PACKET_FILL_RX_BUFFER is not SET_ORIGIN.
        let fragment = CanFrame::data(0x0501, true, &[0; 8]).unwrap();
        assert!(matches!(decode(&fragment), Decoded::BadLength { .. }));
    }

    #[test]
    fn foreign_and_unknown_frames() {
        assert_eq!(decode(&CanFrame::data(0x123, false, &[0; 8]).unwrap()), Decoded::Foreign);
        assert_eq!(decode(&CanFrame::data(0x10901, true, &[0; 8]).unwrap()), Decoded::Foreign);
        assert_eq!(decode(&CanFrame::remote(0x901, true, 8).unwrap()), Decoded::Foreign);
        let unknown = CanFrame::data(0xFF01, true, &[]).unwrap();
        assert!(matches!(decode(&unknown), Decoded::Unknown(_)));
    }

    #[test]
    fn formats_enums_and_flags() {
        let error = message(41).unwrap().fields.last().unwrap();
        assert_eq!(error.format(7.0), "utyk");
        assert_eq!(error.format(99.0), "nieznane (99)");
        let mode = &message(32).unwrap().fields[1];
        assert_eq!(mode.format(0.0), "brak");
        assert_eq!(mode.format(9.0), "ESTOP | DRIVE");
        assert_eq!(mode.format(2048.0), "bit11");
    }
}
