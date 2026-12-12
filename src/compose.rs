//! The form that builds a frame, and the saved frames on the transmit list.

use eframe::egui;
use serde::{Deserialize, Serialize};

use std::time::Duration;

use crate::can::Ramp;
use crate::frame::{CanFrame, parse_hex_bytes, parse_hex_id};
use crate::i18n::tr;
use crate::t;
use crate::vesc::{self, Kind, MESSAGES, Message};

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Mode {
    Vesc,
    Raw,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Composer {
    pub mode: Mode,
    pub command: u8,
    pub vesc_id: u8,
    pub values: Vec<f64>,
    /// CubeMars reads SET_POS with a 100 times smaller scale than libVescCan
    /// writes it (see the note in libVescCan's README).
    pub cubemars: bool,
    /// The user knows what SET_CONFIG does to this device. No default is safe:
    /// zeros can cut the power, and devices keep the settings.
    pub config_confirmed: bool,
    pub raw_id: String,
    pub raw_extended: bool,
    pub raw_remote: bool,
    pub raw_dlc: u8,
    pub raw_data: String,
    pub period_ms: u32,
    /// Cyclic values change gradually instead of jumping.
    pub ramp: bool,
    /// How long each change takes.
    pub ramp_s: f32,
}

impl Default for Composer {
    fn default() -> Self {
        Self {
            mode: Mode::Vesc,
            command: 1,
            vesc_id: 1,
            values: vec![0.0],
            cubemars: false,
            config_confirmed: false,
            raw_id: "00000101".into(),
            raw_extended: true,
            raw_remote: false,
            raw_dlc: 0,
            raw_data: "00 00 00 00".into(),
            period_ms: 50,
            ramp: false,
            ramp_s: 2.0,
        }
    }
}

impl Composer {
    /// `None` if it was saved by a version that knew other messages. Never
    /// replace it with another one: the user could send that by mistake.
    fn message(&self) -> Option<&'static Message> {
        vesc::message(self.command, self.vesc_id)
    }

    fn select(&mut self, message: &Message) {
        self.command = message.command;
        self.values = message.fields.iter().map(vesc::Field::initial).collect();
        self.config_confirmed = false;
    }

    /// Keeps values from being read in another layout, and the confirmation
    /// from applying to another device.
    fn set_vesc_id(&mut self, vesc_id: u8) {
        if vesc_id == self.vesc_id {
            return;
        }
        let before = self.message();
        self.vesc_id = vesc_id;
        self.config_confirmed = false;
        if let Some(message) = self.message()
            && before != Some(message)
        {
            self.select(message);
        }
    }

    /// HotSwap in manual mode with every battery switched off.
    fn cuts_power(&self) -> bool {
        let control = self.values.first().copied().unwrap_or(0.0) as u32;
        (self.command, self.vesc_id) == (vesc::SET_CONFIG, vesc::HOTSWAP) && control & 0b1111 == 0
    }

    pub fn build(&self) -> Result<CanFrame, String> {
        match self.mode {
            Mode::Vesc => {
                let message = self.message().ok_or_else(|| {
                    t!(
                        "Tej wersji libVescCan brakuje komendy {}. Wybierz inną.",
                        "This version of libVescCan lacks command {}. Choose another one.",
                        self.command
                    )
                })?;
                if self.command == vesc::SET_CONFIG && !self.config_confirmed {
                    return Err(tr("Przed wysłaniem SET_CONFIG zaznacz potwierdzenie.").into());
                }
                vesc::encode(message, self.vesc_id, &self.encoded_values())
            }
            Mode::Raw => {
                let id = parse_hex_id(&self.raw_id)?;
                if self.raw_remote {
                    CanFrame::remote(id, self.raw_extended, self.raw_dlc)
                } else {
                    CanFrame::data(id, self.raw_extended, &parse_hex_bytes(&self.raw_data)?)
                }
            }
        }
    }

    fn encoded_values(&self) -> Vec<f64> {
        let mut values = self.values.clone();
        if self.cubemars && self.command == vesc::SET_POS {
            values.iter_mut().for_each(|v| *v /= 100.0);
        }
        values
    }

    /// Whether a ramp can apply: only libVescCan frames have values.
    pub fn can_ramp(&self) -> bool {
        self.mode == Mode::Vesc
            && self.message().is_some_and(|m| m.fields.iter().any(|f| f.is_numeric()))
    }

    /// The ramp for cyclic sending, if it is on.
    pub fn ramp(&self) -> Option<Ramp> {
        if !self.ramp || !self.can_ramp() {
            return None;
        }
        Some(Ramp {
            message: self.message()?,
            vesc_id: self.vesc_id,
            target: self.encoded_values(),
            duration: Duration::from_secs_f32(self.ramp_s.clamp(0.0, 600.0)),
        })
    }

    pub fn title(&self) -> String {
        match self.mode {
            Mode::Vesc => match self.message() {
                Some(message) => format!("{} (ID {})", message.name, self.vesc_id),
                None => t!(
                    "nieznana komenda {} (ID {})",
                    "unknown command {} (ID {})",
                    self.command,
                    self.vesc_id
                ),
            },
            Mode::Raw => "RAW".into(),
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.mode, Mode::Vesc, tr("Ramka libVescCan"));
            ui.selectable_value(&mut self.mode, Mode::Raw, tr("Ramka RAW"));
        });
        egui::Grid::new("composer").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
            match self.mode {
                Mode::Vesc => self.vesc_ui(ui),
                Mode::Raw => self.raw_ui(ui),
            }
        });
        // Outside the grid, whose cells do not wrap long text.
        if self.mode == Mode::Vesc
            && let Some(message) = self.message()
        {
            self.notes_ui(ui, message);
        }
    }

    fn notes_ui(&mut self, ui: &mut egui::Ui, message: &Message) {
        if !message.note.is_empty() {
            ui.weak(tr(message.note));
        }
        if message.command != vesc::SET_CONFIG {
            return;
        }
        let warn = ui.visuals().warn_fg_color;
        if self.cuts_power() {
            ui.colored_label(
                warn,
                tr("AUTO i wszystkie HS są wyłączone. Z rezystorami może to odciąć zasilanie."),
            );
        }
        ui.colored_label(
            warn,
            tr(
                "Ta ramka ustawia cały stan urządzenia. Zostaje on aktywny bez limitu czasu, także \
             po STOP i rozłączeniu.",
            ),
        );
        ui.checkbox(&mut self.config_confirmed, tr("Rozumiem, pozwól wysłać"));
    }

    fn vesc_ui(&mut self, ui: &mut egui::Ui) {
        // Settings saved by another version may not match the message any more.
        let message = self.message();
        if let Some(message) = message
            && self.values.len() != message.fields.len()
        {
            self.select(message);
        }
        let current = message.map_or("nieznana", |m| m.name);

        let name = ui.label(tr("Ramka")).id;
        let mut chosen = None;
        egui::ComboBox::from_id_salt("message")
            .width(240.0)
            .selected_text(format!("{} · {current}", self.command))
            .show_ui(ui, |ui| {
                for (title, status) in [(tr("Komendy"), false), (tr("Statusy (symulacja)"), true)] {
                    ui.weak(title);
                    // Each message once; the VESC ID decides about its layout.
                    let general = MESSAGES.iter().filter(|m| m.device.is_none());
                    for m in general.filter(|m| m.is_status == status) {
                        let text = format!("{} · {}", m.command, m.name);
                        if ui.selectable_label(m.command == self.command, text).clicked() {
                            chosen = Some(m);
                        }
                    }
                }
            })
            .response
            .labelled_by(name);
        ui.end_row();
        if let Some(m) = chosen.and_then(|m: &Message| vesc::message(m.command, self.vesc_id)) {
            self.select(m);
        }

        let name = ui.label("VESC ID").id;
        ui.horizontal(|ui| {
            let mut vesc_id = self.vesc_id;
            ui.add(egui::DragValue::new(&mut vesc_id)).labelled_by(name);
            self.set_vesc_id(vesc_id);
            ui.weak(format!("0x{:02X}", self.vesc_id));
        });
        ui.end_row();
        let Some(message) = self.message() else { return };

        for (i, (field, value)) in message.fields.iter().zip(&mut self.values).enumerate() {
            let name = ui.label(field.name()).id;
            let suffix =
                if field.unit.is_empty() { String::new() } else { format!(" {}", field.unit) };
            match field.kind {
                Kind::Choice(options) => {
                    egui::ComboBox::from_id_salt(("choice", i))
                        .selected_text(field.format(*value))
                        .show_ui(ui, |ui| {
                            for (n, name) in options.iter().enumerate() {
                                ui.selectable_value(value, n as f64, tr(name));
                            }
                        })
                        .response
                        .labelled_by(name);
                }
                Kind::Flags(bits) => {
                    ui.vertical(|ui| {
                        for (bit, (name, meaning)) in bits.iter().enumerate() {
                            let mask = 1u32 << bit;
                            let mut on = *value as u32 & mask != 0;
                            // One widget, so that the meaning can be clicked too.
                            let text = (tr(name), egui::RichText::new(tr(meaning)).weak());
                            if ui.checkbox(&mut on, text).changed() {
                                *value = f64::from(*value as u32 ^ mask);
                            }
                        }
                    });
                }
                Kind::Hex => {
                    ui.add(
                        egui::DragValue::new(value)
                            .range(field.min..=field.max)
                            .hexadecimal(2, false, true)
                            .prefix("0x")
                            .speed(0.1),
                    )
                    .labelled_by(name);
                    *value = value.round();
                }
                Kind::Coded { .. } => {
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::DragValue::new(value)
                                .range(field.min..=field.max)
                                .fixed_decimals(0)
                                .speed(0.1),
                        )
                        .labelled_by(name);
                        *value = value.round();
                        ui.weak(field.format(*value));
                    });
                }
                Kind::Int => {
                    ui.add(
                        egui::DragValue::new(value)
                            .range(field.min..=field.max)
                            .fixed_decimals(0)
                            .speed(0.1)
                            .suffix(suffix),
                    )
                    .labelled_by(name);
                    // Dragging produces fractions.
                    *value = value.round();
                }
                Kind::Real(decimals) => {
                    // Small steps by default: these are often motor setpoints.
                    let speed = match decimals {
                        0 => 10.0,
                        1 | 2 => 0.1,
                        _ => 0.01,
                    };
                    ui.add(
                        egui::DragValue::new(value)
                            .range(field.min..=field.max)
                            .max_decimals(decimals)
                            .speed(speed)
                            .suffix(suffix),
                    )
                    .labelled_by(name);
                }
            }
            ui.end_row();
        }
        if self.command == vesc::SET_POS {
            ui.label("");
            ui.checkbox(&mut self.cubemars, tr("Silnik CubeMars (wyślij pozycję ÷ 100)"));
            ui.end_row();
        }
    }

    fn raw_ui(&mut self, ui: &mut egui::Ui) {
        let name = ui.label("Header (ID hex)").id;
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.raw_id)
                    .font(egui::TextStyle::Monospace)
                    .desired_width(90.0),
            )
            .labelled_by(name);
            ui.checkbox(&mut self.raw_extended, "29-bit (EXT)");
            ui.checkbox(&mut self.raw_remote, "RTR");
        });
        ui.end_row();
        if self.raw_remote {
            let name = ui.label("DLC").id;
            ui.add(egui::DragValue::new(&mut self.raw_dlc).range(0..=8)).labelled_by(name);
        } else {
            let name = ui.label("Payload (hex)").id;
            ui.add(
                egui::TextEdit::singleline(&mut self.raw_data)
                    .font(egui::TextStyle::Monospace)
                    .desired_width(220.0),
            )
            .labelled_by(name);
        }
        ui.end_row();
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct TxItem {
    pub id: u64,
    pub composer: Composer,
    /// Never saved: opening the application must not start transmission.
    #[serde(skip)]
    pub running: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_both_kinds_of_frames() {
        let mut c = Composer { vesc_id: 23, values: vec![51.0], ..Composer::default() };
        let vesc = c.build().unwrap();
        assert_eq!((vesc.id, vesc.payload()), (0x117, &[0, 0, 0xC7, 0x38][..]));

        c.mode = Mode::Raw;
        c.raw_id = "117".into();
        c.raw_data = "0000C738".into();
        assert_eq!(c.build().unwrap(), vesc);
        c.raw_extended = false;
        c.raw_id = "800".into();
        assert!(c.build().is_err());
        c.raw_id = "123".into();
        c.raw_remote = true;
        c.raw_dlc = 4;
        assert_eq!(c.build().unwrap(), CanFrame::remote(0x123, false, 4).unwrap());
    }

    #[test]
    fn cubemars_scaling_only_affects_set_pos() {
        let build = |command, cubemars| {
            let values = vec![90.0];
            Composer { command, cubemars, values, ..Composer::default() }.build().unwrap()
        };
        assert_eq!(build(4, true).payload(), 900_000i32.to_be_bytes());
        assert_eq!(build(4, false).payload(), 90_000_000i32.to_be_bytes());
        assert_eq!(build(1, true), build(1, false));
    }

    #[test]
    fn selecting_any_message_gives_a_valid_frame() {
        let mut c = Composer::default();
        for message in MESSAGES {
            c.set_vesc_id(message.device.unwrap_or(1));
            c.select(message);
            c.config_confirmed = true;
            assert_eq!(c.build().unwrap().dlc, message.len, "{}", message.name);
        }
    }

    /// The harness fails on characters missing from the fonts and on controls
    /// without an accessible name.
    #[test]
    fn every_form_can_be_displayed() {
        let ui = |ui: &mut egui::Ui, c: &mut Composer| {
            c.ui(ui);
            match c.build() {
                Ok(frame) => ui.label(vesc::decode(&frame).summary()),
                Err(error) => ui.label(error),
            };
        };
        let mut harness = egui_kittest::Harness::builder()
            .with_size([900.0, 600.0])
            .build_ui_state(ui, Composer::default());
        for message in MESSAGES {
            let composer = harness.state_mut();
            composer.set_vesc_id(message.device.unwrap_or(1));
            composer.select(message);
            harness.run_steps(3);
            harness.state_mut().config_confirmed = true;
            harness.run_steps(3);
        }
        for remote in [false, true] {
            harness.state_mut().mode = Mode::Raw;
            harness.state_mut().raw_remote = remote;
            harness.run_steps(3);
        }
    }

    #[test]
    fn mismatched_saved_values_are_rejected() {
        let c = Composer { command: 6, values: vec![1.0], ..Composer::default() };
        assert!(c.build().is_err());
        // STATUS_9 saved before its layout changed.
        let values = vec![48.0, -2.0, -5.0, 80.0, 0.0, 9.0];
        let c = Composer { command: 31, values, ..Composer::default() };
        assert!(c.build().is_err());
    }

    /// MUX_CONFIG_1 was removed. It must not turn into something else, even
    /// after the form has been shown.
    #[test]
    fn removed_messages_are_rejected() {
        let values = vec![1.0];
        let saved = Composer { command: 33, values, ..Composer::default() };
        let mut harness =
            egui_kittest::Harness::builder().build_ui_state(|ui, c: &mut Composer| c.ui(ui), saved);
        harness.run_steps(3);
        let c = harness.state();
        assert_eq!((c.command, &c.values[..]), (33, &[1.0][..]));
        assert!(c.build().unwrap_err().contains("33"));
        assert!(c.title().contains("33"));
    }

    #[test]
    fn set_config_needs_a_confirmation_for_every_device() {
        let mut c = Composer::default();
        c.select(vesc::message(vesc::SET_CONFIG, 1).unwrap());
        assert!(c.build().is_err());
        c.values = vec![8.0, 1.0];
        c.config_confirmed = true;
        assert_eq!(c.build().unwrap().payload(), [8, 1]);

        // Another device without its own layout keeps the bytes.
        c.set_vesc_id(2);
        assert_eq!((&c.values[..], c.config_confirmed), (&[8.0, 1.0][..], false));
        c.config_confirmed = true;
        c.set_vesc_id(vesc::HOTSWAP);
        assert_eq!((&c.values[..], c.config_confirmed), (&[0.0; 3][..], false));
        assert!(c.build().is_err() && c.cuts_power());
        c.values[0] = 8.0;
        assert!(!c.cuts_power());

        // Values of ordinary messages survive, and need no confirmation.
        let mut c = Composer { values: vec![2.0], ..Composer::default() };
        c.set_vesc_id(vesc::HOTSWAP);
        assert_eq!(c.values, [2.0]);
        assert!(c.build().is_ok());
    }
}
