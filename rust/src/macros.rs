//! Key sequences that the keyboard plays by itself.

use crate::keys::KEYS;
use crate::lang::{tr, trf};
use crate::usb::failure;
use std::io;

pub const COUNT: usize = 10;
pub const MIN_DELAY: u16 = 10;
const KEY_DOWN: u8 = 0xb0;
const KEY_UP: u8 = 0x30;
const BUTTON_DOWN: u8 = 0x90;
const BUTTON_UP: u8 = 0x10;
const DELAY: u8 = 0x50;
/// The start of the first macro, after the table of a hundred offsets.
const FIRST: usize = 400;
/// The space the vendor program allows, at 8 bytes for each macro and each step.
const LIMIT: usize = 2700;

pub type Macros = [Vec<Step>; COUNT];

/// A key or a mouse button goes down or up, then the keyboard waits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    kind: u8,
    code: u8,
    pub delay: u16,
}

pub const BUTTONS: [(&str, &str, u8); 3] = [
    ("Left mouse button", "Левая кнопка мыши", 1),
    ("Right mouse button", "Правая кнопка мыши", 2),
    ("Middle mouse button", "Средняя кнопка мыши", 4),
];

pub fn name(index: usize) -> String {
    trf!("Macro {}", "Макрос {}", index + 1)
}

impl Step {
    pub fn key(code: u8, down: bool, delay: u16) -> Self {
        let kind = if down { KEY_DOWN } else { KEY_UP };
        Self { kind, code, delay }
    }

    pub fn button(code: u8, down: bool, delay: u16) -> Self {
        let kind = if down { BUTTON_DOWN } else { BUTTON_UP };
        Self { kind, code, delay }
    }

    pub fn is_down(self) -> bool {
        matches!(self.kind, KEY_DOWN | BUTTON_DOWN)
    }

    pub fn name(self) -> &'static str {
        let button = matches!(self.kind, BUTTON_DOWN | BUTTON_UP);
        BUTTONS
            .iter()
            .find(|(.., code)| button && *code == self.code)
            .map(|(english, russian, _)| tr(*english, *russian))
            .or_else(|| {
                let key = KEYS.iter().find(|key| !button && key.code == self.code)?;
                Some(key.name())
            })
            .unwrap_or("?")
    }

    fn from_bytes([kind, code, high, low]: [u8; 4]) -> Option<Self> {
        let delay = u16::from_be_bytes([high, low]);
        let step = Self { kind, code, delay };
        let known = matches!(kind, KEY_DOWN | KEY_UP | BUTTON_DOWN | BUTTON_UP);
        (known && delay >= MIN_DELAY && step.name() != "?").then_some(step)
    }
}

/// The text form for the settings file.
pub fn format(steps: &[Step]) -> String {
    steps
        .iter()
        .map(|step| format!("{:02x}{:02x}{:04x}", step.kind, step.code, step.delay))
        .collect()
}

pub fn parse(text: &str) -> Option<Vec<Step>> {
    let (steps, rest) = text.as_bytes().as_chunks::<8>();
    if !rest.is_empty() {
        return None;
    }
    steps
        .iter()
        .map(|digits| {
            let digits = str::from_utf8(digits).ok()?;
            Step::from_bytes(u32::from_str_radix(digits, 16).ok()?.to_be_bytes())
        })
        .collect()
}

/// The data of all macros as the keyboard stores it, without the trailer.
pub fn table(macros: &Macros) -> io::Result<Vec<u8>> {
    let steps: usize = macros.iter().map(Vec::len).sum();
    if (COUNT + steps) * 8 > LIMIT {
        return Err(failure(trf!(
            "The macros are too long: {steps} steps of {} possible.",
            "Макросы слишком длинные: шагов {steps}, а помещается {}.",
            LIMIT / 8 - COUNT
        )));
    }
    let mut table = vec![0; FIRST];
    for (index, steps) in macros.iter().enumerate() {
        let offset = if steps.is_empty() {
            [0xff; 4]
        } else {
            (table.len() as u32).to_le_bytes()
        };
        table[index * 4..][..4].copy_from_slice(&offset);
        if steps.is_empty() {
            continue;
        }
        // Each step takes two records.
        table.extend_from_slice(&(steps.len() as u64 * 2).to_le_bytes());
        for step in steps {
            let [low, high] = step.delay.max(MIN_DELAY).to_le_bytes();
            table.extend_from_slice(&[0, 0, step.code, step.kind, low, high, 0, DELAY]);
        }
    }
    Ok(table)
}

/// The HID code of a pressed key from its hardware code: evdev + 8 on Linux, a virtual key code
/// on Windows. Unlike the symbol, it does not depend on the current language.
pub fn recorded(keycode: u32) -> Option<u8> {
    let position = if cfg!(windows) { 2 } else { 1 };
    SCAN_CODES
        .iter()
        .find(|codes| codes[position] == keycode)
        .map(|codes| codes[0] as u8)
}

/// HID, X11 and Windows codes.
#[rustfmt::skip]
const SCAN_CODES: [[u32; 3]; 79] = [
    [0x29, 9, 0x1b], [0x3a, 67, 0x70], [0x3b, 68, 0x71], [0x3c, 69, 0x72], [0x3d, 70, 0x73],
    [0x3e, 71, 0x74], [0x3f, 72, 0x75], [0x40, 73, 0x76], [0x41, 74, 0x77], [0x42, 75, 0x78],
    [0x43, 76, 0x79], [0x44, 95, 0x7a], [0x45, 96, 0x7b], [0x4c, 119, 0x2e], [0x35, 49, 0xc0],
    [0x1e, 10, 0x31], [0x1f, 11, 0x32], [0x20, 12, 0x33], [0x21, 13, 0x34], [0x22, 14, 0x35],
    [0x23, 15, 0x36], [0x24, 16, 0x37], [0x25, 17, 0x38], [0x26, 18, 0x39], [0x27, 19, 0x30],
    [0x2d, 20, 0xbd], [0x2e, 21, 0xbb], [0x2a, 22, 0x08], [0x2b, 23, 0x09], [0x14, 24, 0x51],
    [0x1a, 25, 0x57], [0x08, 26, 0x45], [0x15, 27, 0x52], [0x17, 28, 0x54], [0x1c, 29, 0x59],
    [0x18, 30, 0x55], [0x0c, 31, 0x49], [0x12, 32, 0x4f], [0x13, 33, 0x50], [0x2f, 34, 0xdb],
    [0x30, 35, 0xdd], [0x31, 51, 0xdc], [0x39, 66, 0x14], [0x04, 38, 0x41], [0x16, 39, 0x53],
    [0x07, 40, 0x44], [0x09, 41, 0x46], [0x0a, 42, 0x47], [0x0b, 43, 0x48], [0x0d, 44, 0x4a],
    [0x0e, 45, 0x4b], [0x0f, 46, 0x4c], [0x33, 47, 0xba], [0x34, 48, 0xde], [0x28, 36, 0x0d],
    [0x4b, 112, 0x21], [0xe1, 50, 0xa0], [0x1d, 52, 0x5a], [0x1b, 53, 0x58], [0x06, 54, 0x43],
    [0x19, 55, 0x56], [0x05, 56, 0x42], [0x11, 57, 0x4e], [0x10, 58, 0x4d], [0x36, 59, 0xbc],
    [0x37, 60, 0xbe], [0x38, 61, 0xbf], [0xe5, 62, 0xa1], [0x52, 111, 0x26], [0x4e, 117, 0x22],
    [0xe0, 37, 0xa2], [0xe3, 133, 0x5b], [0xe2, 64, 0xa4], [0x2c, 65, 0x20], [0xe6, 108, 0xa5],
    [0xe4, 105, 0xa3], [0x50, 113, 0x25], [0x51, 116, 0x28], [0x4f, 114, 0x27],
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::FN;
    use std::collections::HashSet;

    #[test]
    fn macros_are_laid_out_like_in_the_vendor_program() {
        let mut macros = Macros::default();
        macros[0] = vec![Step::key(4, true, 300), Step::key(4, false, 1)];
        macros[2] = vec![Step::button(1, true, 10)];
        let table = table(&macros).unwrap();
        assert_eq!(table[..4], [0x90, 1, 0, 0]);
        assert_eq!(table[4..8], [0xff; 4]);
        assert_eq!(table[8..12], [0xa8, 1, 0, 0]);
        assert_eq!(table[12..16], [0xff; 4]);
        assert_eq!(table[40..400], [0; 360]);
        assert_eq!(table[400..408], [4, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(table[408..416], [0, 0, 4, 0xb0, 0x2c, 1, 0, 0x50]);
        assert_eq!(table[416..424], [0, 0, 4, 0x30, 10, 0, 0, 0x50]);
        assert_eq!(table[424], 2);
        assert_eq!(table[432..], [0, 0, 1, 0x90, 10, 0, 0, 0x50]);
    }

    #[test]
    fn long_macros_are_refused() {
        let mut macros = Macros::default();
        macros[0] = vec![Step::key(4, true, 10); LIMIT / 8 - COUNT];
        assert!(table(&macros).is_ok());
        macros[1].push(Step::key(4, true, 10));
        assert!(table(&macros).is_err());
    }

    #[test]
    fn text_form_is_checked() {
        let steps = vec![Step::key(0xe1, true, 50), Step::button(4, false, 65535)];
        assert_eq!(parse(&format(&steps)), Some(steps));
        for invalid in [
            "b00400", "b0040001", "77040032", "b0ff0032", "90030032", "яяяя",
        ] {
            assert_eq!(parse(invalid), None, "{invalid}");
        }
    }

    #[test]
    fn every_key_can_be_recorded() {
        let codes: HashSet<_> = SCAN_CODES.iter().map(|codes| codes[0] as u8).collect();
        let keys: HashSet<_> = KEYS
            .iter()
            .map(|key| key.code)
            .filter(|&code| code != FN)
            .collect();
        assert_eq!(codes, keys);
        for position in [1, 2] {
            let unique: HashSet<_> = SCAN_CODES.iter().map(|codes| codes[position]).collect();
            assert_eq!(unique.len(), SCAN_CODES.len());
        }
    }
}
