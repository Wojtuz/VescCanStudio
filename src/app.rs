use std::collections::HashSet;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use eframe::egui::{self, Align, Color32, RichText};
use egui_extras::{Column, TableBuilder, TableRow};
use serde::{Deserialize, Serialize};

use crate::can::{self, Adapter, BITRATES, BusState, Command, Connection, Event};
use crate::compose::{Composer, TxItem};
use crate::frame::{CanFrame, Direction};
use crate::history::History;
use crate::i18n::{self, tr};
use crate::inspector::{self, Action, ChartSettings, Subject};
use crate::recording::{self, Recorder};
use crate::store::{Filter, Folder, Group, Key, Record, Store};
use crate::t;
use crate::vesc::{self, Decoded};

const GREEN: Color32 = Color32::from_rgb(70, 200, 130);
const AMBER: Color32 = Color32::from_rgb(230, 170, 60);
const RED: Color32 = Color32::from_rgb(235, 95, 95);
const BLUE: Color32 = Color32::from_rgb(95, 165, 250);

const ROW: f32 = 20.0;
const ID_TITLE: &str = "VESC ID";
const REFRESH: Duration = Duration::from_millis(33);
/// Limits the work per pass, so a backlog cannot freeze the window.
const EVENTS_PER_PASS: usize = 20_000;
/// Between attempts to reconnect to an adapter that went away.
const RECONNECT_DELAY: Duration = Duration::from_secs(1);

type Scan = (Vec<Adapter>, Option<String>);

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    adapter: String,
    bitrate: u32,
    listen_only: bool,
    grouped: bool,
    /// Show the VESC ID column as 0xXX instead of decimal.
    vesc_id_hex: bool,
    charts: ChartSettings,
    composer: Composer,
    items: Vec<TxItem>,
    /// The transmit list shows decoded values instead of hex bytes.
    tx_values: bool,
    english: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            adapter: String::new(),
            bitrate: 500_000,
            listen_only: false,
            grouped: false,
            vesc_id_hex: false,
            charts: ChartSettings::default(),
            composer: Composer::default(),
            items: Vec::new(),
            tx_values: true,
            english: false,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Selection {
    Record(u64),
    Group(Key),
}

/// What a click on a table cell does.
#[derive(Clone, Copy)]
enum Target {
    Select(Selection, Record),
    ToggleIdFormat,
    Toggle(Node),
}

/// Part of the tree that can be collapsed: a device, or one of its folders.
type Node = (u8, Option<Folder>);

#[derive(Clone, Copy, PartialEq)]
enum Table {
    Raw,
    Tree,
}

enum TreeRow<'a> {
    /// With the number of kinds of frames, and of frames.
    Node(Node, usize, u64),
    Frame(&'a Group),
    /// One decoded value of a status, and the frame it comes from.
    Value(&'static str, String, &'a Group),
}

/// Frame rate and bus load over the last second.
struct Meter {
    since: Instant,
    frames: u64,
    bits: u64,
    rate: f64,
    load: f64,
}

pub struct App {
    settings: Settings,
    adapters: Vec<Adapter>,
    scan: Option<mpsc::Receiver<Scan>>,
    connection: Option<Connection>,
    connected: bool,
    /// Settings of the open connection; the form may have changed since.
    active_bitrate: u32,
    active_listen_only: bool,
    bus_state: BusState,
    /// Text, and whether it is an error rather than a warning.
    notice: Option<(String, bool)>,
    store: Store,
    /// What the tables show while the view is paused.
    paused: Option<Store>,
    filter: Filter,
    selection: Option<(Selection, Record)>,
    /// Values over time, for the charts.
    history: History,
    inspector_open: bool,
    /// Time range picked in the charts; `None` follows new data.
    zoom: Option<(f64, f64)>,
    /// Cells of both tables as last drawn, which is what the user clicks on.
    cells: [Vec<(egui::Rect, Target)>; 2],
    /// What was under the pointer when its button went down.
    pressed: Option<(Table, Target)>,
    /// Table that should scroll to the selection.
    reveal: Option<Table>,
    collapsed: HashSet<Node>,
    /// Transmit list item being edited in the form.
    editing: Option<u64>,
    meter: Meter,
    /// The connection broke and the program is trying to restore it.
    reconnect: Option<Reconnect>,
    /// Raw frames going to a file.
    recorder: Option<Recorder>,
}

struct Reconnect {
    next: Instant,
    attempts: u32,
    /// Why the connection broke.
    reason: String,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        // The status colours are chosen for a dark background.
        cc.egui_ctx.set_theme(egui::Theme::Dark);
        cc.egui_ctx.style_mut_of(egui::Theme::Dark, |style| {
            style.visuals.widgets.noninteractive.fg_stroke.color = Color32::from_gray(205);
        });
        let mut app = Self::with_settings(
            cc.storage.and_then(|s| eframe::get_value(s, eframe::APP_KEY)).unwrap_or_default(),
        );
        app.start_scan();
        app
    }

    fn with_settings(settings: Settings) -> Self {
        Self {
            active_bitrate: settings.bitrate,
            active_listen_only: settings.listen_only,
            history: History::new(settings.charts.seconds),
            inspector_open: false,
            zoom: None,
            settings,
            adapters: vec![Adapter::Demo],
            scan: None,
            connection: None,
            connected: false,
            bus_state: BusState::Active,
            notice: None,
            store: Store::default(),
            paused: None,
            filter: Filter::default(),
            selection: None,
            cells: Default::default(),
            pressed: None,
            reveal: None,
            collapsed: HashSet::new(),
            editing: None,
            reconnect: None,
            recorder: None,
            meter: Meter { since: Instant::now(), frames: 0, bits: 0, rate: 0.0, load: 0.0 },
        }
    }

    fn start_scan(&mut self) {
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || sender.send(can::scan()));
        self.scan = Some(receiver);
    }

    fn connect(&mut self) {
        let Some(adapter) = self.adapters.iter().find(|a| a.key() == self.settings.adapter) else {
            self.notice = Some((tr("Wybierz adapter z listy").into(), true));
            return;
        };
        let Settings { bitrate, listen_only, .. } = self.settings;
        if self.reconnect.is_none() {
            self.notice = None;
        }
        self.bus_state = BusState::Active;
        self.active_bitrate = bitrate;
        self.active_listen_only = listen_only;
        self.connection = Some(Connection::open(adapter.clone(), bitrate, listen_only));
    }

    fn can_transmit(&self) -> bool {
        self.connected
            && !self.active_listen_only
            && self.connection.as_ref().is_some_and(|c| !c.is_closing())
    }

    fn command(&self, command: Command) {
        if let Some(connection) = &self.connection {
            connection.send(command);
        }
    }

    fn stop_all(&mut self) {
        self.command(Command::StopAll);
        self.settings.items.iter_mut().for_each(|item| item.running = false);
    }

    /// Brings the worker in line with the item, after any change to it.
    fn sync_item(&mut self, index: usize) {
        let can_transmit = self.can_transmit();
        let item = &mut self.settings.items[index];
        let frame = item.composer.build();
        item.running &= can_transmit && frame.is_ok();
        let command = match frame {
            Ok(frame) if item.running => Command::Start {
                job: item.id,
                frame,
                period: Duration::from_millis(item.composer.period_ms.into()),
                ramp: item.composer.ramp(),
            },
            _ => Command::Stop(item.id),
        };
        self.command(command);
    }

    fn update_state(&mut self) {
        if let Some(Ok((adapters, error))) = self.scan.as_ref().map(|scan| scan.try_recv()) {
            self.scan = None;
            self.adapters = adapters;
            let present = self.adapters.iter().any(|a| a.key() == self.settings.adapter);
            if self.reconnect.is_some() {
                // Keep waiting for the same adapter, not another one.
                if present && self.connection.is_none() {
                    self.connect();
                }
            } else {
                if !present {
                    self.settings.adapter = self.adapters[0].key();
                }
                if let Some(error) = error {
                    self.notice = Some((error, true));
                }
            }
        }

        for _ in 0..EVENTS_PER_PASS {
            let Some(event) = self.connection.as_ref().and_then(Connection::try_event) else {
                break;
            };
            match event {
                Event::Connected => {
                    self.connected = true;
                    if let Some(reconnect) = self.reconnect.take() {
                        self.notice = Some((
                            t!(
                                "Połączenie z adapterem zresetowane ({}). Nadawanie zostało \
                                 zatrzymane, włącz je ponownie.",
                                "The connection to the adapter was reset ({}). Transmitting \
                                 has stopped; turn it on again.",
                                reconnect.reason
                            ),
                            false,
                        ));
                    }
                }
                Event::Frame { at, direction, frame } => {
                    if let Some(recorder) = &mut self.recorder
                        && let Err(error) = recorder.write(at, direction, &frame)
                    {
                        self.recording_failed(&error);
                    }
                    let record = self.store.push(at, direction, frame);
                    self.history.push(&record);
                }
                Event::State(state) => self.bus_state = state,
                Event::Warning(text) => self.notice = Some((text, false)),
                Event::Closed(error) => self.closed(error),
            }
        }

        if let Some(recorder) = &mut self.recorder
            && let Err(error) = recorder.flush_if_due()
        {
            self.recording_failed(&error);
        }

        if let Some(reconnect) = &mut self.reconnect
            && self.connection.is_none()
            && self.scan.is_none()
            && Instant::now() >= reconnect.next
        {
            reconnect.next = Instant::now() + RECONNECT_DELAY;
            reconnect.attempts += 1;
            self.start_scan();
        }

        self.history.expire();

        let elapsed = self.meter.since.elapsed().as_secs_f64();
        if elapsed >= 1.0 {
            let frames = self.store.rx + self.store.tx;
            let bits = self.store.bits;
            self.meter = Meter {
                since: Instant::now(),
                frames,
                bits,
                // Saturating, because clearing the history resets the counters.
                rate: frames.saturating_sub(self.meter.frames) as f64 / elapsed,
                load: bits.saturating_sub(self.meter.bits) as f64
                    / elapsed
                    / f64::from(self.active_bitrate),
            };
        }
    }

    fn recording_failed(&mut self, error: &std::io::Error) {
        self.recorder = None;
        let text = t!("Nagrywanie przerwane: {}", "Recording stopped: {}", error);
        self.notice = Some((text, true));
    }

    fn toggle_recording(&mut self) {
        match self.recorder.take() {
            Some(recorder) => {
                let frames = recorder.frames;
                self.notice = Some(match recorder.finish() {
                    Ok(path) => (
                        t!(
                            "Zapisano {} ramek w {}",
                            "Saved {} frames in {}",
                            frames,
                            path.display()
                        ),
                        false,
                    ),
                    Err(error) => {
                        (t!("Nagrywanie przerwane: {}", "Recording stopped: {}", error), true)
                    }
                });
                // So that the new recording can be played back.
                self.start_scan();
            }
            None => match Recorder::start(&recording::folder()) {
                Ok(recorder) => self.recorder = Some(recorder),
                Err(error) => {
                    let text = t!(
                        "Nie można rozpocząć nagrywania: {}",
                        "Cannot start recording: {}",
                        error
                    );
                    self.notice = Some((text, true));
                }
            },
        }
    }

    /// The worker has stopped, and with it every cyclic job.
    fn closed(&mut self, error: Option<String>) {
        let was_connected = std::mem::take(&mut self.connected);
        self.connection = None;
        self.settings.items.iter_mut().for_each(|item| item.running = false);
        let Some(error) = error else {
            // Closed on request.
            self.reconnect = None;
            return;
        };
        if was_connected {
            self.reconnect = Some(Reconnect {
                next: Instant::now() + RECONNECT_DELAY,
                attempts: 0,
                reason: error.clone(),
            });
        }
        if self.reconnect.is_none() {
            self.notice = Some((error, true));
            return;
        }
        let reason = self.reconnect.as_ref().map_or(error, |r| r.reason.clone());
        self.notice = Some((
            t!(
                "Przerwana komunikacja z adapterem: {}. Nadawanie zatrzymane. \
                 Program próbuje połączyć się ponownie.",
                "Communication with the adapter was lost: {}. Transmitting has stopped. \
                 The program is trying to reconnect.",
                reason
            ),
            true,
        ));
    }

    fn connection_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let idle = self.connection.is_none();
            // The adapter list gives way first, so that nothing can ever cover
            // the STOP button.
            let adapter_width = (ui.available_width() - 730.0).clamp(120.0, 320.0);
            ui.add_enabled_ui(idle, |ui| {
                let label =
                    |key: &str| self.adapters.iter().find(|a| a.key() == key).map(Adapter::label);
                let name = ui.label("Adapter").id;
                egui::ComboBox::from_id_salt("adapter")
                    .width(adapter_width)
                    .truncate()
                    .selected_text(
                        label(&self.settings.adapter)
                            .unwrap_or_else(|| tr("Wybierz adapter").into()),
                    )
                    .show_ui(ui, |ui| {
                        for adapter in &self.adapters {
                            let (key, label) = (adapter.key(), adapter.label());
                            ui.selectable_value(&mut self.settings.adapter, key, label);
                        }
                    })
                    .response
                    .labelled_by(name);
                let scanning = self.scan.is_some();
                if ui.add_enabled(!scanning, egui::Button::new(tr("Odśwież"))).clicked() {
                    self.start_scan();
                }
                let name = ui.label("Bitrate").id;
                egui::ComboBox::from_id_salt("bitrate")
                    .width(100.0)
                    .selected_text(format!("{} kbit/s", self.settings.bitrate / 1000))
                    .show_ui(ui, |ui| {
                        for &rate in BITRATES {
                            let text = format!("{} kbit/s", rate / 1000);
                            ui.selectable_value(&mut self.settings.bitrate, rate, text);
                        }
                    })
                    .response
                    .labelled_by(name);
                ui.checkbox(&mut self.settings.listen_only, tr("Tylko nasłuch"))
                    .on_hover_text(tr("Adapter nie nadaje i nie potwierdza ramek (ACK)"));
            });

            match &mut self.connection {
                None if self.reconnect.is_some() => {
                    if ui.button(tr("Przerwij ponowne łączenie")).clicked() {
                        self.reconnect = None;
                    }
                }
                None => {
                    if ui.button(RichText::new(tr("Połącz")).color(GREEN).strong()).clicked() {
                        self.connect();
                    }
                }
                Some(connection) => {
                    let enabled = !connection.is_closing();
                    if ui.add_enabled(enabled, egui::Button::new(tr("Rozłącz"))).clicked() {
                        connection.close();
                    }
                }
            }

            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                let running = self.settings.items.iter().filter(|item| item.running).count();
                let text = if running > 0 {
                    t!("STOP nadawania ({}) [Esc]", "STOP transmitting ({}) [Esc]", running)
                } else {
                    tr("STOP nadawania [Esc]").into()
                };
                let mut button = egui::Button::new(RichText::new(text).strong());
                if running > 0 {
                    button = button.fill(Color32::from_rgb(160, 40, 40));
                }
                let hint = tr("Zatrzymuje całe wysyłanie cykliczne. Potem raz wysyła zero \
                            (np. SET_CURRENT 0) do każdego silnika, któremu wysłano \
                            DUTY, CURRENT, BRAKE, RPM lub HANDBRAKE.");
                if ui.add(button).on_hover_text(tr(hint)).clicked() {
                    self.stop_all();
                }
                ui.add_space(8.0);
                // Right to left, so EN comes first.
                for (english, text) in [(true, "EN"), (false, "PL")] {
                    ui.selectable_value(&mut self.settings.english, english, text)
                        .on_hover_text(tr("Język programu"));
                }
            });
        });
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let (text, color) = match (&self.connection, self.connected) {
                (None, _) if self.reconnect.is_some() => (tr("ponowne łączenie…"), RED),
                (None, _) => (tr("rozłączono"), Color32::GRAY),
                (Some(c), _) if c.is_closing() => (tr("rozłączanie…"), AMBER),
                (Some(_), false) => (tr("łączenie…"), AMBER),
                (Some(_), true) => match self.bus_state {
                    BusState::Active if self.active_listen_only => (tr("nasłuch"), BLUE),
                    BusState::Active => (tr("połączono"), GREEN),
                    BusState::Warning => (tr("połączono, błędy na magistrali"), AMBER),
                    BusState::Passive => (tr("połączono, error passive"), AMBER),
                    BusState::BusOff => ("BUS OFF", RED),
                },
            };
            ui.colored_label(color, text);
            ui.separator();
            ui.label(format!("RX {}", self.store.rx));
            ui.separator();
            ui.label(format!("TX {}", self.store.tx));
            ui.separator();
            ui.label(t!("{:.0} ramek/s", "{:.0} frames/s", self.meter.rate));
            ui.separator();
            ui.label(t!(
                "obciążenie ok. {:.0}%",
                "bus load approx. {:.0}%",
                100.0 * self.meter.load
            ))
            .on_hover_text(tr("Szacunek bez bitów wypełniających (bit stuffing)"));
            let dropped = self.connection.as_ref().map_or(0, Connection::dropped);
            if dropped > 0 {
                ui.separator();
                ui.colored_label(RED, t!("utracone: {}", "lost: {}", dropped));
            }
            if let Some((text, is_error)) = &self.notice {
                ui.separator();
                let color = if *is_error { RED } else { AMBER };
                let dismiss = ui.small_button("OK").on_hover_text(tr("Ukryj komunikat")).clicked();
                ui.add(egui::Label::new(RichText::new(text).color(color)).truncate())
                    .on_hover_text(text);
                if dismiss {
                    self.notice = None;
                }
            }
        });
    }

    fn view_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label("RAW");
            ui.selectable_value(&mut self.settings.grouped, false, tr("Kolejno"));
            ui.selectable_value(&mut self.settings.grouped, true, tr("Według ID"));
            ui.separator();
            let name = ui.label(tr("Filtr")).id;
            ui.add(
                egui::TextEdit::singleline(&mut self.filter.text)
                    .hint_text(tr("ID hex lub nazwa ramki"))
                    .desired_width(160.0),
            )
            .labelled_by(name);
            ui.add(
                egui::TextEdit::singleline(&mut self.filter.vesc_id)
                    .hint_text("VESC ID")
                    .desired_width(75.0),
            )
            .labelled_by(name);
            for (direction, text) in
                [(None, "RX+TX"), (Some(Direction::Rx), "RX"), (Some(Direction::Tx), "TX")]
            {
                ui.selectable_value(&mut self.filter.direction, direction, text);
            }
            ui.separator();
            let mut paused = self.paused.is_some();
            if ui
                .toggle_value(&mut paused, tr("Pauza"))
                .on_hover_text(tr("Zatrzymuje widok. Ramki są dalej odbierane."))
                .clicked()
            {
                self.paused = paused.then(|| self.store.clone());
                self.history.set_paused(paused);
                self.zoom = None;
            }
            if ui.button(tr("Wyczyść")).clicked() {
                self.store.clear();
                self.history.clear();
                self.zoom = None;
                self.paused = self.paused.is_some().then(Store::default);
                self.selection = None;
            }
            ui.separator();
            let text = match &self.recorder {
                Some(r) => {
                    RichText::new(t!("Zakończ nagrywanie ({})", "Stop recording ({})", r.frames))
                        .color(RED)
                }
                None => RichText::new(tr("Nagrywaj")),
            };
            let hint = tr("Zapisuje wszystkie ramki RX i TX do pliku w formacie candump. \
                Nagranie można odtworzyć, wybierając je z listy adapterów.");
            if ui.button(text).on_hover_text(hint).clicked() {
                self.toggle_recording();
            }
            if ui
                .button(tr("Folder nagrań"))
                .on_hover_text(recording::folder().display().to_string())
                .clicked()
            {
                open_folder(&recording::folder());
            }
        });
        self.store.set_filter(&self.filter);
        if let Some(paused) = &mut self.paused {
            paused.set_filter(&self.filter);
        }
    }

    /// What the user has just clicked in the given table, if anything.
    ///
    /// New frames move the rows while the button is down, so an ordinary click
    /// would get lost or pick another frame. Remember what was there when it
    /// was pressed, and act on that once it turns out to be a click.
    fn clicked(&mut self, ui: &egui::Ui, table: Table) -> Option<Target> {
        let (pressed_at, released) = ui.input(|i| {
            let pos = i.pointer.primary_pressed().then(|| i.pointer.interact_pos());
            (pos.flatten(), i.pointer.primary_clicked())
        });
        let own = |pressed: &mut (Table, Target)| pressed.0 == table;
        if let Some(pos) = pressed_at {
            self.pressed.take_if(own);
            let cells = &self.cells[table as usize];
            if ui.ctx().layer_id_at(pos) == Some(ui.layer_id())
                && let Some((_, target)) = cells.iter().find(|(rect, _)| rect.contains(pos))
            {
                self.pressed = Some((table, *target));
            }
        }
        if released { self.pressed.take_if(own).map(|(_, target)| target) } else { None }
    }

    fn raw_section(&mut self, ui: &mut egui::Ui) {
        let clicked = self.clicked(ui, Table::Raw);
        let mut cells = Vec::new();
        let store = self.paused.as_ref().unwrap_or(&self.store);
        let grouped = self.settings.grouped;
        let groups = if grouped { store.groups() } else { Vec::new() };
        let rows = if grouped { groups.len() } else { store.len() };

        ui.horizontal(|ui| {
            ui.strong("RAW");
            ui.weak(format!("{rows}"));
        });

        let timing: &[(&str, f32)] = if grouped {
            &[(tr("Liczba"), 60.0), (tr("Okres ms"), 64.0)]
        } else {
            &[(tr("Czas s"), 76.0), ("Δ ms", 60.0)]
        };
        let content =
            &[("", 24.0), ("Header", 76.0), (tr("Typ"), 58.0), ("DLC", 32.0), ("Payload", 80.0)];
        let columns: Vec<_> = timing.iter().chain(content).copied().collect();

        let selected = self.selection;
        let mut table = table(ui, ("raw", grouped), &columns)
            .stick_to_bottom(!grouped && self.paused.is_none());
        if self.reveal == Some(Table::Raw) {
            self.reveal = None;
            let key = selected.map(|(_, record)| record.key());
            // Scrolling would stop the chronological view from following new frames.
            if let Some(row) = groups.iter().position(|group| Some(group.last.key()) == key) {
                table = table.scroll_to_row(row, Some(Align::Center));
            }
        }
        table
            .header(ROW, |mut header| {
                for (title, _) in &columns {
                    header_cell(&mut header, title);
                }
            })
            .body(|body| {
                body.rows(ROW, rows, |mut row| {
                    let index = row.index();
                    let (record, timing, selection) = if grouped {
                        let group = groups[index];
                        let timing = [group.count.to_string(), milliseconds(group.period)];
                        (&group.last, timing, Selection::Group(group.last.key()))
                    } else {
                        let Some(record) = store.row(index) else { return };
                        let timing = [format!("{:.4}", record.time), milliseconds(record.delta)];
                        (record, timing, Selection::Record(record.seq))
                    };
                    row.set_selected(match selected {
                        Some((Selection::Record(seq), _)) if !grouped => record.seq == seq,
                        Some((_, selected)) => record.key() == selected.key(),
                        None => false,
                    });
                    let mut cell = |text: RichText| {
                        let rect = text_cell(&mut row, text);
                        cells.push((rect, Target::Select(selection, *record)));
                    };
                    for text in timing {
                        cell(RichText::new(text).monospace().weak());
                    }
                    cell(direction(record.direction));
                    let frame = &record.frame;
                    cell(RichText::new(frame.id_hex()).monospace().strong());
                    cell(RichText::new(frame.kind()).weak());
                    cell(RichText::new(frame.dlc.to_string()).monospace());
                    cell(RichText::new(frame.payload_hex()).monospace());
                });
            });
        self.cells[Table::Raw as usize] = cells;
        if let Some(Target::Select(selection, record)) = clicked {
            self.select(selection, record, Table::Tree);
        }
    }

    /// libVescCan frames as a tree: device, then commands and statuses, then
    /// the frames themselves.
    fn tree_section(&mut self, ui: &mut egui::Ui) {
        let clicked = self.clicked(ui, Table::Tree);
        let mut cells = Vec::new();
        let selected = self.selection.map(|(_, record)| record.key());
        let reveal = self.reveal.take_if(|table| *table == Table::Tree).and(self.selection);
        if let Some((_, record)) = reveal
            && let Some(header) = vesc::Header::of(&record.frame)
        {
            self.collapsed.remove(&(header.vesc_id, None));
            self.collapsed.remove(&(header.vesc_id, Some(Folder::of(header))));
        }

        let store = self.paused.as_ref().unwrap_or(&self.store);
        let devices = store.devices();
        let mut rows = Vec::new();
        let node = |node, groups: &mut dyn Iterator<Item = &&Group>| {
            let (kinds, count) = groups.fold((0, 0), |(k, c), group| (k + 1, c + group.count));
            TreeRow::Node(node, kinds, count)
        };
        for (&id, folders) in &devices {
            rows.push(node((id, None), &mut folders.values().flatten()));
            if self.collapsed.contains(&(id, None)) {
                continue;
            }
            for (&folder, groups) in folders {
                rows.push(node((id, Some(folder)), &mut groups.iter()));
                if !self.collapsed.contains(&(id, Some(folder))) {
                    rows.extend(groups.iter().map(|group| TreeRow::Frame(group)));
                }
            }
            let mut values = Vec::new();
            for group in folders.get(&Folder::Status).into_iter().flatten() {
                if let Decoded::Ok { message, values: decoded, .. } =
                    vesc::decode(&group.last.frame)
                {
                    for (field, value) in message.fields.iter().zip(decoded) {
                        values.push(TreeRow::Value(field.name(), field.format(value), group));
                    }
                }
            }
            if !values.is_empty() {
                let data = (id, Some(Folder::Data));
                rows.push(TreeRow::Node(data, values.len(), 0));
                if !self.collapsed.contains(&data) {
                    rows.extend(values);
                }
            }
        }

        ui.horizontal(|ui| {
            ui.strong("libVescCan");
            ui.weak(t!("urządzenia: {}", "devices: {}", devices.len()));
            if !self.inspector_open {
                ui.weak(tr("· kliknij ramkę, aby zobaczyć wartości"));
            }
        });

        let columns = [
            (ID_TITLE, 56.0),
            (tr("Ramka"), 146.0),
            ("", 22.0),
            (tr("Liczba"), 50.0),
            (tr("Okres ms"), 60.0),
        ];
        // Values in Data start in the narrow column and are drawn over the next ones.
        let table_right = ui.max_rect().right();
        let mut overlay = Vec::new();
        let mut table = table(ui, "tree", &columns);
        if reveal.is_some()
            && let Some(row) = rows.iter().position(
                |row| matches!(row, TreeRow::Frame(group) if Some(group.last.key()) == selected),
            )
        {
            table = table.scroll_to_row(row, Some(Align::Center));
        }

        let id_hex = self.settings.vesc_id_hex;
        let mut toggle_id = matches!(clicked, Some(Target::ToggleIdFormat));
        table
            .header(ROW, |mut header| {
                for (title, _) in &columns {
                    let response = header_cell(&mut header, title);
                    if *title == ID_TITLE {
                        toggle_id |= response
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(tr("Kliknij, aby przełączyć dec / hex"))
                            .clicked();
                    }
                }
            })
            .body(|body| {
                body.rows(ROW, rows.len(), |mut row| match &rows[row.index()] {
                    TreeRow::Node(node, kinds, count) => {
                        let open = !self.collapsed.contains(node);
                        let target = Target::Toggle(*node);
                        if let (id, None) = node {
                            let mut id_rect = egui::Rect::NOTHING;
                            let (_, response) = row.col(|ui| {
                                tree_icon(ui, open);
                                let text = inspector::vesc_id(*id, id_hex);
                                let text = RichText::new(text).monospace().strong();
                                id_rect = ui
                                    .add(egui::Label::new(text).selectable(false).extend())
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .interact_rect;
                            });
                            // The ID comes first, because it lies within the cell.
                            cells.push((id_rect, Target::ToggleIdFormat));
                            cells.push((response.interact_rect, target));
                            let text = t!("rodzaje ramek: {}", "kinds of frames: {}", kinds);
                            let text = RichText::new(text).weak();
                            cells.push((text_cell(&mut row, text), target));
                        } else if let (_, Some(folder)) = node {
                            cells.push((text_cell(&mut row, RichText::new("")), target));
                            let (_, response) = row.col(|ui| {
                                tree_icon(ui, open);
                                for text in [
                                    RichText::new(folder.name()),
                                    RichText::new(kinds.to_string()).weak(),
                                ] {
                                    ui.add(egui::Label::new(text).selectable(false).extend());
                                }
                            });
                            cells.push((response.interact_rect, target));
                        }
                        let count = if node.1 == Some(Folder::Data) {
                            String::new()
                        } else {
                            count.to_string()
                        };
                        for text in ["", &count, ""] {
                            let text = RichText::new(text).monospace().weak();
                            cells.push((text_cell(&mut row, text), target));
                        }
                    }
                    TreeRow::Value(label, value, group) => {
                        let record = group.last;
                        row.set_selected(selected == Some(record.key()));
                        let target = Target::Select(Selection::Group(record.key()), record);
                        cells.push((text_cell(&mut row, RichText::new("")), target));
                        let (_, response) = row.col(|ui| {
                            ui.add_space(ui.spacing().icon_width + ui.spacing().item_spacing.x);
                            let text = RichText::new(*label).weak();
                            ui.add(egui::Label::new(text).selectable(false).truncate())
                                .on_hover_text(*label);
                        });
                        cells.push((response.interact_rect, target));
                        let (_, response) = row.col(|ui| {
                            let cell = ui.max_rect();
                            let clip = egui::Rect::from_min_max(
                                egui::pos2(cell.left(), ui.clip_rect().top()),
                                egui::pos2(table_right, ui.clip_rect().bottom()),
                            );
                            overlay.push((cell.left_center(), value.clone(), clip));
                        });
                        let response = response.on_hover_text(value);
                        cells.push((response.interact_rect, target));
                        for _ in 0..2 {
                            cells.push((text_cell(&mut row, RichText::new("")), target));
                        }
                    }
                    TreeRow::Frame(group) => {
                        let record = group.last;
                        row.set_selected(selected == Some(record.key()));
                        let decoded = vesc::decode(&record.frame);
                        let name = decoded.name();
                        let name = match decoded {
                            Decoded::Ok { .. } => RichText::new(name).strong(),
                            Decoded::BadLength { .. } => {
                                RichText::new(t!("{} (zła długość)", "{} (wrong length)", name))
                                    .color(RED)
                            }
                            Decoded::Invalid { .. } => {
                                RichText::new(t!("{} (złe dane)", "{} (bad data)", name)).color(RED)
                            }
                            // The folder already says that it is unknown.
                            Decoded::Unknown(header) => {
                                RichText::new(t!("komenda {}", "command {}", header.command)).weak()
                            }
                            Decoded::Foreign => RichText::new(name).weak(),
                        };
                        let target = Target::Select(Selection::Group(record.key()), record);
                        cells.push((text_cell(&mut row, RichText::new("")), target));
                        let (_, response) = row.col(|ui| {
                            // Lines up with the name of the folder.
                            ui.add_space(ui.spacing().icon_width + ui.spacing().item_spacing.x);
                            ui.add(egui::Label::new(name).selectable(false).extend());
                        });
                        cells.push((response.interact_rect, target));
                        for text in [
                            direction(record.direction),
                            RichText::new(group.count.to_string()).monospace().weak(),
                            RichText::new(milliseconds(group.period)).monospace().weak(),
                        ] {
                            cells.push((text_cell(&mut row, text), target));
                        }
                    }
                });
            });
        // After the whole table, so that no cell or highlight covers the values.
        let painter = ui.ctx().layer_painter(ui.layer_id());
        let font = egui::TextStyle::Monospace.resolve(ui.style());
        for (pos, value, clip) in overlay {
            let color = ui.visuals().strong_text_color();
            painter.with_clip_rect(clip).text(
                pos,
                egui::Align2::LEFT_CENTER,
                value,
                font.clone(),
                color,
            );
        }
        self.cells[Table::Tree as usize] = cells;
        if toggle_id {
            self.settings.vesc_id_hex = !id_hex;
        }
        match clicked {
            Some(Target::Toggle(node)) if !self.collapsed.remove(&node) => {
                self.collapsed.insert(node);
            }
            Some(Target::Select(selection, record)) => self.select(selection, record, Table::Raw),
            _ => {}
        }
    }

    /// Opens the details, and shows the same frame in the other table.
    fn select(&mut self, selection: Selection, record: Record, other: Table) {
        self.selection = Some((selection, record));
        self.inspector_open = true;
        self.reveal = Some(other);
    }

    fn inspector(&mut self, ui: &mut egui::Ui) {
        let store = self.paused.as_ref().unwrap_or(&self.store);
        // A selected group shows its latest frame, a selected record never changes.
        let subject = self.selection.map(|(selection, record)| match selection {
            Selection::Group(key) => {
                Subject { record: store.group(key).map_or(record, |group| group.last), live: true }
            }
            Selection::Record(_) => Subject { record, live: false },
        });
        let action = inspector::ui(
            ui,
            &mut self.settings.charts,
            &mut self.zoom,
            subject.as_ref(),
            &self.history,
            self.settings.vesc_id_hex,
        );
        self.history.set_seconds(self.settings.charts.seconds);
        match (action, subject) {
            (Some(Action::Close), _) => self.inspector_open = false,
            (Some(Action::Follow), Some(Subject { record, .. })) => {
                self.selection = Some((Selection::Group(record.key()), record));
            }
            _ => {}
        }
    }

    fn transmit_panel(&mut self, ui: &mut egui::Ui) {
        egui::Panel::left("composer_panel").resizable(true).default_size(470.0).show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("composer_scroll")
                .auto_shrink(false)
                .show(ui, |ui| self.composer_ui(ui));
        });
        egui::CentralPanel::default().show(ui, |ui| self.transmit_list(ui));
    }

    fn composer_ui(&mut self, ui: &mut egui::Ui) {
        self.settings.composer.ui(ui);
        let frame = self.settings.composer.build();
        match &frame {
            Ok(frame) => {
                ui.horizontal_wrapped(|ui| {
                    ui.weak(tr("Wyśle:"));
                    ui.monospace(format!(
                        "{}  [{}]  {}",
                        frame.id_hex(),
                        frame.dlc,
                        frame.payload_hex()
                    ));
                });
                // Decoded back, so rounding by the protocol is visible.
                ui.weak(vesc::decode(frame).summary());
            }
            Err(error) => {
                ui.colored_label(RED, error);
            }
        }
        ui.horizontal_wrapped(|ui| {
            let sendable = frame.is_ok() && self.can_transmit();
            if ui.add_enabled(sendable, egui::Button::new(tr("Wyślij raz"))).clicked()
                && let Ok(frame) = frame
            {
                self.command(Command::Send(frame));
            }
            let name = ui.label(tr("Okres")).id;
            ui.add(period(&mut self.settings.composer.period_ms)).labelled_by(name);

            let editing =
                self.editing.and_then(|id| self.settings.items.iter().position(|i| i.id == id));
            if ui.add_enabled(frame.is_ok(), egui::Button::new(tr("Dodaj do listy"))).clicked() {
                let id = self.settings.items.iter().map(|item| item.id + 1).max().unwrap_or(0);
                let composer = self.settings.composer.clone();
                self.settings.items.push(TxItem { id, composer, running: false });
                self.editing = None;
            }
            if let Some(index) = editing {
                let save = egui::Button::new(RichText::new(tr("Zapisz zmiany")).color(GREEN));
                if ui.add_enabled(frame.is_ok(), save).clicked() {
                    self.settings.items[index].composer = self.settings.composer.clone();
                    self.sync_item(index);
                }
            }
        });
    }

    fn transmit_list(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.strong(tr("Lista nadawania"));
            ui.add_space(12.0);
            ui.selectable_value(&mut self.settings.tx_values, true, tr("Zadane wartości"))
                .on_hover_text(tr("Pokaż zadane wartości, np. prąd w A"));
            ui.selectable_value(&mut self.settings.tx_values, false, "Hex")
                .on_hover_text(tr("Pokaż ID i bajty ramki"));
        });
        if self.settings.items.is_empty() {
            ui.weak(tr("Dodaj ramkę, aby wysyłać ją cyklicznie."));
            return;
        }
        if !self.can_transmit() {
            ui.weak(tr("Nadawanie wymaga połączenia bez trybu „Tylko nasłuch”."));
        }
        let can_transmit = self.can_transmit();
        let mut changed = None;
        let mut removed = None;
        let mut sent: Option<CanFrame> = None;
        egui::ScrollArea::both().id_salt("tx_list").auto_shrink(false).show(ui, |ui| {
            egui::Grid::new("tx_items").num_columns(9).striped(true).show(ui, |ui| {
                for (index, item) in self.settings.items.iter_mut().enumerate() {
                    let frame = item.composer.build();
                    let ready = can_transmit && frame.is_ok();
                    ui.add_enabled_ui(ready, |ui| {
                        if ui.checkbox(&mut item.running, tr("Cyklicznie")).changed() {
                            changed = Some(index);
                        }
                    });
                    if ui.add(period(&mut item.composer.period_ms)).changed() && item.running {
                        changed = Some(index);
                    }
                    if item.composer.can_ramp() {
                        let c = &mut item.composer;
                        let toggle = ui.selectable_label(c.ramp, tr("Rampa")).on_hover_text(tr(
                            "Przy wysyłaniu cyklicznym wartości liczbowe zmieniają się \
                             stopniowo, od ostatnio wysłanej (lub od zera) do zadanej",
                        ));
                        if toggle.clicked() {
                            c.ramp = !c.ramp;
                            changed = Some(index);
                        }
                        let time = egui::DragValue::new(&mut c.ramp_s)
                            .range(0.1..=600.0)
                            .speed(0.05)
                            .fixed_decimals(1)
                            .suffix(" s");
                        let time =
                            ui.add_enabled(c.ramp, time).on_hover_text(tr("Czas narastania"));
                        if time.changed() && item.running {
                            changed = Some(index);
                        }
                    } else {
                        ui.label("");
                        ui.label("");
                    }
                    if ui.add_enabled(ready, egui::Button::new(tr("Raz"))).clicked() {
                        sent = frame.as_ref().ok().copied();
                    }
                    let title = RichText::new(item.composer.title()).strong();
                    ui.label(if item.running { title.color(GREEN) } else { title });
                    let hex =
                        |frame: &CanFrame| format!("{}  {}", frame.id_hex(), frame.payload_hex());
                    match &frame {
                        Ok(frame) => match vesc::decode(frame) {
                            decoded @ Decoded::Ok { .. } if self.settings.tx_values => {
                                ui.label(decoded.summary()).on_hover_text(hex(frame))
                            }
                            decoded => ui.monospace(hex(frame)).on_hover_text(decoded.summary()),
                        },
                        Err(error) => ui.colored_label(RED, error),
                    };
                    let editing = self.editing == Some(item.id);
                    if ui.selectable_label(editing, tr("Edytuj")).clicked() {
                        self.settings.composer = item.composer.clone();
                        self.editing = Some(item.id);
                    }
                    if ui.button(tr("Usuń")).clicked() {
                        removed = Some(index);
                    }
                    ui.end_row();
                }
            });
        });
        if let Some(frame) = sent {
            self.command(Command::Send(frame));
        }
        if let Some(index) = changed {
            self.sync_item(index);
        }
        if let Some(index) = removed {
            let item = self.settings.items.remove(index);
            self.command(Command::Stop(item.id));
        }
    }
}

fn period(value: &mut u32) -> egui::DragValue<'_> {
    let min = can::MIN_PERIOD.as_millis() as u32;
    egui::DragValue::new(value).range(min..=60_000).suffix(" ms")
}

impl eframe::App for App {
    /// Also runs while the window is hidden, so that no frames are lost.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        i18n::set_english(self.settings.english);
        self.update_state();
        if self.connection.is_some() || self.scan.is_some() {
            ctx.request_repaint_after(REFRESH);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        i18n::set_english(self.settings.english);
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.stop_all();
        }
        egui::Panel::top("connection").show(ui, |ui| {
            ui.add_space(4.0);
            self.connection_bar(ui);
            ui.add_space(4.0);
        });
        egui::Panel::bottom("status").show(ui, |ui| self.status_bar(ui));
        egui::Panel::bottom("transmit")
            .resizable(true)
            .default_size(230.0)
            .min_size(120.0)
            .show(ui, |ui| self.transmit_panel(ui));
        egui::Panel::top("view").show(ui, |ui| self.view_bar(ui));
        let frame = egui::Frame::side_top_panel(ui.style());
        if self.inspector_open {
            // Leaves room for both tables.
            let max = (ui.available_width() - 540.0).max(300.0);
            egui::Panel::right("inspector")
                .frame(frame)
                .resizable(true)
                .default_size(470.0)
                .size_range(300.0..=max)
                .show(ui, |ui| self.inspector(ui));
        }
        let width = ui.available_width();
        egui::Panel::left("raw")
            .frame(frame)
            .resizable(true)
            .default_size(0.6 * width)
            .size_range(260.0..=(0.6 * width).min(width - 290.0).max(260.0))
            .show(ui, |ui| self.raw_section(ui));
        egui::CentralPanel::default().frame(frame).show(ui, |ui| self.tree_section(ui));
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, eframe::APP_KEY, &self.settings);
    }
}

/// The last column takes the remaining space; its width is the minimum.
fn table<'a>(
    ui: &'a mut egui::Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    columns: &[(&str, f32)],
) -> TableBuilder<'a> {
    let mut table = TableBuilder::new(ui)
        .id_salt(id)
        .striped(true)
        .resizable(true)
        .sense(egui::Sense::click())
        .auto_shrink(false)
        .cell_layout(egui::Layout::left_to_right(Align::Center));
    for (i, (_, width)) in columns.iter().enumerate() {
        table = table.column(if i + 1 == columns.len() {
            Column::remainder().at_least(*width).clip(true)
        } else {
            Column::initial(*width).at_least(20.0).clip(true)
        });
    }
    table
}

fn header_cell(header: &mut TableRow<'_, '_>, title: &str) -> egui::Response {
    let (_, response) = header.col(|ui| {
        // Not selectable, so that clicks reach the cell.
        ui.add(egui::Label::new(RichText::new(title).strong()).selectable(false));
    });
    response
}

/// Returns the visible part of the cell.
fn text_cell(row: &mut TableRow<'_, '_>, text: RichText) -> egui::Rect {
    let (_, response) = row.col(|ui| {
        // Not selectable, so that the whole row reacts to hovering.
        ui.add(egui::Label::new(text).selectable(false).extend());
    });
    response.interact_rect
}

/// In the system's file manager. Failures are ignored: the path is in the tooltip.
fn open_folder(folder: &std::path::Path) {
    let _ = std::fs::create_dir_all(folder);
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let _ = std::process::Command::new(program).arg(folder).spawn();
}

/// The triangle of a tree node. Clicks are handled by the whole row.
fn tree_icon(ui: &mut egui::Ui, open: bool) {
    let size = egui::Vec2::splat(ui.spacing().icon_width);
    let (_, icon) = ui.allocate_exact_size(size, egui::Sense::hover());
    egui::collapsing_header::paint_default_icon(ui, if open { 1.0 } else { 0.0 }, &icon);
}

fn direction(direction: Direction) -> RichText {
    match direction {
        Direction::Rx => RichText::new("RX").color(GREEN),
        Direction::Tx => RichText::new("TX").color(BLUE),
    }
}

fn milliseconds(seconds: Option<f64>) -> String {
    seconds.map_or("—".into(), |s| format!("{:.1}", 1000.0 * s))
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    fn demo(size: [f32; 2]) -> Harness<'static, App> {
        let settings = Settings { adapter: "demo".into(), ..Settings::default() };
        // Close to real time. By default every step takes 250 ms as far as egui
        // knows, so holding the button for a few steps would not be a click.
        Harness::builder()
            .with_size(size)
            .with_step_dt(0.01)
            .build_eframe(|cc| App { settings, ..App::new(cc) })
    }

    /// Keeps the values in the tree from adding more labels to look for.
    fn hide_data(harness: &mut Harness<'_, App>) {
        harness.state_mut().collapsed.extend((0..=255).map(|id| (id, Some(Folder::Data))));
    }

    /// Steps in real time, because the demo bus runs in its own thread.
    fn run(harness: &mut Harness<'_, App>, ms: u64) {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            harness.step();
            std::thread::sleep(Duration::from_millis(5));
        }
        // On a busy computer the time may be enough for one step only, but the
        // result of a click is drawn in the next one.
        harness.run_steps(3);
    }

    fn click(harness: &mut Harness<'_, App>, label: &str) {
        harness.get_by_label(label).click();
        run(harness, 60);
    }

    #[test]
    fn live_traffic_fills_both_sections() {
        let mut harness = demo([1400.0, 900.0]);
        click(&mut harness, "Połącz");
        run(&mut harness, 700);
        let app = harness.state();
        assert!(app.connected);
        assert!(app.store.len() > 50);
        let in_tree: usize =
            app.store.devices().values().flat_map(|f| f.values()).map(Vec::len).sum();
        assert!(app.store.groups().len() > in_tree, "RAW also shows foreign frames");
        assert!(harness.query_all_by_label("STATUS_1").next().is_some());
        assert!(harness.query_all_by_label("00000917").next().is_some());

        click(&mut harness, "Rozłącz");
        run(&mut harness, 100);
        assert!(harness.state().connection.is_none());
    }

    #[test]
    fn pausing_freezes_the_view_but_not_reception() {
        let mut harness = demo([1400.0, 900.0]);
        click(&mut harness, "Połącz");
        run(&mut harness, 200);
        click(&mut harness, "Pauza");
        let frozen = harness.state().paused.as_ref().unwrap().len();
        let live = harness.state().store.rx;
        run(&mut harness, 200);
        assert_eq!(harness.state().paused.as_ref().unwrap().len(), frozen);
        assert!(harness.state().store.rx > live);
        click(&mut harness, "Pauza");
        assert!(harness.state().paused.is_none());
    }

    #[test]
    fn selecting_a_row_explains_its_header() {
        let mut harness = demo([1400.0, 900.0]);
        harness.state_mut().settings.grouped = true;
        click(&mut harness, "Połącz");
        run(&mut harness, 300);
        harness.query_all_by_label("00000917").next().unwrap().click();
        run(&mut harness, 60);
        let (selection, _) = harness.state().selection.unwrap();
        assert!(matches!(selection, Selection::Group(Key { id: 0x917, .. })));
        harness.get_by_label("komenda 0x09 (9), VESC ID 0x17 (23)");
    }

    #[test]
    fn values_and_charts_appear_only_after_a_click() {
        let mut harness = demo([1400.0, 1400.0]);
        hide_data(&mut harness);
        harness.state_mut().settings.grouped = true;
        click(&mut harness, "Połącz");
        run(&mut harness, 500);
        assert!(harness.query_by_label("Wartości").is_none());
        assert!(harness.query_by_label("Duty").is_none());

        harness.query_all_by_label("00000917").next().unwrap().click();
        run(&mut harness, 100);
        assert_eq!(harness.query_all_by_label("Duty").count(), 2, "value and chart title");
        harness.get_by_label("Prąd [A]");
        assert_eq!(harness.query_all_by_label("Wykres").count(), 3);

        // The first field is the speed. Pin its chart, then hide the current.
        harness.query_all_by_label("Przypnij").next().unwrap().click();
        run(&mut harness, 60);
        harness.query_all_by_label("Wykres").nth(1).unwrap().click();
        run(&mut harness, 60);
        let charts = &harness.state().settings.charts;
        assert_eq!((charts.pinned.len(), &charts.hidden[..]), (1, &[(9, 1)][..]));
        assert!(harness.query_by_label("Prąd [A]").is_none());

        // The pinned chart stays after clicking another kind of frame.
        harness.query_all_by_label("00001B17").next().unwrap().click();
        run(&mut harness, 100);
        harness.get_by_label("Napięcie [V]");
        harness.get_by_label_contains("STATUS_1 · VESC 23 · RX");
        click(&mut harness, "Odepnij");
        assert!(harness.query_by_label_contains("STATUS_1 · VESC 23 · RX").is_none());

        click(&mut harness, "Zamknij");
        assert!(harness.query_by_label("Napięcie [V]").is_none());
    }

    /// New frames move the rows between pressing and releasing the button.
    #[test]
    fn rows_can_be_clicked_while_frames_keep_coming() {
        let mut harness = demo([1400.0, 900.0]);
        click(&mut harness, "Połącz");
        run(&mut harness, 1200);
        for row in [3, 6] {
            let rows: Vec<_> = harness
                .query_all_by_label("00002928")
                .map(|node| node.rect().center())
                .filter(|pos| (140.0..620.0).contains(&pos.y))
                .collect();
            let pos = rows[row.min(rows.len() - 1)];
            harness.state_mut().selection = None;
            for pressed in [true, false] {
                harness.event(egui::Event::PointerMoved(pos));
                harness.event(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
                run(&mut harness, 100);
            }
            let (_, record) = harness.state().selection.expect("the click must not get lost");
            assert_eq!(record.frame.id, 0x2928, "the frame that was under the pointer");
            assert!(harness.state().inspector_open);
        }
    }

    #[test]
    fn the_tree_lists_each_device_with_its_frames() {
        fn rows(harness: &Harness<'_, App>, label: &str) -> Vec<f32> {
            let mut rows: Vec<_> =
                harness.query_all_by_label(label).map(|node| node.rect().center().y).collect();
            rows.sort_by(f32::total_cmp);
            rows
        }

        // The tree looks the same whichever way RAW is shown.
        let mut harness = demo([1400.0, 1000.0]);
        hide_data(&mut harness);
        click(&mut harness, "Połącz");
        run(&mut harness, 900);
        let (status_1, status_4) = (rows(&harness, "STATUS_1"), rows(&harness, "STATUS_4"));
        let status_5 = rows(&harness, "STATUS_5");
        assert_eq!((status_1.len(), status_4.len(), status_5.len()), (2, 2, 2));
        for device in 0..2 {
            assert!(status_1[device] < status_4[device] && status_4[device] < status_5[device]);
        }
        assert!(status_5[0] < status_1[1], "all of device 23 comes before device 24");

        // Clicking a device hides its frames, and clicking again brings them back.
        let summaries = |harness: &mut Harness<'_, App>| {
            let y = status_1[0] - 2.0 * ROW;
            let nodes: Vec<_> = harness.query_all_by_label("rodzaje ramek: 3").collect();
            let near =
                |node: &egui_kittest::Node<'_>| (node.rect().center().y - y).abs() < 1.5 * ROW;
            nodes.into_iter().find(near).unwrap().click();
            run(harness, 60);
        };
        summaries(&mut harness);
        assert!(harness.state().collapsed.contains(&(23, None)));
        assert!(!harness.state().inspector_open);
        assert_eq!(rows(&harness, "STATUS_1").len(), 1);
        summaries(&mut harness);
        assert_eq!(rows(&harness, "STATUS_1").len(), 2);

        // Commands sent to a device have their own folder, above the statuses.
        harness.state_mut().settings.composer.vesc_id = 23;
        click(&mut harness, "Wyślij raz");
        run(&mut harness, 60);
        let (command, status) = (rows(&harness, "Command"), rows(&harness, "Status"));
        let set_current = rows(&harness, "SET_CURRENT")[0];
        assert_eq!(command.len(), 1);
        let status = status.into_iter().find(|y| *y > command[0]).unwrap();
        assert!(command[0] < set_current && set_current < status);
        assert!(status < rows(&harness, "STATUS_1")[0]);
        click(&mut harness, "Command");
        assert!(harness.state().collapsed.contains(&(23, Some(Folder::Command))));
        assert_eq!(rows(&harness, "STATUS_1").len(), 2, "the other folder stays open");

        // Selecting a hidden frame in RAW opens its device and folder.
        harness.state_mut().collapsed =
            [(23, None), (23, Some(Folder::Status))].into_iter().collect();
        click(&mut harness, "Według ID");
        click(&mut harness, "00000917");
        run(&mut harness, 60);
        let collapsed = &harness.state().collapsed;
        assert!(
            !collapsed.contains(&(23, None)) && !collapsed.contains(&(23, Some(Folder::Status)))
        );

        // A frame in the tree shows its latest values.
        hide_data(&mut harness);
        run(&mut harness, 60);
        harness.query_all_by_label("STATUS_11").next().unwrap().click();
        run(&mut harness, 60);
        let (selection, _) = harness.state().selection.unwrap();
        assert!(matches!(selection, Selection::Group(Key { id: 0x2928, .. })));
        harness.get_by_label("najnowsza ramka");
    }

    /// Texts with Polish letters on the screen. Plain words without them are
    /// caught by reading the English screenshots.
    fn polish_texts(harness: &Harness<'_, App>) -> Vec<String> {
        let polish = |text: &str| text.chars().any(|c| "ąćęłńóśźżĄĆĘŁŃÓŚŹŻ„”".contains(c));
        let mut found: Vec<String> = harness
            .query_all(egui_kittest::kittest::By::new().predicate(move |node| {
                [node.label(), node.value()].into_iter().flatten().any(|t| polish(&t))
            }))
            .map(|node| {
                use egui_kittest::kittest::NodeT;
                let node = node.accesskit_node();
                format!("{:?} {:?}", node.label(), node.value())
            })
            .collect();
        found.sort();
        found.dedup();
        found
    }

    #[test]
    fn english_leaves_no_polish_on_the_screen() {
        let mut harness = demo([1600.0, 1400.0]);
        harness.state_mut().settings.english = true;
        harness.run_steps(2);
        click(&mut harness, "Connect");
        run(&mut harness, 700);
        let mut found = polish_texts(&harness);
        harness.query_all_by_label("STATUS_1").next().unwrap().click();
        run(&mut harness, 100);
        found.extend(polish_texts(&harness));
        for message in vesc::MESSAGES {
            let id = message.device.unwrap_or(1);
            let values = message.fields.iter().map(vesc::Field::initial).collect();
            let composer = &mut harness.state_mut().settings.composer;
            *composer =
                Composer { command: message.command, vesc_id: id, values, ..Composer::default() };
            harness.run_steps(3);
            found.extend(polish_texts(&harness));
        }
        // Errors and notes.
        harness.state_mut().settings.composer.values[0] = 1e9;
        harness.state_mut().closed(Some("x".into()));
        harness.run_steps(3);
        found.extend(polish_texts(&harness));
        found.sort();
        found.dedup();
        assert!(found.is_empty(), "{found:#?}");
    }

    #[test]
    fn frames_are_recorded_and_played_back() {
        let mut harness = demo([1400.0, 900.0]);
        click(&mut harness, "Połącz");
        click(&mut harness, "Nagrywaj");
        run(&mut harness, 400);
        let recorded = harness.state().recorder.as_ref().unwrap().frames;
        assert!(recorded > 20, "{recorded}");
        harness.state_mut().toggle_recording();
        let path = harness.state().notice.clone().unwrap().0;
        let path = std::path::PathBuf::from(path.split(" w ").nth(1).unwrap());
        assert_eq!(std::fs::read_to_string(&path).unwrap().lines().count() as u64, recorded);

        click(&mut harness, "Rozłącz");
        run(&mut harness, 200);
        harness.state_mut().adapters = vec![Adapter::Replay { path: path.clone() }];
        harness.state_mut().settings.adapter = harness.state().adapters[0].key();
        harness.state_mut().store.clear();
        harness.state_mut().scan = None;
        harness.state_mut().connect();
        run(&mut harness, 800);
        let store = &harness.state().store;
        let (app, total) = (harness.state(), store.rx + store.tx);
        assert!(total >= recorded, "{total} of {recorded}, {:?} {}", app.notice, app.connected);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_lost_adapter_is_reconnected_with_transmission_stopped() {
        let mut harness = demo([1400.0, 900.0]);
        click(&mut harness, "Połącz");
        run(&mut harness, 200);
        let app = harness.state_mut();
        let composer = Composer::default();
        app.settings.items.push(TxItem { id: 1, composer, running: true });
        app.sync_item(0);
        // What the worker reports when the adapter disappears.
        app.connection = None;
        app.closed(Some("urządzenie odłączone".into()));
        run(&mut harness, 100);
        assert!(harness.state().reconnect.is_some());
        harness.get_by_label("ponowne łączenie…");
        let (notice, _) = harness.state().notice.clone().unwrap();
        assert!(notice.contains("urządzenie odłączone"), "{notice}");

        run(&mut harness, 2500);
        let app = harness.state();
        assert!(app.connected && app.reconnect.is_none());
        assert!(app.settings.items.iter().all(|item| !item.running));
        assert!(app.notice.as_ref().unwrap().0.contains("zresetowane"));

        // A connection closed on request is not restored.
        click(&mut harness, "Rozłącz");
        run(&mut harness, 1500);
        assert!(harness.state().connection.is_none() && harness.state().reconnect.is_none());
    }

    #[test]
    fn a_clicked_frame_can_be_followed() {
        let mut harness = demo([1400.0, 900.0]);
        click(&mut harness, "Połącz");
        run(&mut harness, 200);
        click(&mut harness, "Pauza");
        harness.query_all_by_label("00000917").nth(2).unwrap().click();
        run(&mut harness, 60);
        assert!(matches!(harness.state().selection, Some((Selection::Record(_), _))));
        click(&mut harness, "Pokaż najnowszą");
        let (selection, _) = harness.state().selection.unwrap();
        assert!(matches!(selection, Selection::Group(Key { id: 0x917, .. })));
        harness.get_by_label("najnowsza ramka");
    }

    #[test]
    fn charts_can_be_dragged_and_reset() {
        let mut harness = demo([1400.0, 1400.0]);
        harness.state_mut().settings.grouped = true;
        click(&mut harness, "Połącz");
        run(&mut harness, 400);
        harness.query_all_by_label("00000917").next().unwrap().click();
        run(&mut harness, 100);
        let start = harness.get_by_label("Prąd [A]").rect().left_bottom() + egui::vec2(150., 80.);
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        harness.event(egui::Event::PointerMoved(start));
        harness.event(button(start, true));
        run(&mut harness, 30);
        for dx in [20.0, 40.0, 60.0] {
            harness.event(egui::Event::PointerMoved(start + egui::vec2(dx, 0.0)));
            run(&mut harness, 30);
        }
        harness.event(button(start + egui::vec2(60.0, 0.0), false));
        run(&mut harness, 30);
        let zoom = harness.state().zoom.expect("dragging picks a time range");
        run(&mut harness, 100);
        assert_eq!(harness.state().zoom, Some(zoom), "new data must not move it");
        click(&mut harness, "Cały zapis");
        assert!(harness.state().zoom.is_none());
    }

    #[test]
    fn clicking_a_vesc_id_switches_between_decimal_and_hex() {
        fn click_at(harness: &mut Harness<'_, App>, pos: egui::Pos2) {
            harness.event(egui::Event::PointerMoved(pos));
            for pressed in [true, false] {
                harness.event(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
                run(harness, 30);
            }
        }

        let mut harness = demo([1400.0, 900.0]);
        harness.state_mut().settings.grouped = true;
        click(&mut harness, "Połącz");
        run(&mut harness, 300);

        // The form has a "VESC ID" label too, but lower down.
        let title = harness
            .query_all_by_label("VESC ID")
            .map(|node| node.rect())
            .min_by(|a, b| a.top().total_cmp(&b.top()))
            .unwrap();
        // Other columns may show the same number, such as a frame count.
        let find = |harness: &Harness<'_, App>, text: &str| {
            harness
                .query_all_by_label(text)
                .map(|node| node.rect())
                .find(|rect| (title.left()..title.left() + 30.0).contains(&rect.left()))
                .map(|rect| rect.center())
        };
        let decimal = find(&harness, "23").unwrap();
        assert!(find(&harness, "0x17").is_none());

        click_at(&mut harness, decimal);
        let hex = find(&harness, "0x17").unwrap();
        assert!(find(&harness, "23").is_none());
        assert!(!harness.state().inspector_open);

        click_at(&mut harness, hex);
        assert!(find(&harness, "23").is_some() && find(&harness, "0x17").is_none());

        click_at(&mut harness, title.center());
        assert!(find(&harness, "0x17").is_some() && find(&harness, "23").is_none());
    }

    #[test]
    fn transmit_list_sends_cyclically_until_escape() {
        let mut harness = demo([1400.0, 900.0]);
        click(&mut harness, "Połącz");
        click(&mut harness, "Wyślij raz");
        run(&mut harness, 60);
        assert_eq!(harness.state().store.tx, 1);

        click(&mut harness, "Dodaj do listy");
        assert!(!harness.state().settings.items[0].running);
        click(&mut harness, "Cyklicznie");
        run(&mut harness, 300);
        assert!(harness.state().settings.items[0].running);
        assert!(harness.state().store.tx > 3);

        harness.key_press(egui::Key::Escape);
        run(&mut harness, 100);
        let sent = harness.state().store.tx;
        assert!(!harness.state().settings.items[0].running);
        run(&mut harness, 200);
        assert_eq!(harness.state().store.tx, sent);
    }

    #[test]
    fn editing_a_running_item_updates_what_is_sent() {
        let mut harness = demo([1400.0, 900.0]);
        click(&mut harness, "Połącz");
        click(&mut harness, "Dodaj do listy");
        click(&mut harness, "Cyklicznie");
        click(&mut harness, "Edytuj");
        harness.state_mut().settings.composer.values = vec![2.0];
        run(&mut harness, 60);
        assert_eq!(harness.state().settings.items[0].composer.values, [0.0], "not applied yet");
        click(&mut harness, "Zapisz zmiany");
        run(&mut harness, 200);
        let key = Key { extended: true, id: 0x101, rtr: false, direction: Direction::Tx };
        let last = harness.state().store.group(key).unwrap().last;
        assert_eq!(last.frame.payload(), 2000i32.to_be_bytes());

        click(&mut harness, "Usuń");
        run(&mut harness, 60);
        let sent = harness.state().store.tx;
        run(&mut harness, 150);
        assert_eq!(harness.state().store.tx, sent, "removing a running item stops it");
    }

    #[test]
    fn disconnecting_stops_jobs_for_good() {
        let mut harness = demo([1400.0, 900.0]);
        click(&mut harness, "Połącz");
        click(&mut harness, "Dodaj do listy");
        click(&mut harness, "Cyklicznie");
        click(&mut harness, "Rozłącz");
        run(&mut harness, 100);
        assert!(!harness.state().settings.items[0].running);
        let sent = harness.state().store.tx;
        click(&mut harness, "Połącz");
        run(&mut harness, 200);
        assert_eq!(harness.state().store.tx, sent);
    }

    #[test]
    fn listen_only_disables_transmission() {
        let mut harness = demo([1400.0, 900.0]);
        click(&mut harness, "Tylko nasłuch");
        click(&mut harness, "Połącz");
        run(&mut harness, 100);
        assert!(harness.state().connected && !harness.state().can_transmit());
        click(&mut harness, "Wyślij raz");
        assert_eq!(harness.state().store.tx, 0);
    }

    #[test]
    fn stop_button_stays_clear_in_the_smallest_window() {
        let mut harness = demo([900.0, 600.0]);
        click(&mut harness, "Połącz");
        click(&mut harness, "Dodaj do listy");
        click(&mut harness, "Cyklicznie");
        let stop = harness.get_by_label("STOP nadawania (1) [Esc]").rect();
        let disconnect = harness.get_by_label("Rozłącz").rect();
        assert!(disconnect.right() < stop.left(), "{disconnect} {stop}");
        assert!(stop.right() <= 900.0);
        click(&mut harness, "STOP nadawania (1) [Esc]");
        assert!(!harness.state().settings.items[0].running);
    }

    #[test]
    fn saved_items_are_never_running() {
        let item = TxItem { id: 1, composer: Composer::default(), running: true };
        let settings = Settings { items: vec![item], ..Settings::default() };
        let text = ron::to_string(&settings).unwrap();
        let loaded: Settings = ron::from_str(&text).unwrap();
        assert!(!loaded.items[0].running);
    }

    #[test]
    fn chart_settings_are_saved() {
        let key = Key { extended: true, id: 0x917, rtr: false, direction: Direction::Rx };
        let pinned = vec![crate::history::Signal { key, field: 1 }];
        let charts = ChartSettings { seconds: 300, hidden: vec![(9, 2)], pinned };
        let text = ron::to_string(&Settings { charts, ..Settings::default() }).unwrap();
        let loaded = ron::from_str::<Settings>(&text).unwrap().charts;
        assert_eq!((loaded.seconds, loaded.hidden, loaded.pinned.len()), (300, vec![(9, 2)], 1));
        // Settings saved before charts existed.
        assert_eq!(ron::from_str::<Settings>("(grouped:true)").unwrap().charts.seconds, 60);
    }

    /// cargo test screenshots -- --ignored   (writes to target/screenshots)
    #[test]
    #[ignore = "needs a GPU or a software renderer"]
    fn screenshots() {
        std::fs::create_dir_all("target/screenshots").unwrap();
        let mut harness = demo([1400.0, 900.0]);
        click(&mut harness, "Połącz");
        click(&mut harness, "Dodaj do listy");
        click(&mut harness, "Cyklicznie");
        run(&mut harness, 1500);
        harness.render().unwrap().save("target/screenshots/live.png").unwrap();
        harness.query_all_by_label("00000917").nth(2).unwrap().click();
        run(&mut harness, 300);
        harness.render().unwrap().save("target/screenshots/clicked.png").unwrap();

        click(&mut harness, "Według ID");
        harness.query_all_by_label("00000917").next().unwrap().click();
        harness.state_mut().settings.composer =
            Composer { command: 1, vesc_id: 23, values: vec![2.0], ..Composer::default() };
        click(&mut harness, "Wyślij raz");
        harness.state_mut().settings.composer =
            Composer { command: 32, values: vec![2.0, 9.0], ..Composer::default() };
        run(&mut harness, 6000);
        harness.render().unwrap().save("target/screenshots/grouped.png").unwrap();

        for (id, vesc_id, file) in
            [("00002B92", 0x92, "hotswap"), ("00001F90", 0xA0, "battery"), ("0000EB5A", 5, "other")]
        {
            harness.query_all_by_label(id).next().unwrap().click();
            harness.state_mut().settings.composer =
                Composer { command: 103, vesc_id, values: Vec::new(), ..Composer::default() };
            run(&mut harness, 300);
            let image = harness.render().unwrap();
            image.save(format!("target/screenshots/{file}.png")).unwrap();
        }
        for command in [31, 32, 43, 235] {
            harness.state_mut().settings.composer =
                Composer { command, vesc_id: 0x92, values: Vec::new(), ..Composer::default() };
            run(&mut harness, 300);
            let image = harness.render().unwrap();
            image.save(format!("target/screenshots/form_{command}.png")).unwrap();
        }

        harness.set_size(egui::vec2(900.0, 600.0));
        click(&mut harness, "Kolejno");
        run(&mut harness, 300);
        harness.render().unwrap().save("target/screenshots/small.png").unwrap();

        harness.set_size(egui::vec2(1400.0, 900.0));
        harness.state_mut().settings.english = true;
        harness.state_mut().settings.grouped = true;
        run(&mut harness, 100);
        harness.query_all_by_label("00002B92").next().unwrap().click();
        harness.state_mut().settings.composer =
            Composer { command: 103, vesc_id: 0x92, values: Vec::new(), ..Composer::default() };
        run(&mut harness, 300);
        harness.render().unwrap().save("target/screenshots/english.png").unwrap();
        harness.state_mut().settings.composer =
            Composer { command: 31, vesc_id: 0x90, values: Vec::new(), ..Composer::default() };
        harness.query_all_by_label("00001F90").next().unwrap().click();
        run(&mut harness, 300);
        harness.render().unwrap().save("target/screenshots/english_battery.png").unwrap();
    }
}
