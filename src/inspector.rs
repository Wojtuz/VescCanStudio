//! The section that opens after clicking a frame: its header and payload,
//! every decoded value, and charts of the numeric ones.

use eframe::egui::{self, Align, Color32, Rangef, RichText};
use egui_plot::{AxisHints, GridInput, GridMark, HoverPosition, Line, Plot, Points, VLine};
use serde::{Deserialize, Serialize};

use crate::frame::Direction;
use crate::history::{History, Signal};
use crate::i18n::tr;
use crate::store::Record;
use crate::t;
use crate::vesc::{self, Decoded, Field, Header, Kind, Message};

const LINE: Color32 = Color32::from_rgb(0x39, 0x87, 0xE5);
/// The clicked frame. Must stand out from the grid.
const MARKER: Color32 = Color32::from_rgb(230, 170, 60);
const GRID: Color32 = Color32::from_gray(48);
const CHART_HEIGHT: f32 = 120.0;
/// With fewer points than this, each one gets a marker. Otherwise a frame that
/// was sent once would not be visible at all.
const MARKERS_BELOW: usize = 30;

const DURATIONS: &[(u32, &str)] = &[
    (10, "10 s"),
    (30, "30 s"),
    (60, "1 min"),
    (300, "5 min"),
    (900, "15 min"),
    (1800, "30 min"),
    (3600, "1 h"),
];

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct ChartSettings {
    /// How much time to record, in seconds.
    pub seconds: u32,
    /// Fields without a chart, as (command, field), for every VESC ID.
    pub hidden: Vec<(u8, usize)>,
    /// Charts that stay when another frame is clicked.
    pub pinned: Vec<Signal>,
}

impl Default for ChartSettings {
    fn default() -> Self {
        Self { seconds: 60, hidden: Vec::new(), pinned: Vec::new() }
    }
}

/// The clicked frame.
pub struct Subject {
    pub record: Record,
    /// Shows the latest frame of its kind, rather than one particular frame.
    pub live: bool,
}

pub enum Action {
    Close,
    /// Switch from one particular frame to the latest one of its kind.
    Follow,
}

pub fn vesc_id(id: u8, hex: bool) -> String {
    if hex { format!("0x{id:02X}") } else { id.to_string() }
}

/// `zoom` is the time range the user picked; `None` follows new data.
pub fn ui(
    ui: &mut egui::Ui,
    settings: &mut ChartSettings,
    zoom: &mut Option<(f64, f64)>,
    subject: Option<&Subject>,
    history: &History,
    id_hex: bool,
) -> Option<Action> {
    let mut action = None;
    ui.horizontal(|ui| {
        ui.strong(tr("Szczegóły"));
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            if ui.small_button(tr("Zamknij")).clicked() {
                action = Some(Action::Close);
            }
        });
    });
    ui.separator();
    egui::ScrollArea::vertical().id_salt("inspector").auto_shrink(false).show(ui, |ui| {
        let mut signals = settings.pinned.clone();
        if let Some(subject) = subject {
            if frame_ui(ui, subject) {
                action = Some(Action::Follow);
            }
            let decoded = vesc::decode(&subject.record.frame);
            if let Decoded::Ok { header, message, values, extra_bytes } = decoded {
                ui.add_space(6.0);
                values_ui(ui, settings, subject, message, &values);
                if !message.note.is_empty() {
                    ui.weak(tr(message.note));
                }
                if extra_bytes > 0 {
                    ui.weak(t!(
                        "Dodatkowe bajty na końcu: {}",
                        "Extra bytes at the end: {}",
                        extra_bytes
                    ));
                }
                // Read again, so that a click takes effect at once.
                signals = settings.pinned.clone();
                for field in 0..message.fields.len() {
                    let signal = Signal { key: subject.record.key(), field };
                    if !signals.contains(&signal)
                        && !settings.hidden.contains(&(header.command, field))
                    {
                        signals.push(signal);
                    }
                }
            } else {
                ui.label(decoded.summary());
            }
        } else {
            ui.weak(tr("Kliknij ramkę, aby zobaczyć jej wartości."));
        }
        signals.retain(|signal| signal.describe().is_some());

        ui.add_space(6.0);
        ui.separator();
        toolbar(ui, settings, zoom, history);
        if signals.is_empty() {
            ui.weak(tr("Brak wykresów. Wybierz dane w kolumnie „Wykres”."));
            return;
        }
        let Some((start, end)) = history.range() else {
            ui.weak(tr("Brak zapisanych danych."));
            return;
        };
        let window = zoom.unwrap_or((start.min(end - 1.0), end));
        let marker = subject.filter(|s| !s.live).map(|s| (s.record.key(), s.record.time));
        for signal in signals {
            let marker = marker.filter(|(key, _)| *key == signal.key).map(|(_, time)| time);
            chart(ui, settings, zoom, signal, window, marker, history, id_hex);
        }
    });
    action
}

/// Returns true if the user wants to follow the latest frame.
fn frame_ui(ui: &mut egui::Ui, subject: &Subject) -> bool {
    let mut follow = false;
    let frame = &subject.record.frame;
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(vesc::decode(frame).name()).heading().strong());
        ui.weak(direction(subject.record.direction));
        if subject.live {
            ui.weak(tr("najnowsza ramka"));
        } else {
            ui.weak(t!("ramka z {:.4} s", "frame at {:.4} s", subject.record.time));
            follow = ui
                .small_button(tr("Pokaż najnowszą"))
                .on_hover_text(tr("Wartości będą się zmieniać z każdą nową ramką"))
                .clicked();
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.weak("Header");
        ui.monospace(format!("0x{}", frame.id_hex()));
        ui.weak(frame.kind());
        if let Some(Header { command, vesc_id }) = Header::of(frame) {
            ui.label(t!(
                "komenda 0x{0:02X} ({0}), VESC ID 0x{1:02X} ({1})",
                "command 0x{0:02X} ({0}), VESC ID 0x{1:02X} ({1})",
                command,
                vesc_id
            ));
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.weak("Payload");
        ui.monospace(format!("[{}] {}", frame.dlc, frame.payload_hex()));
        if ui.small_button(tr("Kopiuj")).clicked() {
            let text = format!("{}#{}", frame.id_hex(), frame.payload_hex().replace(' ', ""));
            ui.copy_text(text);
        }
    });
    follow
}

fn values_ui(
    ui: &mut egui::Ui,
    settings: &mut ChartSettings,
    subject: &Subject,
    message: &Message,
    values: &[f64],
) {
    let key = subject.record.key();
    let big = |text: String| RichText::new(text).monospace().size(15.0).strong();
    egui::Grid::new(("values", message.command, message.device))
        .num_columns(4)
        .striped(true)
        .spacing([14.0, 6.0])
        .show(ui, |ui| {
            for (index, (field, value)) in message.fields.iter().zip(values).enumerate() {
                if matches!(field.kind, Kind::Flags(_)) {
                    continue;
                }
                ui.label(field.name());
                ui.label(big(field.format(*value)));
                if field.is_numeric() {
                    chart_choice(ui, settings, message, Signal { key, field: index });
                }
                ui.end_row();
            }
        });
    // Below the grid, because its cells do not wrap: meanings of flags would
    // make the whole section wider.
    for (field, value) in message.fields.iter().zip(values) {
        if let Kind::Flags(bits) = field.kind {
            ui.add_space(4.0);
            ui.label(field.name());
            for (name, meaning) in vesc::active_flags(bits, *value) {
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(14.0);
                    ui.label(big(name));
                    ui.weak(meaning);
                });
            }
        }
    }
}

/// Whether the field has a chart, and whether that chart is pinned.
fn chart_choice(
    ui: &mut egui::Ui,
    settings: &mut ChartSettings,
    message: &Message,
    signal: Signal,
) {
    let hidden = (message.command, signal.field);
    let pinned = settings.pinned.contains(&signal);
    let mut shown = pinned || !settings.hidden.contains(&hidden);
    if ui.add_enabled(!pinned, egui::Checkbox::new(&mut shown, tr("Wykres"))).changed() {
        settings.hidden.retain(|h| *h != hidden);
        if !shown {
            settings.hidden.push(hidden);
        }
    }
    if ui
        .selectable_label(pinned, tr("Przypnij"))
        .on_hover_text(tr("Wykres zostanie widoczny po kliknięciu innej ramki"))
        .clicked()
    {
        settings.pinned.retain(|s| *s != signal);
        if !pinned {
            settings.pinned.push(signal);
        }
    }
}

fn toolbar(
    ui: &mut egui::Ui,
    settings: &mut ChartSettings,
    zoom: &mut Option<(f64, f64)>,
    history: &History,
) {
    ui.horizontal_wrapped(|ui| {
        let name = ui.label(tr("Czas zapisu")).id;
        let current = DURATIONS.iter().find(|(seconds, _)| *seconds == settings.seconds);
        egui::ComboBox::from_id_salt("recording")
            .width(75.0)
            .selected_text(
                current.map_or_else(|| format!("{} s", settings.seconds), |d| d.1.into()),
            )
            .show_ui(ui, |ui| {
                for &(seconds, text) in DURATIONS {
                    ui.selectable_value(&mut settings.seconds, seconds, text);
                }
            })
            .response
            .labelled_by(name)
            .on_hover_text(tr(
                "Dotyczy wszystkich ramek libVescCan. Skrócenie usuwa starsze dane. \
                 Zapis jest tylko w pamięci.",
            ));
        if let Some((start, end)) = history.range() {
            ui.weak(t!("zapisano {}", "recorded {}", duration(end - start)));
        }
        if zoom.is_some() && ui.button(tr("Cały zapis")).clicked() {
            *zoom = None;
        }
    });
    ui.weak(tr("Przeciąganie: przesuwanie, Ctrl + kółko: przybliżanie, dwuklik: cały zapis."));
}

#[expect(clippy::too_many_arguments)]
fn chart(
    ui: &mut egui::Ui,
    settings: &mut ChartSettings,
    zoom: &mut Option<(f64, f64)>,
    signal: Signal,
    (from, to): (f64, f64),
    marker: Option<f64>,
    history: &History,
    id_hex: bool,
) {
    let Some((message, field)) = signal.describe() else { return };
    let buckets = ui.available_width().max(100.0) as usize;
    let points = history.points(signal, from, to, buckets);
    let (low, high) = points
        .iter()
        .filter(|p| (from..=to).contains(&p[0]))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), p| (l.min(p[1]), h.max(p[1])));
    let empty = low > high;

    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        ui.strong(title(field));
        ui.weak(format!(
            "{} · VESC {} · {}",
            message.name,
            vesc_id(signal.key.id as u8, id_hex),
            direction(signal.key.direction)
        ));
        if settings.pinned.contains(&signal) && ui.small_button(tr("Odepnij")).clicked() {
            settings.pinned.retain(|s| *s != signal);
        }
    });
    ui.weak(if empty {
        tr("brak danych w tym zakresie").into()
    } else {
        format!("min {}, max {}", field.format(low), field.format(high))
    });

    let (bottom, top) = if empty { (0.0, 1.0) } else { padded(low, high) };
    let key = signal.key;
    let plot = Plot::new(("chart", key.id, key.direction, signal.field))
        .height(CHART_HEIGHT)
        .auto_bounds(false)
        .allow_drag([true, false])
        .allow_zoom([true, false])
        // The wheel scrolls the section instead.
        .allow_scroll(false)
        .allow_boxed_zoom(false)
        .allow_axis_zoom_drag(false)
        .allow_double_click_reset(false)
        // The same width everywhere, so that the time axes line up.
        .custom_x_axes(vec![
            AxisHints::new_x()
                .label_spacing(Rangef::new(40.0, 60.0))
                .formatter(|mark, _| format!("{} s", tick(mark))),
        ])
        .custom_y_axes(vec![
            AxisHints::new_y()
                .min_thickness(56.0)
                .label_spacing(Rangef::new(14.0, 22.0))
                .formatter(|mark, _| tick(mark)),
        ])
        .grid_color(GRID)
        .x_grid_spacer(|input| grid(&input, 64.0))
        .y_grid_spacer(|input| grid(&input, 24.0))
        .label_formatter(move |position| match position {
            HoverPosition::NearDataPoint { plot_name, position, .. } if !plot_name.is_empty() => {
                Some(format!("{}\n{:.4} s", field.format(position.y), position.x))
            }
            _ => None,
        })
        .show(ui, |plot| {
            plot.set_plot_bounds_x(from..=to);
            plot.set_plot_bounds_y(bottom..=top);
            if let Some(time) = marker {
                plot.vline(VLine::new("", time).color(MARKER).allow_hover(false));
            }
            if points.len() < MARKERS_BELOW {
                plot.points(Points::new(field.name(), points.clone()).color(LINE).radius(4.0));
            }
            plot.line(Line::new(field.name(), points).color(LINE).width(2.0));
        });

    let response = plot.response;
    if response.double_clicked() {
        *zoom = None;
    } else if response.dragged() && response.drag_delta().x != 0.0
        || response.hovered() && ui.input(|i| i.zoom_delta() != 1.0)
    {
        let x = plot.transform.bounds().range_x();
        if x.end() - x.start() > 0.001 {
            *zoom = Some((*x.start(), *x.end()));
        }
    }
}

fn title(field: &Field) -> String {
    if field.unit.is_empty() {
        field.name().into()
    } else {
        format!("{} [{}]", field.name(), field.unit)
    }
}

fn direction(direction: Direction) -> &'static str {
    match direction {
        Direction::Rx => "RX",
        Direction::Tx => "TX",
    }
}

/// Round values (1, 2 or 5 times a power of ten) at least `spacing` points
/// apart, so that every grid line has room for its label.
fn grid(input: &GridInput, spacing: f64) -> Vec<GridMark> {
    // The base step covers 8 points, the default `Plot::grid_spacing` minimum.
    let wanted = input.base_step_size.abs() * spacing / 8.0;
    if !wanted.is_normal() {
        return Vec::new();
    }
    let power = 10f64.powf(wanted.log10().floor());
    let step_size = [1.0, 2.0, 5.0]
        .map(|m| m * power)
        .into_iter()
        .find(|s| *s >= wanted)
        .unwrap_or(10.0 * power);
    let (low, high) = input.bounds;
    let first = (low / step_size).ceil();
    let count = ((high / step_size).floor() - first + 1.0).clamp(0.0, 100.0) as usize;
    (0..count).map(|i| GridMark { value: (first + i as f64) * step_size, step_size }).collect()
}

/// As many decimals as the distance between the ticks calls for.
fn tick(mark: GridMark) -> String {
    let decimals = (-mark.step_size.log10()).ceil().clamp(0.0, 6.0) as usize;
    format!("{:.decimals$}", mark.value)
}

/// Some room above and below the line, also when it is flat.
fn padded(low: f64, high: f64) -> (f64, f64) {
    let span = high - low;
    let size = low.abs().max(high.abs());
    let room = if span > size * 1e-6 { 0.08 * span } else { (0.1 * size).max(0.5) };
    (low - room, high + room)
}

fn duration(seconds: f64) -> String {
    let seconds = seconds.max(0.0) as u64;
    if seconds < 60 {
        format!("{seconds} s")
    } else {
        format!("{} min {} s", seconds / 60, seconds % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_lines_still_get_a_visible_range() {
        for value in [0.0, 0.05, -3.0, 1e6] {
            let (bottom, top) = padded(value, value);
            assert!(bottom < value && value < top);
        }
        assert_eq!(padded(0.0, 100.0), (-8.0, 108.0));
    }

    #[test]
    fn grid_lines_are_round_and_spaced() {
        // 400 points wide, 10 s long.
        let input = GridInput { bounds: (3.3, 13.3), base_step_size: 10.0 / 400.0 * 8.0 };
        let marks = grid(&input, 90.0);
        assert_eq!(marks.iter().map(|m| m.value).collect::<Vec<_>>(), [5.0, 10.0]);
        assert_eq!(tick(marks[0]), "5");
        let input = GridInput { bounds: (-0.1, 0.1), base_step_size: 0.2 / 120.0 * 8.0 };
        let labels: Vec<_> = grid(&input, 32.0).into_iter().map(tick).collect();
        assert_eq!(labels, ["-0.1", "0.0", "0.1"]);
        assert!(grid(&GridInput { bounds: (0.0, 0.0), base_step_size: 0.0 }, 32.0).is_empty());
    }

    #[test]
    fn durations_are_readable() {
        assert_eq!(duration(9.9), "9 s");
        assert_eq!(duration(125.0), "2 min 5 s");
    }
}
