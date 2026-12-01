//! Adapters and the worker thread that owns the one that is open.

mod demo;
mod gsusb;
mod slcan;

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, RecvTimeoutError, Sender, TryRecvError, bounded, unbounded};
use nusb::MaybeFuture;

use crate::frame::{CanFrame, Direction};

/// Indexes are the SLCAN `S` codes.
pub const BITRATES: &[u32] =
    &[10_000, 20_000, 50_000, 100_000, 125_000, 250_000, 500_000, 750_000, 1_000_000];
pub const MIN_PERIOD: Duration = Duration::from_millis(5);

/// Upper bound on how long the worker ignores commands from the UI.
const POLL: Duration = Duration::from_millis(5);
/// Several seconds of a fully loaded 1 Mbit/s bus.
const QUEUE: usize = 65_536;
/// Repeats of the same warning are reported at most this often.
const WARNING_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BusState {
    Active,
    Warning,
    Passive,
    BusOff,
}

#[derive(Debug, PartialEq)]
enum BusEvent {
    Rx(CanFrame),
    /// Confirmed by the adapter if it can confirm, otherwise handed over to it.
    Tx(CanFrame),
    State(BusState),
    Warning(String),
}

#[derive(Debug)]
enum SendError {
    /// The adapter's queue is full, usually because nothing acknowledges.
    Busy,
    Fatal(String),
}

/// An open adapter. Dropping it closes the channel. Errors are fatal.
trait Bus {
    /// Waits for traffic for at most about `timeout`.
    fn poll(&mut self, timeout: Duration, out: &mut Vec<BusEvent>) -> Result<(), String>;
    fn send(&mut self, frame: &CanFrame, out: &mut Vec<BusEvent>) -> Result<(), SendError>;
    /// Drops frames that the adapter has accepted but not transmitted yet.
    fn abort_tx(&mut self) -> Result<(), String> {
        Ok(())
    }
}

#[derive(Clone)]
pub enum Adapter {
    Demo,
    Slcan { port: String, description: String },
    GsUsb { device: Box<nusb::DeviceInfo> },
}

impl Adapter {
    /// Stable identity, used to remember the selection.
    pub fn key(&self) -> String {
        match self {
            Self::Demo => "demo".into(),
            Self::Slcan { port, .. } => format!("slcan:{port}"),
            Self::GsUsb { device } => format!(
                "gs_usb:{:04x}:{:04x}:{}",
                device.vendor_id(),
                device.product_id(),
                match device.serial_number() {
                    Some(serial) => serial.to_owned(),
                    None => format!("{}:{}", device.bus_id(), device.device_address()),
                }
            ),
        }
    }

    pub fn label(&self) -> String {
        match self {
            Self::Demo => "Demo (bez sprzętu)".into(),
            Self::Slcan { port, description } if description.is_empty() => {
                format!("SLCAN · {port}")
            }
            Self::Slcan { port, description } => format!("SLCAN · {port} · {description}"),
            Self::GsUsb { device } => {
                let name = device.product_string().unwrap_or("gs_usb");
                match device.serial_number() {
                    Some(serial) => format!("candleLight · {name} · {serial}"),
                    None => format!("candleLight · {name}"),
                }
            }
        }
    }

    fn open(&self, bitrate: u32, listen_only: bool) -> Result<Box<dyn Bus>, String> {
        match self {
            Self::Demo => Ok(Box::new(demo::Demo::new())),
            Self::Slcan { port, .. } => slcan::open(port, bitrate, listen_only),
            Self::GsUsb { device } => gsusb::open(device, bitrate, listen_only),
        }
    }
}

/// Lists adapters, best guesses first, and any problem met on the way.
/// Can take a while, so do not call it from the UI thread.
pub fn scan() -> (Vec<Adapter>, Option<String>) {
    let mut adapters = Vec::new();
    let mut errors = Vec::new();
    match nusb::list_devices().wait() {
        Ok(devices) => adapters.extend(
            devices
                .filter(gsusb::is_supported)
                .map(|device| Adapter::GsUsb { device: Box::new(device) }),
        ),
        Err(e) => errors.push(format!("Nie można odczytać listy USB: {e}")),
    }
    match serialport::available_ports() {
        Ok(ports) => {
            let mut ports: Vec<(bool, Adapter)> = ports
                .into_iter()
                // macOS lists every port twice; opening tty.* waits for carrier.
                .filter(|port| {
                    !port.port_name.starts_with("/dev/tty.") || !cfg!(target_os = "macos")
                })
                .map(|port| {
                    let (usb, description) = match port.port_type {
                        serialport::SerialPortType::UsbPort(usb) => (
                            true,
                            usb.product
                                .unwrap_or_else(|| format!("{:04X}:{:04X}", usb.vid, usb.pid)),
                        ),
                        _ => (false, String::new()),
                    };
                    (usb, Adapter::Slcan { port: port.port_name, description })
                })
                .collect();
            ports.sort_by_key(|(usb, adapter)| (!usb, adapter.key()));
            adapters.extend(ports.into_iter().map(|(_, adapter)| adapter));
        }
        Err(e) => errors.push(format!("Nie można odczytać listy portów: {e}")),
    }
    adapters.push(Adapter::Demo);
    (adapters, (!errors.is_empty()).then(|| errors.join("; ")))
}

pub enum Command {
    Send(CanFrame),
    /// Starts a cyclic job, or replaces the running job with the same ID.
    Start {
        job: u64,
        frame: CanFrame,
        period: Duration,
    },
    Stop(u64),
    StopAll,
}

#[derive(Debug)]
pub enum Event {
    Connected,
    Frame {
        at: Instant,
        direction: Direction,
        frame: CanFrame,
    },
    State(BusState),
    Warning(String),
    /// Always the last event. `Some` if the connection failed.
    Closed(Option<String>),
}

/// Handle to the worker thread. Dropping it closes the adapter and waits
/// briefly, so that the port is free again.
pub struct Connection {
    commands: Option<Sender<Command>>,
    events: Receiver<Event>,
    dropped: Arc<AtomicU64>,
}

impl Connection {
    pub fn open(adapter: Adapter, bitrate: u32, listen_only: bool) -> Self {
        Self::spawn(move || adapter.open(bitrate, listen_only), listen_only)
    }

    fn spawn(
        open: impl FnOnce() -> Result<Box<dyn Bus>, String> + Send + 'static,
        listen_only: bool,
    ) -> Self {
        let (commands, command_rx) = unbounded();
        let (event_tx, events) = bounded(QUEUE);
        let dropped = Arc::new(AtomicU64::new(0));
        let worker = Worker {
            commands: command_rx,
            events: event_tx,
            dropped: dropped.clone(),
            listen_only,
            jobs: HashMap::new(),
            warnings: HashMap::new(),
        };
        std::thread::Builder::new()
            .name("can".into())
            .spawn(move || worker.run(open))
            .expect("the system can start a thread");
        Self { commands: Some(commands), events, dropped }
    }

    pub fn send(&self, command: Command) {
        if let Some(commands) = &self.commands {
            let _ = commands.send(command);
        }
    }

    /// Starts closing; `Event::Closed` follows.
    pub fn close(&mut self) {
        self.commands = None;
    }

    pub fn is_closing(&self) -> bool {
        self.commands.is_none()
    }

    pub fn try_event(&self) -> Option<Event> {
        match self.events.try_recv() {
            Ok(event) => Some(event),
            Err(TryRecvError::Empty) => None,
            // Only after `Closed`, unless the worker panicked.
            Err(TryRecvError::Disconnected) => {
                Some(Event::Closed(Some("Wątek CAN zakończył się niespodziewanie".into())))
            }
        }
    }

    /// Received frames lost because the UI did not keep up.
    pub fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.close();
        let deadline = Instant::now() + Duration::from_secs(1);
        while !matches!(
            self.events.recv_deadline(deadline),
            Err(RecvTimeoutError::Disconnected | RecvTimeoutError::Timeout)
        ) {}
    }
}

struct Job {
    frame: CanFrame,
    period: Duration,
    due: Instant,
}

struct Worker {
    commands: Receiver<Command>,
    events: Sender<Event>,
    dropped: Arc<AtomicU64>,
    listen_only: bool,
    jobs: HashMap<u64, Job>,
    warnings: HashMap<String, Instant>,
}

impl Worker {
    fn run(mut self, open: impl FnOnce() -> Result<Box<dyn Bus>, String>) {
        let _timer = FineTimer::new();
        let result = open().and_then(|mut bus| {
            let _ = self.events.send(Event::Connected);
            self.serve(bus.as_mut())
            // `bus` is dropped, and so closed, before `Closed` is reported.
        });
        let _ = self.events.send(Event::Closed(result.err()));
    }

    fn serve(&mut self, bus: &mut dyn Bus) -> Result<(), String> {
        let mut out = Vec::new();
        loop {
            loop {
                match self.commands.try_recv() {
                    Ok(command) => self.execute(bus, command, &mut out)?,
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return bus.abort_tx(),
                }
            }
            self.send_due(bus, &mut out)?;
            self.report(&mut out);

            let now = Instant::now();
            let wait = self
                .jobs
                .values()
                .map(|job| job.due.saturating_duration_since(now))
                .fold(POLL, Duration::min);
            bus.poll(wait, &mut out)?;
            self.report(&mut out);
        }
    }

    fn execute(
        &mut self,
        bus: &mut dyn Bus,
        command: Command,
        out: &mut Vec<BusEvent>,
    ) -> Result<(), String> {
        match command {
            Command::Send(frame) => self.transmit(bus, &frame, out),
            Command::Start { job, frame, period } => {
                let period = period.max(MIN_PERIOD);
                let due = Instant::now();
                // Keep the phase of a running job whose contents change.
                let due = self.jobs.get(&job).map_or(due, |old| old.due.min(due + period));
                self.jobs.insert(job, Job { frame, period, due });
                Ok(())
            }
            Command::Stop(job) => {
                self.jobs.remove(&job);
                Ok(())
            }
            Command::StopAll => {
                self.jobs.clear();
                bus.abort_tx()
            }
        }
    }

    fn send_due(&mut self, bus: &mut dyn Bus, out: &mut Vec<BusEvent>) -> Result<(), String> {
        let now = Instant::now();
        let mut frames = Vec::new();
        for job in self.jobs.values_mut().filter(|job| job.due <= now) {
            frames.push(job.frame);
            job.due += job.period;
            if job.due <= now {
                // Fell behind: skip the missed slots instead of sending a burst.
                job.due = now + job.period;
            }
        }
        frames.iter().try_for_each(|frame| self.transmit(bus, frame, out))
    }

    fn transmit(
        &mut self,
        bus: &mut dyn Bus,
        frame: &CanFrame,
        out: &mut Vec<BusEvent>,
    ) -> Result<(), String> {
        if self.listen_only {
            out.push(BusEvent::Warning("Tryb nasłuchu: ramka nie została wysłana".into()));
            return Ok(());
        }
        match bus.send(frame, out) {
            Ok(()) => Ok(()),
            Err(SendError::Busy) => {
                out.push(BusEvent::Warning(
                    "Nie wysłano ramki: kolejka adaptera jest pełna. Brak ACK? Sprawdź bitrate, \
                     okablowanie, terminację i czy na magistrali jest drugi węzeł"
                        .into(),
                ));
                Ok(())
            }
            Err(SendError::Fatal(error)) => Err(error),
        }
    }

    fn report(&mut self, out: &mut Vec<BusEvent>) {
        let at = Instant::now();
        for event in out.drain(..) {
            let (direction, frame) = match event {
                BusEvent::Rx(frame) => (Direction::Rx, frame),
                BusEvent::Tx(frame) => (Direction::Tx, frame),
                BusEvent::State(state) => {
                    let _ = self.events.send(Event::State(state));
                    continue;
                }
                BusEvent::Warning(text) => {
                    let recent = |last: &Instant| at.duration_since(*last) < WARNING_INTERVAL;
                    if !self.warnings.get(&text).is_some_and(recent) {
                        self.warnings.insert(text.clone(), at);
                        let _ = self.events.send(Event::Warning(text));
                    }
                    continue;
                }
            };
            // Never block on frames: stalling here would also stall cyclic TX.
            if self.events.try_send(Event::Frame { at, direction, frame }).is_err() {
                self.dropped.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

/// Windows rounds timeouts up to about 16 ms unless asked for better, which
/// would be far too coarse for cyclic transmission.
struct FineTimer;

#[cfg(windows)]
#[link(name = "winmm")]
unsafe extern "system" {
    fn timeBeginPeriod(period: u32) -> u32;
    fn timeEndPeriod(period: u32) -> u32;
}

impl FineTimer {
    fn new() -> Self {
        #[cfg(windows)]
        // SAFETY: takes a plain integer; paired with timeEndPeriod in Drop.
        unsafe {
            timeBeginPeriod(1);
        }
        Self
    }
}

impl Drop for FineTimer {
    fn drop(&mut self) {
        #[cfg(windows)]
        // SAFETY: matches timeBeginPeriod in `new`.
        unsafe {
            timeEndPeriod(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Log {
        sent: Vec<(Instant, CanFrame)>,
        aborted: usize,
        closed: bool,
        busy: bool,
        fail: bool,
    }

    struct FakeBus(Arc<Mutex<Log>>);

    impl Bus for FakeBus {
        fn poll(&mut self, timeout: Duration, _: &mut Vec<BusEvent>) -> Result<(), String> {
            std::thread::sleep(timeout);
            if self.0.lock().unwrap().fail { Err("odłączono".into()) } else { Ok(()) }
        }
        fn send(&mut self, frame: &CanFrame, out: &mut Vec<BusEvent>) -> Result<(), SendError> {
            let mut log = self.0.lock().unwrap();
            if log.busy {
                return Err(SendError::Busy);
            }
            log.sent.push((Instant::now(), *frame));
            out.push(BusEvent::Tx(*frame));
            Ok(())
        }
        fn abort_tx(&mut self) -> Result<(), String> {
            self.0.lock().unwrap().aborted += 1;
            Ok(())
        }
    }

    impl Drop for FakeBus {
        fn drop(&mut self) {
            self.0.lock().unwrap().closed = true;
        }
    }

    fn connect(listen_only: bool) -> (Connection, Arc<Mutex<Log>>) {
        let log = Arc::new(Mutex::new(Log::default()));
        let bus = FakeBus(log.clone());
        (Connection::spawn(move || Ok(Box::new(bus)), listen_only), log)
    }

    fn frame(byte: u8) -> CanFrame {
        CanFrame::data(0x117, true, &[byte]).unwrap()
    }

    fn pause(ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }

    fn events(connection: &Connection) -> Vec<Event> {
        let mut events = Vec::new();
        while let Some(event) = connection.try_event() {
            let last = matches!(event, Event::Closed(_));
            events.push(event);
            if last {
                break;
            }
        }
        events
    }

    #[test]
    fn cyclic_jobs_keep_their_period_and_stop() {
        let (connection, log) = connect(false);
        let period = Duration::from_millis(20);
        connection.send(Command::Start { job: 1, frame: frame(1), period });
        pause(600);
        connection.send(Command::StopAll);
        pause(60);
        let count = {
            let log = log.lock().unwrap();
            assert_eq!(log.aborted, 1);
            log.sent.len()
        };
        // 31 in theory; leave room for a loaded machine.
        assert!((20..=32).contains(&count), "{count}");
        pause(80);
        assert_eq!(log.lock().unwrap().sent.len(), count, "nothing is sent after StopAll");
    }

    #[test]
    fn a_job_can_be_replaced_and_stopped_alone() {
        let (connection, log) = connect(false);
        let period = Duration::from_millis(10);
        connection.send(Command::Start { job: 1, frame: frame(1), period });
        connection.send(Command::Start { job: 2, frame: frame(2), period });
        pause(60);
        connection.send(Command::Start { job: 1, frame: frame(3), period });
        connection.send(Command::Stop(2));
        pause(40);
        log.lock().unwrap().sent.clear();
        pause(60);
        let log = log.lock().unwrap();
        assert!(!log.sent.is_empty());
        assert!(log.sent.iter().all(|(_, f)| *f == frame(3)));
    }

    #[test]
    fn listen_only_never_transmits() {
        let (connection, log) = connect(true);
        connection.send(Command::Send(frame(1)));
        let period = Duration::from_millis(5);
        connection.send(Command::Start { job: 1, frame: frame(2), period });
        pause(100);
        assert!(log.lock().unwrap().sent.is_empty());
        let warnings =
            events(&connection).iter().filter(|e| matches!(e, Event::Warning(_))).count();
        assert_eq!(warnings, 1, "repeated warnings are throttled");
    }

    #[test]
    fn a_full_adapter_queue_is_not_fatal() {
        let (connection, log) = connect(false);
        log.lock().unwrap().busy = true;
        connection.send(Command::Send(frame(1)));
        pause(50);
        assert!(events(&connection).iter().any(|e| matches!(e, Event::Warning(_))));
        log.lock().unwrap().busy = false;
        connection.send(Command::Send(frame(2)));
        pause(50);
        assert!(matches!(events(&connection)[..], [Event::Frame { direction: Direction::Tx, .. }]));
    }

    #[test]
    fn closing_stops_jobs_and_releases_the_adapter() {
        let (mut connection, log) = connect(false);
        let period = Duration::from_millis(5);
        connection.send(Command::Start { job: 1, frame: frame(1), period });
        pause(50);
        connection.close();
        pause(50);
        assert!(log.lock().unwrap().closed);
        assert!(matches!(events(&connection).last(), Some(Event::Closed(None))));

        let (connection, log) = connect(false);
        pause(30);
        drop(connection);
        assert!(log.lock().unwrap().closed, "drop waits for the adapter to close");
    }

    #[test]
    fn failures_are_reported() {
        let (connection, log) = connect(false);
        log.lock().unwrap().fail = true;
        pause(50);
        assert!(matches!(events(&connection).last(), Some(Event::Closed(Some(_)))));

        let connection = Connection::spawn(|| Err("nie ma portu".into()), false);
        pause(50);
        assert!(matches!(events(&connection)[..], [Event::Closed(Some(_))]));
    }

    #[test]
    fn the_queue_is_bounded() {
        struct Flood;
        impl Bus for Flood {
            fn poll(&mut self, _: Duration, out: &mut Vec<BusEvent>) -> Result<(), String> {
                out.extend((0..1000).map(|_| BusEvent::Rx(frame(0))));
                Ok(())
            }
            fn send(&mut self, _: &CanFrame, _: &mut Vec<BusEvent>) -> Result<(), SendError> {
                Ok(())
            }
        }
        let connection = Connection::spawn(|| Ok(Box::new(Flood)), false);
        let deadline = Instant::now() + Duration::from_secs(5);
        while connection.dropped() == 0 && Instant::now() < deadline {
            pause(5);
        }
        assert!(connection.dropped() > 0);
        assert!(connection.events.len() <= QUEUE);
    }

    #[test]
    fn demo_produces_decodable_traffic_and_follows_setpoints() {
        let connection = Connection::open(Adapter::Demo, 500_000, false);
        let rpm = crate::vesc::encode(crate::vesc::message(3, 23).unwrap(), 23, &[1234.0]).unwrap();
        connection.send(Command::Send(rpm));
        pause(700);
        let mut names = std::collections::BTreeSet::new();
        let mut followed = false;
        for event in events(&connection) {
            if let Event::Frame { frame, direction: Direction::Rx, .. } = event {
                let decoded = crate::vesc::decode(&frame);
                names.insert(decoded.name());
                if let crate::vesc::Decoded::Ok { header, values, .. } = decoded {
                    followed |= (header.command, header.vesc_id) == (9, 23) && values[0] == 1234.0;
                }
            }
        }
        for name in [
            "STATUS_1",
            "STATUS_4",
            "STATUS_5",
            "STATUS_9",
            "STATUS_11",
            "STATUS_12",
            "STATUS_13",
            "HEARTBEAT_STATUS",
        ] {
            assert!(names.contains(name), "{name} missing from {names:?}");
        }
        assert!(followed);
    }
}
