use crate::lang::tr;
use crate::macros;

/// One key of the ANSI layout. Positions and widths are in quarters of a normal key.
pub struct Key {
    pub label: &'static str,
    pub code: u8,
    pub index: u8,
    pub row: u8,
    pub column: u8,
    pub width: u8,
}

const fn key(label: &'static str, code: u8, index: u8, row: u8, column: u8, width: u8) -> Key {
    Key {
        label,
        code,
        index,
        row,
        column,
        width,
    }
}

impl Key {
    pub fn name(&self) -> &'static str {
        if self.label == "Space" {
            tr("Space", "Пробел")
        } else {
            self.label
        }
    }

    pub fn fixed_with_fn(&self) -> bool {
        FIXED_WITH_FN.contains(&self.code)
    }
}

pub const FN: u8 = 0xaf;
/// Keys whose Fn combinations belong to the firmware and cannot be replaced.
const FIXED_WITH_FN: [u8; 29] = [
    0x29, 0x3a, 0x3b, 0x3c, 0x3d, 0x3e, 0x3f, 0x40, 0x41, 0x42, 0x43, 0x44, 0x45, 0x4c, 0x2d, 0x2e,
    0x2b, 0x14, 0x1a, 0x08, 0x15, 0x31, 0x4b, 0x1b, 0x52, 0x4e, 0xe3, FN, 0x51,
];
/// The first byte of a key entry that plays a macro. Then follow its index, mode and count.
pub const MACRO: u8 = 6;
pub const PLAY_ONCE: u8 = 0;
pub const PLAY_TIMES: u8 = 1;
pub const PLAY_TOGGLE: u8 = 2;
pub const KEYS: [Key; 80] = [
    key("Esc", 0x29, 1, 0, 0, 4),
    key("F1", 0x3a, 2, 0, 5, 4),
    key("F2", 0x3b, 3, 0, 9, 4),
    key("F3", 0x3c, 4, 0, 13, 4),
    key("F4", 0x3d, 5, 0, 17, 4),
    key("F5", 0x3e, 6, 0, 22, 4),
    key("F6", 0x3f, 7, 0, 26, 4),
    key("F7", 0x40, 8, 0, 30, 4),
    key("F8", 0x41, 9, 0, 34, 4),
    key("F9", 0x42, 10, 0, 39, 4),
    key("F10", 0x43, 11, 0, 43, 4),
    key("F11", 0x44, 12, 0, 47, 4),
    key("F12", 0x45, 13, 0, 51, 4),
    key("Del", 0x4c, 119, 0, 56, 4),
    key("`", 0x35, 19, 1, 0, 4),
    key("1", 0x1e, 20, 1, 4, 4),
    key("2", 0x1f, 21, 1, 8, 4),
    key("3", 0x20, 22, 1, 12, 4),
    key("4", 0x21, 23, 1, 16, 4),
    key("5", 0x22, 24, 1, 20, 4),
    key("6", 0x23, 25, 1, 24, 4),
    key("7", 0x24, 26, 1, 28, 4),
    key("8", 0x25, 27, 1, 32, 4),
    key("9", 0x26, 28, 1, 36, 4),
    key("0", 0x27, 29, 1, 40, 4),
    key("-", 0x2d, 30, 1, 44, 4),
    key("=", 0x2e, 31, 1, 48, 4),
    key("Backspace", 0x2a, 103, 1, 52, 8),
    key("Tab", 0x2b, 37, 2, 0, 6),
    key("Q", 0x14, 38, 2, 6, 4),
    key("W", 0x1a, 39, 2, 10, 4),
    key("E", 0x08, 40, 2, 14, 4),
    key("R", 0x15, 41, 2, 18, 4),
    key("T", 0x17, 42, 2, 22, 4),
    key("Y", 0x1c, 43, 2, 26, 4),
    key("U", 0x18, 44, 2, 30, 4),
    key("I", 0x0c, 45, 2, 34, 4),
    key("O", 0x12, 46, 2, 38, 4),
    key("P", 0x13, 47, 2, 42, 4),
    key("[", 0x2f, 48, 2, 46, 4),
    key("]", 0x30, 49, 2, 50, 4),
    key("\\", 0x31, 67, 2, 54, 6),
    key("Caps", 0x39, 55, 3, 0, 7),
    key("A", 0x04, 56, 3, 7, 4),
    key("S", 0x16, 57, 3, 11, 4),
    key("D", 0x07, 58, 3, 15, 4),
    key("F", 0x09, 59, 3, 19, 4),
    key("G", 0x0a, 60, 3, 23, 4),
    key("H", 0x0b, 61, 3, 27, 4),
    key("J", 0x0d, 62, 3, 31, 4),
    key("K", 0x0e, 63, 3, 35, 4),
    key("L", 0x0f, 64, 3, 39, 4),
    key(";", 0x33, 65, 3, 43, 4),
    key("'", 0x34, 66, 3, 47, 4),
    key("Enter", 0x28, 85, 3, 51, 9),
    key("PgUp", 0x4b, 118, 3, 61, 4),
    key("Shift", 0xe1, 73, 4, 0, 9),
    key("Z", 0x1d, 74, 4, 9, 4),
    key("X", 0x1b, 75, 4, 13, 4),
    key("C", 0x06, 76, 4, 17, 4),
    key("V", 0x19, 77, 4, 21, 4),
    key("B", 0x05, 78, 4, 25, 4),
    key("N", 0x11, 79, 4, 29, 4),
    key("M", 0x10, 80, 4, 33, 4),
    key(",", 0x36, 81, 4, 37, 4),
    key(".", 0x37, 82, 4, 41, 4),
    key("/", 0x38, 83, 4, 45, 4),
    key("Shift", 0xe5, 84, 4, 49, 7),
    key("↑", 0x52, 101, 4, 57, 4),
    key("PgDn", 0x4e, 121, 4, 61, 4),
    key("Ctrl", 0xe0, 91, 5, 0, 5),
    key("Win", 0xe3, 92, 5, 5, 5),
    key("Alt", 0xe2, 93, 5, 10, 5),
    key("Space", 0x2c, 94, 5, 15, 25),
    key("Alt", 0xe6, 95, 5, 40, 4),
    key("Fn", FN, 96, 5, 44, 4),
    key("Ctrl", 0xe4, 98, 5, 48, 4),
    key("←", 0x50, 99, 5, 53, 4),
    key("↓", 0x51, 100, 5, 57, 4),
    key("→", 0x4f, 102, 5, 61, 4),
];

/// What a key does: the bytes the keyboard stores, or nothing for the original function.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Action(pub Option<[u8; 4]>);

fn keystroke(code: u8) -> [u8; 4] {
    match code {
        0xe0..=0xe7 => [2, 1 << (code - 0xe0), 0, 0],
        _ => [2, 0, code, 0],
    }
}

impl Action {
    pub fn entry(self, key: &Key) -> [u8; 4] {
        // Remapping Fn would leave its layer out of reach.
        let action = self.0.filter(|_| key.code != FN);
        action.unwrap_or_else(|| keystroke(key.code))
    }

    /// The Fn layer entry. Zeros leave the function built into the keyboard.
    pub fn fn_entry(self, key: &Key) -> [u8; 4] {
        if key.fixed_with_fn() {
            [0; 4]
        } else {
            self.entry(key)
        }
    }

    /// Adds the modifiers to a plain keystroke.
    pub fn with_modifiers(self, modifiers: u8) -> Self {
        match self.0 {
            Some([2, own, code, _]) => Self(Some([2, own | modifiers, code, 0])),
            _ => self,
        }
    }

    /// Splits off the modifiers of a combination.
    pub fn split(self) -> (Self, u8) {
        match self.0 {
            Some([2, modifiers, code, _]) if code != 0 => (Self(Some([2, 0, code, 0])), modifiers),
            _ => (self, 0),
        }
    }

    /// Accepts only the actions this program can produce.
    pub fn from_bytes(bytes: [u8; 4]) -> Option<Self> {
        let action = Self(Some(bytes));
        let plain = match bytes {
            [MACRO, _, PLAY_ONCE | PLAY_TOGGLE, 0] | [MACRO, _, PLAY_TIMES, 1..=u8::MAX] => {
                action.macro_choice()
            }
            _ => action.split().0,
        };
        choices()
            .iter()
            .any(|(_, choice)| *choice == plain)
            .then_some(action)
    }

    /// The entry of `choices` for a macro with any way of playing it.
    pub fn macro_choice(self) -> Self {
        match self.0 {
            Some([MACRO, index, ..]) => Self(Some([MACRO, index, PLAY_ONCE, 0])),
            _ => self,
        }
    }
}

const NAMED: [(&str, &str, [u8; 3]); 38] = [
    ("Disable the key", "Отключить клавишу", [5, 3, 0]),
    ("Print Screen", "Print Screen", [2, 0, 0x46]),
    ("Scroll Lock", "Scroll Lock", [2, 0, 0x47]),
    ("Pause", "Pause", [2, 0, 0x48]),
    ("Insert", "Insert", [2, 0, 0x49]),
    ("Home", "Home", [2, 0, 0x4a]),
    ("End", "End", [2, 0, 0x4d]),
    ("Menu", "Меню", [2, 0, 0x65]),
    ("Right Win", "Правый Win", [2, 0x80, 0]),
    ("Left mouse button", "Левая кнопка мыши", [1, 1, 1]),
    ("Right mouse button", "Правая кнопка мыши", [1, 1, 2]),
    ("Middle mouse button", "Средняя кнопка мыши", [1, 1, 4]),
    ("Mouse button 4", "Четвёртая кнопка мыши", [1, 1, 8]),
    ("Mouse button 5", "Пятая кнопка мыши", [1, 1, 16]),
    ("Scroll up", "Колесо вверх", [1, 3, 1]),
    ("Scroll down", "Колесо вниз", [1, 3, 0xff]),
    ("Play or pause", "Воспроизведение или пауза", [3, 0xcd, 0]),
    ("Stop", "Остановить", [3, 0xb7, 0]),
    ("Previous track", "Предыдущий трек", [3, 0xb6, 0]),
    ("Next track", "Следующий трек", [3, 0xb5, 0]),
    ("Volume up", "Громче", [3, 0xe9, 0]),
    ("Volume down", "Тише", [3, 0xea, 0]),
    ("Mute", "Выключить звук", [3, 0xe2, 0]),
    ("Calculator", "Калькулятор", [3, 0x92, 1]),
    ("My computer", "Мой компьютер", [3, 0x94, 1]),
    ("Mail", "Почта", [3, 0x8a, 1]),
    ("Num Lock", "Num Lock", [2, 0, 0x53]),
    ("Num 0", "Num 0", [2, 0, 0x62]),
    ("Num 1", "Num 1", [2, 0, 0x59]),
    ("Num 2", "Num 2", [2, 0, 0x5a]),
    ("Num 3", "Num 3", [2, 0, 0x5b]),
    ("Num 4", "Num 4", [2, 0, 0x5c]),
    ("Num 5", "Num 5", [2, 0, 0x5d]),
    ("Num 6", "Num 6", [2, 0, 0x5e]),
    ("Num 7", "Num 7", [2, 0, 0x5f]),
    ("Num 8", "Num 8", [2, 0, 0x60]),
    ("Num 9", "Num 9", [2, 0, 0x61]),
    ("Num Enter", "Num Enter", [2, 0, 0x58]),
];

/// Everything that can be assigned to a key, starting with its original function.
pub fn choices() -> Vec<(String, Action)> {
    let mut choices = vec![(
        tr("Same as on the key", "Как на клавише").to_owned(),
        Action(None),
    )];
    let named = NAMED.map(|(english, russian, [kind, first, second])| {
        let action = Action(Some([kind, first, second, 0]));
        (tr(english, russian).to_owned(), action)
    });
    choices.extend(named);
    choices.extend((0..macros::COUNT as u8).map(|index| {
        let action = Action(Some([MACRO, index, PLAY_ONCE, 0]));
        (macros::name(index.into()), action)
    }));
    choices.extend(KEYS.iter().filter(|key| key.code != FN).map(|key| {
        let side = match key.code {
            0xe0..=0xe3 => tr("Left ", "Левый "),
            0xe4..=0xe7 => tr("Right ", "Правый "),
            _ => "",
        };
        (
            format!("{side}{}", key.name()),
            Action(Some(keystroke(key.code))),
        )
    }));
    choices
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn keys_are_unique_and_do_not_overlap() {
        let indexes: HashSet<_> = KEYS.iter().map(|key| key.index).collect();
        let codes: HashSet<_> = KEYS.iter().map(|key| key.code).collect();
        assert_eq!((indexes.len(), codes.len()), (KEYS.len(), KEYS.len()));
        // The last two bytes of the 576-byte table hold its trailer.
        assert!(KEYS.iter().all(|key| usize::from(key.index) * 4 + 4 <= 574));
        for pair in KEYS.windows(2).filter(|pair| pair[0].row == pair[1].row) {
            assert!(pair[0].column + pair[0].width <= pair[1].column);
        }
    }

    #[test]
    fn actions_become_table_entries() {
        let find = |code| KEYS.iter().find(|key| key.code == code).unwrap();
        assert_eq!(Action(None).entry(find(0x04)), [2, 0, 4, 0]);
        assert_eq!(Action(None).entry(find(0xe5)), [2, 0x20, 0, 0]);
        let mute = Action(Some([3, 0xe2, 0, 0]));
        assert_eq!(mute.entry(find(0x04)), [3, 0xe2, 0, 0]);
        assert_eq!(mute.entry(find(FN)), [2, 0, FN, 0]);
        assert_eq!(mute.fn_entry(find(0x04)), [3, 0xe2, 0, 0]);
        assert_eq!(mute.fn_entry(find(0x29)), [0; 4]);
        assert_eq!(KEYS.iter().filter(|key| key.fixed_with_fn()).count(), 29);
    }

    #[test]
    fn combinations_are_split_back() {
        let copy = Action(Some([2, 0, 6, 0])).with_modifiers(1);
        assert_eq!(copy, Action(Some([2, 1, 6, 0])));
        assert_eq!(copy.split(), (Action(Some([2, 0, 6, 0])), 1));
        assert_eq!(Action::from_bytes([2, 1, 6, 0]), Some(copy));
        assert_eq!(Action::from_bytes([7, 0, 1, 0]), None);
    }

    #[test]
    fn only_valid_macro_entries_are_accepted() {
        for valid in [[6, 0, 0, 0], [6, 9, 1, 255], [6, 3, 2, 0]] {
            assert_eq!(Action::from_bytes(valid), Some(Action(Some(valid))));
        }
        for invalid in [[6, 10, 0, 0], [6, 0, 1, 0], [6, 0, 2, 5], [6, 0, 3, 0]] {
            assert_eq!(Action::from_bytes(invalid), None);
        }
    }
}
