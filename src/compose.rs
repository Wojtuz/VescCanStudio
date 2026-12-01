//! The form that builds a frame, and the saved frames on the transmit list.

use eframe::egui;
use serde::{Deserialize, Serialize};

use crate::frame::{CanFrame, parse_hex_bytes, parse_hex_id};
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
    pub raw_id: String,
    pub raw_extended: bool,
    pub raw_remote: bool,
    pub raw_dlc: u8,
    pub raw_data: String,
    pub period_ms: u32,
}

impl Default for Composer {
    fn default() -> Self {
        Self {
            mode: Mode::Vesc,
            command: 1,
            vesc_id: 1,
            values: vec![0.0],
            cubemars: false,
            raw_id: "00000101".into(),
            raw_extended: true,
            raw_remote: false,
            raw_dlc: 0,
            raw_data: "00 00 00 00".into(),
            period_ms: 50,
        }
    }
}

impl Composer {
    fn message(&self) -> &'static Message {
        vesc::message(self.command).unwrap_or(&MESSAGES[0])
    }

    fn select(&mut self, message: &Message) {
        self.command = message.command;
        self.values = message.fields.iter().map(|f| 0f64.clamp(f.min, f.max)).collect();
    }

    pub fn build(&self) -> Result<CanFrame, String> {
        match self.mode {
            Mode::Vesc => {
                let mut values = self.values.clone();
                if self.cubemars && self.command == vesc::SET_POS {
                    values.iter_mut().for_each(|v| *v /= 100.0);
                }
                vesc::encode(self.message(), self.vesc_id, &values)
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

    pub fn title(&self) -> String {
        match self.mode {
            Mode::Vesc => format!("{} (ID {})", self.message().name, self.vesc_id),
            Mode::Raw => "RAW".into(),
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.mode, Mode::Vesc, "Ramka libVescCan");
            ui.selectable_value(&mut self.mode, Mode::Raw, "Ramka RAW");
        });
        egui::Grid::new("composer").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
            match self.mode {
                Mode::Vesc => self.vesc_ui(ui),
                Mode::Raw => self.raw_ui(ui),
            }
        });
    }

    fn vesc_ui(&mut self, ui: &mut egui::Ui) {
        // Settings saved by another version may not match the message any more.
        let message = self.message();
        if self.command != message.command || self.values.len() != message.fields.len() {
            self.select(message);
        }

        let name = ui.label("Ramka").id;
        let mut chosen = None;
        egui::ComboBox::from_id_salt("message")
            .width(240.0)
            .selected_text(format!("{} · {}", message.command, message.name))
            .show_ui(ui, |ui| {
                for (title, status) in [("Komendy", false), ("Statusy (symulacja)", true)] {
                    ui.weak(title);
                    for m in MESSAGES.iter().filter(|m| m.is_status == status) {
                        let text = format!("{} · {}", m.command, m.name);
                        if ui.selectable_label(m.command == message.command, text).clicked() {
                            chosen = Some(m);
                        }
                    }
                }
            })
            .response
            .labelled_by(name);
        ui.end_row();
        if let Some(m) = chosen {
            self.select(m);
        }
        let message = self.message();

        let name = ui.label("VESC ID").id;
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut self.vesc_id)).labelled_by(name);
            ui.weak(format!("0x{:02X}", self.vesc_id));
        });
        ui.end_row();

        for (i, (field, value)) in message.fields.iter().zip(&mut self.values).enumerate() {
            let name = ui.label(field.label).id;
            let suffix =
                if field.unit.is_empty() { String::new() } else { format!(" {}", field.unit) };
            match field.kind {
                Kind::Choice(options) => {
                    egui::ComboBox::from_id_salt(("choice", i))
                        .selected_text(field.format(*value))
                        .show_ui(ui, |ui| {
                            for (n, name) in options.iter().enumerate() {
                                ui.selectable_value(value, n as f64, *name);
                            }
                        })
                        .response
                        .labelled_by(name);
                }
                Kind::Flags(bits) => {
                    ui.vertical(|ui| {
                        for (bit, name) in bits.iter().enumerate() {
                            let mask = 1u32 << bit;
                            let mut on = *value as u32 & mask != 0;
                            if ui.checkbox(&mut on, *name).changed() {
                                *value = f64::from(*value as u32 ^ mask);
                            }
                        }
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
            ui.checkbox(&mut self.cubemars, "Silnik CubeMars (wyślij pozycję ÷ 100)");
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
            c.select(message);
            assert_eq!(c.build().unwrap().dlc, message.len, "{}", message.name);
        }
    }

    /// The harness fails on characters missing from the fonts and on controls
    /// without an accessible name.
    #[test]
    fn every_form_can_be_displayed() {
        let ui = |ui: &mut egui::Ui, c: &mut Composer| {
            c.ui(ui);
            ui.label(vesc::decode(&c.build().unwrap()).summary());
        };
        let mut harness = egui_kittest::Harness::builder()
            .with_size([900.0, 600.0])
            .build_ui_state(ui, Composer::default());
        for message in MESSAGES {
            harness.state_mut().select(message);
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
    }
}
