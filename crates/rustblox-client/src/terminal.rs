//! The terminal: raw mode, size, escape sequences and key decoding.
//!
//! The client is a real interactive application — it takes over the alternate screen, reads
//! keys without waiting for Enter and paints the viewport in 24-bit colour — and all of that is
//! done with escape sequences plus `stty`, so the crate stays dependency-free and builds
//! anywhere `std` does. On a terminal without `stty` the client still runs, it just needs Enter
//! after every key and leaves the cursor visible.

use rustblox_core::{Error, Result};
use std::io::{self, Read, Write};
use std::process::{Command, Stdio};

/// Entering the alternate screen restores the user's scrollback on exit.
const ENTER_SCREEN: &str = "\x1b[?1049h\x1b[?25l";
/// Leaving it, and putting the cursor back.
const LEAVE_SCREEN: &str = "\x1b[?25h\x1b[?1049l";

/// A terminal in raw mode; dropping it restores everything.
pub struct Terminal {
    raw: bool,
}

impl Terminal {
    /// Switches to the alternate screen and, when `stty` works, to raw mode.
    pub fn attach() -> Result<Terminal> {
        let raw = Command::new("stty")
            .args(["raw", "-echo"])
            .stdin(Stdio::inherit())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|status| status.success())
            .unwrap_or(false);
        print!("{}", ENTER_SCREEN);
        io::stdout().flush()?;
        Ok(Terminal { raw })
    }

    /// Whether raw mode is in effect.
    pub fn is_raw(&self) -> bool {
        self.raw
    }

    /// Restores the terminal; safe to call more than once.
    pub fn restore(&mut self) {
        if self.raw {
            let _ = Command::new("stty")
                .arg("sane")
                .stdin(Stdio::inherit())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            self.raw = false;
        }
        print!("{}", LEAVE_SCREEN);
        let _ = io::stdout().flush();
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        self.restore();
    }
}

/// The size of the terminal as `(columns, rows)`.
///
/// `stty size` is asked first because it follows window resizes; the environment and finally a
/// 100x32 default cover the cases where there is no terminal attached.
pub fn size() -> (u32, u32) {
    if let Ok(output) = Command::new("stty")
        .arg("size")
        .stdin(Stdio::inherit())
        .stderr(Stdio::null())
        .output()
    {
        let text = String::from_utf8_lossy(&output.stdout);
        let mut parts = text.split_whitespace();
        if let (Some(rows), Some(columns)) = (parts.next(), parts.next()) {
            if let (Ok(rows), Ok(columns)) = (rows.parse::<u32>(), columns.parse::<u32>()) {
                if columns > 0 && rows > 0 {
                    return (columns, rows);
                }
            }
        }
    }
    let columns = std::env::var("COLUMNS").ok().and_then(|text| text.parse().ok()).unwrap_or(100);
    let rows = std::env::var("LINES").ok().and_then(|text| text.parse().ok()).unwrap_or(32);
    (columns, rows)
}

/// One key press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// A printable character.
    Char(char),
    /// Arrow up.
    Up,
    /// Arrow down.
    Down,
    /// Arrow left.
    Left,
    /// Arrow right.
    Right,
    /// Enter / return.
    Enter,
    /// A bare escape.
    Escape,
    /// Space.
    Space,
    /// Tab.
    Tab,
    /// Backspace / delete.
    Backspace,
    /// Something the client does not use.
    Unknown,
}

/// Decodes the bytes a terminal sends into key presses.
///
/// A terminal sends arrow keys as `ESC [ A`..`ESC [ D`, and the whole sequence usually arrives
/// in one read, which is why this works on a byte slice rather than on a stream.
pub fn parse_keys(bytes: &[u8]) -> Vec<Key> {
    let mut keys = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        match byte {
            0x1b => {
                match bytes.get(index + 1) {
                    Some(b'[') | Some(b'O') => {
                        let mut cursor = index + 2;
                        // Skip numeric parameters such as the "3" in "ESC [ 3 ~".
                        while matches!(bytes.get(cursor), Some(b'0'..=b'9') | Some(b';')) {
                            cursor += 1;
                        }
                        let key = match bytes.get(cursor) {
                            Some(b'A') => Key::Up,
                            Some(b'B') => Key::Down,
                            Some(b'C') => Key::Right,
                            Some(b'D') => Key::Left,
                            Some(b'H') => Key::Up,
                            Some(b'F') => Key::Down,
                            _ => Key::Unknown,
                        };
                        keys.push(key);
                        index = cursor + 1;
                    }
                    _ => {
                        keys.push(Key::Escape);
                        index += 1;
                    }
                }
            }
            b'\r' | b'\n' => {
                keys.push(Key::Enter);
                index += 1;
            }
            b'\t' => {
                keys.push(Key::Tab);
                index += 1;
            }
            0x7f | 0x08 => {
                keys.push(Key::Backspace);
                index += 1;
            }
            b' ' => {
                keys.push(Key::Space);
                index += 1;
            }
            0x20..=0x7e => {
                keys.push(Key::Char(byte as char));
                index += 1;
            }
            _ => {
                // A UTF-8 sequence: decode as much as is there and take the first character.
                match std::str::from_utf8(&bytes[index..]) {
                    Ok(text) => match text.chars().next() {
                        Some(character) => {
                            keys.push(Key::Char(character));
                            index += character.len_utf8();
                        }
                        None => index += 1,
                    },
                    Err(error) => {
                        let valid = error.valid_up_to().max(1);
                        keys.push(Key::Unknown);
                        index += valid;
                    }
                }
            }
        }
    }
    keys
}

/// Blocks until at least one key arrives.
pub fn read_keys() -> Result<Vec<Key>> {
    let mut buffer = [0_u8; 64];
    let count = io::stdin().read(&mut buffer)?;
    if count == 0 {
        return Err(Error::new("the terminal closed"));
    }
    Ok(parse_keys(&buffer[..count]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_letters_and_navigation() {
        assert_eq!(parse_keys(b"wasd"), vec![
            Key::Char('w'),
            Key::Char('a'),
            Key::Char('s'),
            Key::Char('d')
        ]);
        assert_eq!(
            parse_keys(b"\x1b[A\x1b[B\x1b[C\x1b[D"),
            vec![Key::Up, Key::Down, Key::Right, Key::Left]
        );
    }

    #[test]
    fn separates_escape_from_escape_sequences() {
        assert_eq!(parse_keys(b"\x1b"), vec![Key::Escape]);
        assert_eq!(parse_keys(b"\x1bq"), vec![Key::Escape, Key::Char('q')]);
    }

    #[test]
    fn decodes_control_keys() {
        assert_eq!(
            parse_keys(b"\r\t\x7f "),
            vec![Key::Enter, Key::Tab, Key::Backspace, Key::Space]
        );
    }

    #[test]
    fn skips_numeric_escape_parameters() {
        // "ESC [ 3 ~" is the delete key, which RustBlox does not use.
        assert_eq!(parse_keys(b"\x1b[3~"), vec![Key::Unknown]);
    }

    #[test]
    fn decodes_utf8_characters() {
        let keys = parse_keys("ą".as_bytes());
        assert_eq!(keys, vec![Key::Char('ą')]);
    }
}
