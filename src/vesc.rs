//! libVescCan messages: names, units and limits live here, while every byte is
//! encoded and decoded by the C library through `native/bridge.c`.

use crate::frame::CanFrame;
use crate::i18n::tr;
use crate::t;

unsafe extern "C" {
    fn vcs_decode(command: u8, id: u8, data: *const u8, len: u8, out: *mut f64) -> i32;
    fn vcs_encode(command: u8, id: u8, input: *const f64, data: *mut u8) -> i32;
}

pub const MAX_FIELDS: usize = 10;

/// VESC IDs with a known meaning of the frames that libVescCan leaves opaque.
/// Must match `native/bridge.c`.
pub const HOTSWAP: u8 = 0x92;
pub const ANALOG_MUX: u8 = 0xA0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// Decimal places to show.
    Real(usize),
    Int,
    /// A raw byte without a known meaning.
    Hex,
    /// Whole numbers up to `last`, apart from the listed values, which mean
    /// something else. That is why these cannot be charted. The last listed
    /// value means "no data" and is what a new form starts with.
    Coded {
        last: i16,
        special: &'static [(i16, &'static str)],
    },
    Choice(&'static [&'static str]),
    /// Name and meaning of each bit, from the lowest.
    Flags(Flags),
}

/// The meanings follow libVescCan's README. Do not add guesses: people set
/// devices up by them.
pub type Flags = &'static [(&'static str, &'static str)];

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
    /// The only VESC ID with this layout. It replaces the general one.
    pub device: Option<u8>,
    pub name: &'static str,
    pub len: u8,
    pub is_status: bool,
    /// Whether longer frames are wrong too. Always the case for commands.
    pub exact: bool,
    pub fields: &'static [Field],
    /// What the user has to know to read the values; may be empty.
    pub note: &'static str,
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

const fn hex(label: &'static str) -> Field {
    Field { label, unit: "", min: 0.0, max: 255.0, kind: Kind::Hex }
}

const fn flags(label: &'static str, max: f64, bits: Flags) -> Field {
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
    Message { command, device: None, name, len, is_status: false, exact: true, fields, note: "" }
}

const fn status(command: u8, name: &'static str, len: u8, fields: &'static [Field]) -> Message {
    Message { command, device: None, name, len, is_status: true, exact: false, fields, note: "" }
}

impl Message {
    const fn exact(mut self) -> Self {
        self.exact = true;
        self
    }

    const fn only_for(mut self, device: u8) -> Self {
        self.device = Some(device);
        self
    }

    const fn note(mut self, note: &'static str) -> Self {
        self.note = note;
        self
    }
}

pub const SET_POS: u8 = 4;
pub const SET_CONFIG: u8 = 103;

const OPAQUE: &str =
    "Znaczenie bajtów zależy od urządzenia. Dla tego VESC ID nie jest znane, więc są surowe.";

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
    command(34, "MUX_CAMSEL", 1, &[int("Kamera", "", 0.0, 255.0)]),
    command(SET_CONFIG, "SET_CONFIG", 2, &[hex("Bajt 0"), hex("Bajt 1")]).note(OPAQUE),
    command(
        SET_CONFIG,
        "SET_CONFIG",
        2,
        &[
            flags(
                "Sterowanie",
                31.0,
                &[
                    ("left_HS", "włącz lewe HS (bez AUTO)"),
                    ("center_HS", "włącz środkowe HS (bez AUTO)"),
                    ("right_HS", "włącz prawe HS (bez AUTO)"),
                    ("AUTO", "tryb automatyczny, pomija ręczne HS"),
                    ("GPIO1/S2", "stan wysoki, jeśli to wyjście"),
                ],
            ),
            flags(
                "Reset baterii",
                7.0,
                &[
                    ("lewa", "jedna próba resetu lewej baterii"),
                    ("środkowa", "jedna próba resetu środkowej baterii"),
                    ("prawa", "jedna próba resetu prawej baterii"),
                ],
            ),
            choice("eFuse (przyszłe)", &["wył.", "wł."]),
        ],
    )
    .only_for(HOTSWAP)
    .note(
        "Układ dla HotSwap. Z rezystorami AUTO pomija ręczne ustawienia HS, a bez AUTO nie ma \
         automatycznej kontroli baterii. Bez rezystorów wszystkie HS pozostają włączone. Reset \
         działa raz, przy zmianie bitu z 0 na 1, i nie gwarantuje usunięcia błędu. Żeby go \
         powtórzyć, najpierw wyślij 0.",
    ),
    command(SET_CONFIG, "SET_CONFIG", 2, &[STATE, MODE, POWER, BAND, int("Kanał", "", 0.0, 7.0)])
        .only_for(ANALOG_MUX)
        .note("Układ dla Analog MUX."),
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
            // The first four keep their old places, which saved chart
            // choices refer to.
            real("Napięcie", "V", 0.0, 25.5, 1),
            real("Prąd", "A", -131.072, 131.068, 3),
            real("Temp.", "°C", -128.0, 127.0, 0),
            real("Naładowanie", "%", 0.0, 100.0, 0),
            Field {
                label: "Czas do celu",
                unit: "min",
                min: 0.0,
                max: 255.0,
                kind: Kind::Coded {
                    last: 253,
                    special: &[(254, "co najmniej 254 min"), (255, "brak danych")],
                },
            },
            flags(
                "Stan baterii",
                255.0,
                &[
                    ("FD", "całkowicie rozładowana"),
                    ("FC", "całkowicie naładowana"),
                    ("DSG", "rozładowywanie lub spoczynek"),
                    ("LOW_REMAINING", "mało energii lub czasu (RCA lub RTA)"),
                    ("TCA", "alarm: zakończ ładowanie"),
                    ("TDA", "alarm: zakończ rozładowywanie"),
                    ("OTA", "alarm: za wysoka temperatura"),
                    ("OCA", "alarm: przeładowanie"),
                ],
            ),
            flags(
                "Zabezpieczenia",
                255.0,
                &[
                    ("za niskie napięcie", "CUV, CUVC"),
                    ("za wysokie napięcie", "COV, COVL, CHGV"),
                    ("za duży prąd rozładowania", "OCD1, OCD2, OCDL, AOLD, AOLDL"),
                    ("za duży prąd ładowania", "OCC1, OCC2, CHGC, PCHGC"),
                    ("zwarcie", "ASCC, ASCCL, ASCD, ASCDL"),
                    ("temperatura", "OTC, OTD, OTF, UTC, UTD"),
                    ("proces ładowania", "OC, PTO, CTO"),
                    ("trwała awaria", "OperationStatus.PF, bit 12"),
                ],
            ),
        ],
    )
    .exact()
    .note(
        "Prąd dodatni oznacza ładowanie. Czas do celu to czas do rozładowania, gdy jest flaga \
         DSG (także w spoczynku), a bez niej czas do naładowania.",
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
                    // libVescCan only names these.
                    ("ESTOP", "zatrzymanie awaryjne"),
                    ("STOP", "zatrzymanie"),
                    ("CONFIG", "konfiguracja"),
                    ("DRIVE", "jazda"),
                    ("ROBOTIC_ARM", "ramię robota"),
                    ("DEEP_SAMPLER", "próbnik głębinowy"),
                    ("SURFACE_SAMPLER", "próbnik powierzchniowy"),
                    ("DRIVE_AUTONOMY", "jazda, autonomia"),
                    ("ROBOTIC_ARM_AUTONOMY", "ramię, autonomia"),
                    ("DEEP_SAMPLER_AUTONOMY", "próbnik głębinowy, autonomia"),
                    ("SURFACE_SAMPLER_AUTONOMY", "próbnik pow., autonomia"),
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
    status(
        43,
        "STATUS_13",
        8,
        &[
            hex("Bajt 0"),
            hex("Bajt 1"),
            hex("Bajt 2"),
            hex("Bajt 3"),
            hex("Bajt 4"),
            hex("Bajt 5"),
            hex("Bajt 6"),
            hex("Bajt 7"),
        ],
    )
    .exact()
    .note(OPAQUE),
    status(
        43,
        "STATUS_13",
        8,
        &[
            flags("Stan HotSwap", 255.0, HOTSWAP_FLAGS),
            hex("Status eFuse"),
            Field {
                label: "Temp. rezystorów",
                unit: "°C",
                min: -128.0,
                max: 127.0,
                kind: Kind::Coded { last: 127, special: &[(-128, "brak danych")] },
            },
            battery_number("Nr lewej baterii"),
            battery_number("Nr środkowej baterii"),
            battery_number("Nr prawej baterii"),
            choice(
                "Sterownik",
                &[
                    "INIT",
                    "FIXED_ALL_ON",
                    "MANUAL",
                    "AUTO_PRECHARGE",
                    "AUTO_RUNNING",
                    "AUTO_NO_ELIGIBLE",
                ],
            ),
            choice("Lewa bateria", BATTERY_STATES),
            choice("Środkowa bateria", BATTERY_STATES),
            choice("Prawa bateria", BATTERY_STATES),
        ],
    )
    .only_for(HOTSWAP)
    .exact()
    .note(
        "Układ dla HotSwap. libVescCan nie określa jeszcze kodowania statusu eFuse, więc \
         ten bajt jest surowy.",
    ),
    status(235, "HEARTBEAT_STATUS", 2, &[HEALTH, RESET_REASON, hex("Bajt urządzenia")])
        .exact()
        .note("Znaczenie ostatniego bajtu zależy od urządzenia, więc jest surowy."),
    status(
        235,
        "HEARTBEAT_STATUS",
        2,
        &[HEALTH, RESET_REASON, flags("Stan HotSwap", 255.0, HOTSWAP_FLAGS)],
    )
    .only_for(HOTSWAP)
    .exact()
    .note("Układ dla HotSwap."),
];

const HEALTH: Field = flags(
    "Stan",
    31.0,
    &[
        ("OK", "działa poprawnie"),
        ("WARN", "ostrzeżenie"),
        ("ERR", "błąd"),
        ("SPI_ERR", "błąd SPI"),
        ("I2C_ERR", "błąd I2C"),
    ],
);
const RESET_REASON: Field =
    choice("Ostatni reset", &["NO_RESET", "WATCHDOG", "BROWNOUT", "SOFTWARE", "NRST_PIN"]);
const HOTSWAP_FLAGS: Flags = &[
    ("left_HS", "lewe HS włączone"),
    ("center_HS", "środkowe HS włączone"),
    ("right_HS", "prawe HS włączone"),
    ("AUTO", "tryb automatyczny aktywny"),
    ("S1", "stan wysoki na S1"),
    ("GPIO1/S2", "stan wysoki na GPIO1/S2"),
    ("RESISTORS_PRESENT", "rezystory wykryte przy starcie"),
    ("EFUSE_PRESENT", "eFuse wykryty przy starcie"),
];
const BATTERY_STATES: &[&str] = &[
    "UNKNOWN_NOT_ASSESSED",
    "UNAVAILABLE",
    "QUALIFYING",
    "ELIGIBLE",
    "WAITING_FOR_IDLE_CURRENT",
    "WAITING_FOR_VOLTAGE",
    "CONNECTED",
    "FAULTED",
    "PERMANENT_FAILURE",
];

const fn battery_number(label: &'static str) -> Field {
    let special: &[(i16, &str)] = &[(0, "zarezerwowane (0)"), (255, "brak danych")];
    Field { label, unit: "", min: 0.0, max: 255.0, kind: Kind::Coded { last: 15, special } }
}

const STATE: Field = choice("Zasilanie", &["wył.", "wł."]);
const MODE: Field = choice("Tryb", &["wszystkie wył.", "wybrana", "sąsiednie", "wszystkie wł."]);
const POWER: Field = choice("Moc", &["25 mW", "200 mW", "400 mW", "800 mW"]);
const BAND: Field = choice("Pasmo", &["A", "B", "F", "R"]);

/// The layout of a command for one device, or else the general one.
pub fn message(command: u8, vesc_id: u8) -> Option<&'static Message> {
    let find = |device| MESSAGES.iter().find(|m| m.command == command && m.device == device);
    find(Some(vesc_id)).or_else(|| find(None))
}

impl Field {
    /// What a new form starts with.
    pub fn initial(&self) -> f64 {
        match self.kind {
            // Not a measurement that nobody has made.
            Kind::Coded { special, .. } => special.last().map_or(self.max, |s| f64::from(s.0)),
            _ => 0f64.clamp(self.min, self.max),
        }
    }

    /// Numbers can be charted; codes, choices and flags cannot.
    pub fn is_numeric(&self) -> bool {
        matches!(self.kind, Kind::Real(_) | Kind::Int)
    }

    /// The label in the current language.
    pub fn name(&self) -> &'static str {
        tr(self.label)
    }

    pub fn format(&self, value: f64) -> String {
        let text = match self.kind {
            Kind::Real(decimals) => format!("{value:.decimals$}"),
            Kind::Int => format!("{value:.0}"),
            Kind::Hex => format!("0x{:02X}", value as u8),
            Kind::Coded { last, special } => {
                // These already say everything, so they get no unit.
                if let Some((_, text)) = special.iter().find(|(v, _)| f64::from(*v) == value) {
                    return tr(text).to_owned();
                }
                if value > f64::from(last) {
                    return t!("nieznane ({:.0})", "unknown ({:.0})", value);
                }
                format!("{value:.0}")
            }
            Kind::Choice(options) => match options.get(value as usize) {
                Some(name) => tr(name).to_owned(),
                None => t!("nieznane ({:.0})", "unknown ({:.0})", value),
            },
            Kind::Flags(bits) => {
                let names: Vec<_> = active_flags(bits, value).into_iter().map(|f| f.0).collect();
                names.join(" | ")
            }
        };
        if self.unit.is_empty() { text } else { format!("{text} {}", self.unit) }
    }
}

/// Name and meaning of every flag that is set. Never empty.
pub fn active_flags(bits: Flags, value: f64) -> Vec<(String, &'static str)> {
    let raw = value as u32;
    let mut active: Vec<_> = (0..32)
        .filter(|bit| raw & (1 << bit) != 0)
        .map(|bit| match bits.get(bit) {
            Some((name, meaning)) => (tr(name).to_owned(), tr(meaning)),
            None => (format!("bit{bit}"), tr("nieznana flaga")),
        })
        .collect();
    if active.is_empty() {
        active.push((tr("brak").into(), ""));
    }
    active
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
    /// The length is right, but libVescCan rejects the contents.
    Invalid {
        header: Header,
        message: &'static Message,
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
        (self.command, self.device) == (other.command, other.device)
    }
}

pub fn decode(frame: &CanFrame) -> Decoded {
    let Some(header) = Header::of(frame) else { return Decoded::Foreign };
    let Some(message) = message(header.command, header.vesc_id) else {
        return Decoded::Unknown(header);
    };

    // Devices may append reserved bytes to a status (VESC firmware pads
    // STATUS_5 to 8), unless libVescCan itself insists on the length. Commands
    // must match exactly, because stock VESC reuses IDs 5 and 6 for its
    // fragmented transport, which is always longer.
    let fits = frame.dlc == message.len || (!message.exact && frame.dlc > message.len);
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
        return Decoded::Invalid { header, message };
    }
    Decoded::Ok {
        header,
        message,
        values: out[..message.fields.len()].to_vec(),
        extra_bytes: frame.dlc - message.len,
    }
}

/// Motor commands whose zero stops driving the motor. SET_POS is left out,
/// because zero is a position the motor would move to.
const STOPPABLE: [u8; 8] = [0, 1, 2, 3, 10, 11, 12, 13];

/// The same command with zero, for a frame that drives a motor.
pub fn zero_of(frame: &CanFrame) -> Option<CanFrame> {
    match decode(frame) {
        Decoded::Ok { header, message, .. }
            if !message.is_status && STOPPABLE.contains(&message.command) =>
        {
            encode(message, header.vesc_id, &[0.0]).ok()
        }
        _ => None,
    }
}

/// Values between `from` and `to`. Only numbers change gradually; choices
/// and flags take the target at once.
pub fn between(message: &Message, from: &[f64], to: &[f64], part: f64) -> Vec<f64> {
    let part = part.clamp(0.0, 1.0);
    message
        .fields
        .iter()
        .zip(from.iter().zip(to))
        .map(|(field, (&from, &to))| match field.kind {
            Kind::Real(_) => from + (to - from) * part,
            Kind::Int => (from + (to - from) * part).round(),
            _ => to,
        })
        .collect()
}

pub fn encode(message: &Message, vesc_id: u8, values: &[f64]) -> Result<CanFrame, String> {
    // The bridge picks the layout by VESC ID, so it must be the same one here.
    if self::message(message.command, vesc_id) != Some(message) {
        return Err(tr("Ten układ ramki nie pasuje do VESC ID").into());
    }
    if values.len() != message.fields.len() {
        return Err(tr("Nieprawidłowa liczba pól").into());
    }
    let mut input = [0.0; MAX_FIELDS];
    for ((field, value), slot) in message.fields.iter().zip(values).zip(&mut input) {
        if !value.is_finite() || *value < field.min || *value > field.max {
            return Err(t!(
                "{}: dozwolony zakres to {} … {}",
                "{}: the allowed range is {} … {}",
                field.name(),
                field.min,
                field.max
            ));
        }
        if !matches!(field.kind, Kind::Real(_)) && value.fract() != 0.0 {
            return Err(t!(
                "{}: wymagana liczba całkowita",
                "{}: a whole number is required",
                field.name()
            ));
        }
        *slot = *value;
    }
    let mut data = [0u8; 8];
    // SAFETY: the buffers have the MAX_FIELDS and 8 elements the bridge
    // documents, and every value was range-checked above.
    let len = unsafe { vcs_encode(message.command, vesc_id, input.as_ptr(), data.as_mut_ptr()) };
    if len != i32::from(message.len) {
        return Err(tr("libVescCan nie zakodowało tej ramki").into());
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
            Self::BadLength { message, .. }
            | Self::Invalid { message, .. }
            | Self::Ok { message, .. } => message.name.into(),
        }
    }

    /// One line with every decoded value, or the reason there are none.
    pub fn summary(&self) -> String {
        match self {
            Self::Foreign => tr("ramka spoza libVescCan").into(),
            Self::Unknown(_) => tr("brak definicji w libVescCan").into(),
            Self::BadLength { message, got, .. } => t!(
                "zła długość: {} B, oczekiwano {} B",
                "wrong length: {} B, expected {} B",
                got,
                message.len
            ),
            Self::Invalid { .. } => tr("libVescCan odrzuca zawartość tej ramki").into(),
            Self::Ok { message, values, extra_bytes, .. } => {
                let mut parts: Vec<String> = message
                    .fields
                    .iter()
                    .zip(values)
                    .map(|(field, value)| format!("{}: {}", field.name(), field.format(*value)))
                    .collect();
                if *extra_bytes > 0 {
                    parts.push(t!("(+{} B zapasu)", "(+{} B spare)", extra_bytes));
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
        let frame = encode(message(1, 23).unwrap(), 23, &[51.0]).unwrap();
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
            (32, &[2.0, 1025.0], &[2, 0x04, 0x01]),
            (103, &[18.0, 255.0], &[0x12, 0xFF]),
            (43, &[0., 1., 2., 3., 4., 5., 6., 255.], &[0, 1, 2, 3, 4, 5, 6, 255]),
            (235, &[19.0, 4.0, 90.0], &[0b1001_0011, 0x5A]),
        ];
        for (command, input, payload) in cases {
            let frame = encode(message(*command, 7).unwrap(), 7, input).unwrap();
            assert_eq!(frame.payload(), *payload, "command {command}");
            for (got, want) in values(&frame).iter().zip(*input) {
                assert!((got - want).abs() < 1e-3, "command {command}: {got} != {want}");
            }
        }
    }

    /// The rounding and truncation come from libVescCan's own test.
    #[test]
    fn battery_status_matches_libvesccan() {
        let status = message(31, 0x90).unwrap();
        let input = [23.64, -5.0, -12.8, 67.9, 255.0, 255.0, 165.0];
        let frame = encode(status, 0x90, &input).unwrap();
        assert_eq!(frame.id, 0x1F90);
        assert_eq!(frame.payload(), [236, 67, 0xFB, 0x1E, 0xF4, 255, 255, 165]);
        let got = values(&frame);
        for (got, want) in got.iter().zip([23.6, -5.0, -12.0, 67.0, 255.0, 255.0, 165.0]) {
            assert!((got - want).abs() < 1e-5, "{got} != {want}");
        }
        // The most negative current is valid too.
        let lowest = CanFrame::data(0x1F91, true, &[255, 100, 0x80, 0, 0x80, 0, 0, 0]).unwrap();
        let got = values(&lowest);
        assert!((got[0] - 25.5).abs() < 1e-5 && (got[1] + 131.072).abs() < 1e-5);
        assert_eq!(encode(status, 0x91, &[25.5, -131.072, -128., 100., 0., 0., 0.]), Ok(lowest));
        let highest = CanFrame::data(0x1F91, true, &[0, 0, 0x7F, 0xFF, 0, 0, 0, 0]).unwrap();
        assert_eq!(encode(status, 0x91, &[0., 131.068, 0., 0., 0., 0., 0.]), Ok(highest));
    }

    /// libVescCan now only knows the HotSwap fields, and other devices must
    /// still get every byte through unchanged.
    #[test]
    fn other_devices_keep_raw_status_13_bytes() {
        let layout = message(43, 0x91).unwrap();
        for byte in 0..=255u8 {
            let payload = [byte, !byte, byte, 3, byte, 0, byte, !byte];
            let input: Vec<f64> = payload.iter().map(|&b| f64::from(b)).collect();
            let frame = encode(layout, 0x91, &input).unwrap();
            assert_eq!(frame.payload(), payload);
            assert_eq!(values(&frame), input);
        }
        // A reserved reset reason is shown as unknown, not rejected.
        let heartbeat = CanFrame::data(0xEB5A, true, &[0xE1, 0x42]).unwrap();
        assert_eq!(values(&heartbeat), [1., 7., 66.]);
    }

    #[test]
    fn motor_commands_have_a_zero() {
        let zero = |command, id| {
            let message = message(command, id).unwrap();
            zero_of(&encode(message, id, &[0.5]).unwrap()).map(|f| (f.id, f.payload().to_vec()))
        };
        for command in STOPPABLE {
            assert_eq!(zero(command, 7), Some((u32::from(command) << 8 | 7, vec![0; 4])));
        }
        assert_eq!(zero(SET_POS, 7), None);
        let status = encode(message(31, 0x90).unwrap(), 0x90, &[1., 0., 0., 0., 0., 0., 0.]);
        assert_eq!(zero_of(&status.unwrap()), None);
        assert_eq!(zero_of(&CanFrame::data(0x107, false, &[1, 2, 3, 4]).unwrap()), None);
    }

    #[test]
    fn ramps_change_only_numbers() {
        let rpm = message(3, 1).unwrap();
        assert_eq!(between(rpm, &[0.0], &[1002.0], 0.5), [501.0]);
        let current = message(1, 1).unwrap();
        assert_eq!(between(current, &[10.0], &[-10.0], 0.25), [5.0]);
        assert_eq!(between(current, &[10.0], &[-10.0], 7.0), [-10.0]);
        let origin = message(5, 1).unwrap();
        assert_eq!(between(origin, &[0.0], &[1.0], 0.1), [1.0]);
    }

    #[test]
    fn impossible_contents_are_not_an_unknown_command() {
        let frame = CanFrame::data(0x1F90, true, &[0, 101, 0, 0, 0, 0, 0, 0]).unwrap();
        let decoded = decode(&frame);
        assert!(matches!(decoded, Decoded::Invalid { .. }));
        assert_eq!(decoded.name(), "STATUS_9");
    }

    #[test]
    fn layout_depends_on_the_device() {
        let payload = |id, input: &[f64]| {
            let frame = encode(message(103, id).unwrap(), id, input).unwrap();
            assert_eq!(values(&frame), input);
            (frame.id, frame.payload().to_vec())
        };
        // AUTO and S2, reset of the left and right battery.
        assert_eq!(payload(HOTSWAP, &[24., 5., 1.]), (0x6792, vec![0b1011_1000, 1]));
        assert_eq!(
            payload(ANALOG_MUX, &[1., 2., 3., 1., 5.]),
            (0x67A0, vec![0b0000_0101, 0b0101_0111])
        );
        assert_eq!(payload(0x91, &[24., 5.]), (0x6791, vec![24, 5]));

        let state = CanFrame::data(0x2B92, true, &[0x49, 7, 0xFE, 1, 255, 0, 0x84, 0xF3]).unwrap();
        assert_eq!(values(&state), [73., 7., -2., 1., 255., 0., 4., 8., 3., 15.]);
        let text = decode(&state).summary();
        for part in [
            "left_HS | AUTO | RESISTORS_PRESENT",
            "Temp. rezystorów: -2 °C",
            "Nr lewej baterii: 1 ",
            "Nr środkowej baterii: brak danych",
            "Nr prawej baterii: zarezerwowane (0)",
            "Sterownik: AUTO_RUNNING",
            "Lewa bateria: PERMANENT_FAILURE",
            "Środkowa bateria: ELIGIBLE",
            "Prawa bateria: nieznane (15)",
        ] {
            assert!(text.contains(part), "{part} missing from {text}");
        }
        let encoded = encode(
            message(43, HOTSWAP).unwrap(),
            HOTSWAP,
            &[73., 7., -128., 1., 255., 0., 4., 6., 3., 7.],
        );
        assert_eq!(encoded.unwrap().payload(), [0x49, 7, 0x80, 1, 255, 0, 0x64, 0x73]);
        let missing = CanFrame::data(0x2B92, true, &[0, 0, 0x80, 0, 0, 0, 0, 0]).unwrap();
        assert!(decode(&missing).summary().contains("Temp. rezystorów: brak danych"));
        let heartbeat = CanFrame::data(0xEB92, true, &[0b0100_0001, 0x09]).unwrap();
        let text = decode(&heartbeat).summary();
        assert!(text.contains("Stan: OK") && text.contains("BROWNOUT"), "{text}");
        assert!(text.contains("left_HS | AUTO"), "{text}");

        // A layout must not be sent to a device that would read it differently.
        assert!(encode(message(103, HOTSWAP).unwrap(), 1, &[8., 0., 0.]).is_err());
        assert!(encode(message(103, 1).unwrap(), HOTSWAP, &[8., 0.]).is_err());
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
                let frame = encode(message, message.device.unwrap_or(200), &input).unwrap();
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
    fn layouts_are_unique_and_agree_on_the_rest() {
        for (i, a) in MESSAGES.iter().enumerate() {
            assert!(a.fields.len() <= MAX_FIELDS);
            assert!(MESSAGES[i + 1..].iter().all(|b| a != b));
            let general = message(a.command, 200).unwrap();
            assert_eq!(
                (a.name, a.len, a.is_status, a.exact),
                (general.name, general.len, general.is_status, general.exact)
            );
        }
        assert!(message(33, 1).is_none(), "removed from libVescCan");
    }

    #[test]
    fn unsigned_fields_do_not_turn_negative() {
        // SET_POS_SPEED_LOOP acceleration and STATUS_10 control mode.
        let high = CanFrame::data(0x0601, true, &[0, 0, 0, 0, 0, 0, 0xFF, 0xFE]).unwrap();
        assert_eq!(values(&high)[2], 655_340.0);
        let mode = CanFrame::data(0x2001, true, &[0, 0x80, 0x01]).unwrap();
        assert_eq!(values(&mode)[1], f64::from(0x8001));
    }

    #[test]
    fn rejects_values_that_would_overflow() {
        let current = message(1, 1).unwrap();
        for bad in [f64::NAN, f64::INFINITY, 1e9, -1e9] {
            assert!(encode(current, 1, &[bad]).is_err());
        }
        assert!(encode(message(34, 1).unwrap(), 1, &[1.5]).is_err());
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
        // libVescCan accepts only one length for these, even for statuses.
        for (id, len) in [(0x1F90, 7), (0x2B92, 7), (0xEB92, 1), (0xEB92, 3), (0x6792, 3)] {
            let frame = CanFrame::data(id, true, &[0; 8][..len]).unwrap();
            assert!(matches!(decode(&frame), Decoded::BadLength { .. }), "{id:X} [{len}]");
        }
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
        let error = message(41, 1).unwrap().fields.last().unwrap();
        assert_eq!(error.format(7.0), "utyk");
        assert_eq!(error.format(99.0), "nieznane (99)");
        let mode = &message(32, 1).unwrap().fields[1];
        assert_eq!(mode.format(0.0), "brak");
        assert_eq!(mode.format(9.0), "ESTOP | DRIVE");
        assert_eq!(mode.format(2048.0), "bit11");
        for field in MESSAGES.iter().flat_map(|m| m.fields) {
            if let Kind::Flags(bits) = field.kind {
                assert_eq!(field.max, f64::from((1u32 << bits.len()) - 1), "{}", field.label);
                assert!(bits.iter().all(|(_, meaning)| !meaning.is_empty()));
                assert_eq!(active_flags(bits, 1.0), [(bits[0].0.to_owned(), bits[0].1)]);
            }
        }

        let minutes = &message(31, 1).unwrap().fields[4];
        assert!(!minutes.is_numeric(), "254 and 255 are not measurements");
        assert_eq!(minutes.initial(), 255.0);
        for (value, text) in
            [(253.0, "253 min"), (254.0, "co najmniej 254 min"), (255.0, "brak danych")]
        {
            assert_eq!(minutes.format(value), text);
        }
        let number = &message(43, HOTSWAP).unwrap().fields[3];
        assert_eq!(number.format(15.0), "15");
        assert_eq!(number.format(16.0), "nieznane (16)");
    }
}
