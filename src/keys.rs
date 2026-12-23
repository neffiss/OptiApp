//! Keys for the OptiScaler menu. OptiScaler knows them by the numbers that Windows uses, also on Linux.
use crate::win;

/// Keys that type nothing or are the same on every keyboard: their name in Rune, their number and what they are called.
const KEYS: [(&str, u8, &str); 34] = [
    ("Backspace", 0x08, "Backspace"),
    ("Tab", 0x09, "Tab"),
    ("Enter", 0x0D, "Enter"),
    ("Pause", 0x13, "Pause"),
    ("CapsLock", 0x14, "Caps Lock"),
    ("Escape", 0x1B, "Esc"),
    ("Space", 0x20, "Space"),
    ("PageUp", 0x21, "Page Up"),
    ("PageDown", 0x22, "Page Down"),
    ("End", 0x23, "End"),
    ("Home", 0x24, "Home"),
    ("ArrowLeft", 0x25, "Left"),
    ("ArrowUp", 0x26, "Up"),
    ("ArrowRight", 0x27, "Right"),
    ("ArrowDown", 0x28, "Down"),
    ("PrintScreen", 0x2C, "Print Screen"),
    ("Insert", 0x2D, "Insert"),
    ("Delete", 0x2E, "Delete"),
    ("ContextMenu", 0x5D, "Menu"),
    ("NumpadMultiply", 0x6A, "Num *"),
    ("NumpadAdd", 0x6B, "Num +"),
    ("NumpadSubtract", 0x6D, "Num -"),
    ("NumpadDecimal", 0x6E, "Num ."),
    ("NumpadDivide", 0x6F, "Num /"),
    ("NumLock", 0x90, "Num Lock"),
    ("ScrollLock", 0x91, "Scroll Lock"),
    ("AudioVolumeMute", 0xAD, "Mute"),
    ("AudioVolumeDown", 0xAE, "Volume Down"),
    ("AudioVolumeUp", 0xAF, "Volume Up"),
    ("MediaTrackNext", 0xB0, "Next Track"),
    ("MediaTrackPrevious", 0xB1, "Previous Track"),
    ("MediaStop", 0xB2, "Stop"),
    ("MediaPlayPause", 0xB3, "Play/Pause"),
    ("NumpadEnter", 0x0D, "Enter"),
];

/// The number of a pressed key: from its name in Rune, or from what it types. None for a key OptiScaler cannot use.
pub fn number(name: &str, typed: Option<&str>) -> Option<u8> {
    let digit = |prefix: &str| name.strip_prefix(prefix)?.parse::<u8>().ok();
    if let Some((_, number, _)) = KEYS.iter().find(|k| k.0 == name) {
        return Some(*number);
    }
    if let Some(n) = digit("Numpad").filter(|n| *n < 10) {
        return Some(0x60 + n);
    }
    if let Some(n) = digit("F").filter(|n| (1..=24).contains(n)) {
        return Some(0x6F + n);
    }
    // These have the same number on every keyboard, also where a number needs Shift.
    if let Some(n) = digit("Digit") {
        return Some(b'0' + n);
    }
    let letter = typed?.chars().next()?;
    if letter.is_ascii_alphabetic() { Some(letter.to_ascii_uppercase() as u8) } else { win::key_typing(letter) }
}

/// What is printed on the key in the user's keyboard layout, or the key's English name.
pub fn name(number: u8) -> String {
    match number {
        0x60..=0x69 => return format!("Num {}", number - 0x60),
        0x70..=0x87 => return format!("F{}", number - 0x6F),
        _ => {}
    }
    if let Some((_, _, name)) = KEYS.iter().find(|k| k.1 == number) {
        return (*name).into();
    }
    match win::key_letter(number).filter(|c| *c > ' ') {
        Some(letter) => letter.to_uppercase().to_string(),
        None => format!("0x{number:02X}"),
    }
}
