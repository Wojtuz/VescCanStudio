//! Classic CAN frames. CAN FD is out of scope: libVescCan only uses classic frames.

use crate::i18n::tr;
use crate::t;

use serde::{Deserialize, Serialize};

pub const MAX_STD_ID: u32 = 0x7FF;
pub const MAX_EXT_ID: u32 = 0x1FFF_FFFF;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanFrame {
    pub id: u32,
    pub extended: bool,
    pub rtr: bool,
    /// For remote frames this is the requested length and `data` is all zeros.
    pub dlc: u8,
    /// Bytes past `dlc` are always zero.
    data: [u8; 8],
}

impl CanFrame {
    pub fn data(id: u32, extended: bool, payload: &[u8]) -> Result<Self, String> {
        if payload.len() > 8 {
            return Err(t!(
                "Payload ma {} bajtów, maksimum to 8",
                "The payload has {} bytes, the maximum is 8",
                payload.len()
            ));
        }
        let mut data = [0; 8];
        data[..payload.len()].copy_from_slice(payload);
        Self::checked(id, extended, false, payload.len() as u8, data)
    }

    pub fn remote(id: u32, extended: bool, dlc: u8) -> Result<Self, String> {
        if dlc > 8 {
            return Err(tr("DLC ramki RTR może wynosić 0–8").into());
        }
        Self::checked(id, extended, true, dlc, [0; 8])
    }

    fn checked(id: u32, extended: bool, rtr: bool, dlc: u8, data: [u8; 8]) -> Result<Self, String> {
        let max = if extended { MAX_EXT_ID } else { MAX_STD_ID };
        if id > max {
            return Err(t!(
                "ID 0x{:X} przekracza maksimum 0x{:X}",
                "ID 0x{:X} exceeds the maximum 0x{:X}",
                id,
                max
            ));
        }
        Ok(Self { id, extended, rtr, dlc, data })
    }

    pub fn payload(&self) -> &[u8] {
        if self.rtr { &[] } else { &self.data[..self.dlc as usize] }
    }

    /// All eight bytes, zero padded.
    pub fn padded(&self) -> &[u8; 8] {
        &self.data
    }

    pub fn id_hex(&self) -> String {
        if self.extended { format!("{:08X}", self.id) } else { format!("{:03X}", self.id) }
    }

    pub fn payload_hex(&self) -> String {
        self.payload().iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
    }

    pub fn kind(&self) -> &'static str {
        match (self.extended, self.rtr) {
            (true, false) => "EXT",
            (false, false) => "STD",
            (true, true) => "EXT RTR",
            (false, true) => "STD RTR",
        }
    }

    /// Bits on the wire including interframe space, but without stuff bits.
    pub fn nominal_bits(&self) -> u32 {
        (if self.extended { 67 } else { 47 }) + 8 * self.payload().len() as u32
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Direction {
    Rx,
    Tx,
}

/// Parses "DE AD", "dead", "0xDE,0xAD".
pub fn parse_hex_bytes(text: &str) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    for token in text.split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | ':' | '-')) {
        let digits = token.strip_prefix("0x").or(token.strip_prefix("0X")).unwrap_or(token);
        if digits.is_empty() {
            continue;
        }
        if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(t!(
                "„{}” to nie jest zapis szesnastkowy",
                "\"{}\" is not hexadecimal",
                token
            ));
        }
        if digits.len() == 1 {
            bytes.push(u8::from_str_radix(digits, 16).unwrap());
        } else if digits.len() % 2 == 0 {
            for i in (0..digits.len()).step_by(2) {
                bytes.push(u8::from_str_radix(&digits[i..i + 2], 16).unwrap());
            }
        } else {
            return Err(t!(
                "„{}” ma nieparzystą liczbę cyfr",
                "\"{}\" has an odd number of digits",
                token
            ));
        }
    }
    Ok(bytes)
}

pub fn parse_hex_id(text: &str) -> Result<u32, String> {
    let text = text.trim();
    let digits = text.strip_prefix("0x").or(text.strip_prefix("0X")).unwrap_or(text);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(tr("Podaj ID szesnastkowo, np. 00000117").into());
    }
    u32::from_str_radix(digits, 16).map_err(|_| tr("ID jest za długie").into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_ranges() {
        assert!(CanFrame::data(0x800, false, &[]).is_err());
        assert!(CanFrame::data(0x800, true, &[]).is_ok());
        assert!(CanFrame::data(0x2000_0000, true, &[]).is_err());
        assert!(CanFrame::data(1, false, &[0; 9]).is_err());
        assert!(CanFrame::remote(1, false, 9).is_err());
        assert!(CanFrame::remote(1, false, 8).unwrap().payload().is_empty());
    }

    #[test]
    fn parses_user_hex() {
        assert_eq!(parse_hex_bytes("DE ad, 0x01:2").unwrap(), [0xDE, 0xAD, 1, 2]);
        assert_eq!(parse_hex_bytes("0000C738").unwrap(), [0, 0, 0xC7, 0x38]);
        assert!(parse_hex_bytes("ABC").is_err());
        assert!(parse_hex_bytes("zz").is_err());
        assert!(parse_hex_bytes("żó").is_err());
        assert_eq!(parse_hex_id("0x117").unwrap(), 0x117);
        assert!(parse_hex_id("").is_err());
        assert!(parse_hex_id("+12").is_err());
    }
}
