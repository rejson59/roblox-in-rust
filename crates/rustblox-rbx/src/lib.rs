#![forbid(unsafe_code)]

//! # rustblox-rbx
//!
//! Reading and writing Roblox place/model files without Roblox Studio.
//!
//! Two container formats exist and both are supported:
//!
//! | Format | Extension | Encoding | Module |
//! |---|---|---|---|
//! | XML place | `.rbxlx` | text, `<roblox><Item class=...>` | [`place_xml`] |
//! | XML model | `.rbxmx` | text, same shape | [`place_xml`] |
//! | Binary place | `.rbxl` | chunks, LZ4 or zlib compressed | [`binary`] |
//! | Binary model | `.rbxm` | same as `.rbxl` | [`binary`] |
//!
//! The compression layers (LZ4, zlib) live in the `rustblox-codec` crate; [`load`] picks the
//! right reader for you, by extension first and by magic bytes second.
//!
//! ```no_run
//! let tree = rustblox_rbx::load("examples/baseplate.rbxlx")?;
//! println!("{} instances", tree.count());
//! # Ok::<(), rustblox_core::Error>(())
//! ```

pub mod binary;
pub mod place_xml;
pub mod xml;

use rustblox_core::{Error, Instance, Result};
use std::path::Path;

/// The magic bytes every binary Roblox file starts with.
pub const BINARY_MAGIC: &[u8] = b"<roblox!";

/// How a file is stored on disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// `.rbxlx` — XML place.
    PlaceXml,
    /// `.rbxmx` — XML model.
    ModelXml,
    /// `.rbxl` — binary place.
    PlaceBinary,
    /// `.rbxm` — binary model.
    ModelBinary,
}

impl Format {
    /// Guesses the format from a file name.
    pub fn from_path(path: impl AsRef<Path>) -> Option<Format> {
        let extension = path.as_ref().extension()?.to_str()?.to_ascii_lowercase();
        match extension.as_str() {
            "rbxlx" => Some(Format::PlaceXml),
            "rbxmx" => Some(Format::ModelXml),
            "rbxl" => Some(Format::PlaceBinary),
            "rbxm" => Some(Format::ModelBinary),
            _ => None,
        }
    }

    /// Guesses the format from the file's first bytes (`<roblox!` or an XML declaration).
    pub fn from_bytes(bytes: &[u8]) -> Option<Format> {
        if bytes.starts_with(BINARY_MAGIC) {
            return Some(Format::PlaceBinary);
        }
        let head = String::from_utf8_lossy(&bytes[..bytes.len().min(64)]);
        if head.contains("<roblox") {
            return Some(Format::PlaceXml);
        }
        if head.trim_start().starts_with("<?xml") || head.trim_start().starts_with("<roblox") {
            return Some(Format::PlaceXml);
        }
        None
    }

    /// Whether the format is a text file.
    pub fn is_xml(self) -> bool {
        matches!(self, Format::PlaceXml | Format::ModelXml)
    }
}

/// Reads a place or model file of any supported format.
pub fn load(path: impl AsRef<Path>) -> Result<Instance> {
    let path = path.as_ref();
    let bytes = std::fs::read(path)?;
    let format = Format::from_path(path)
        .or_else(|| Format::from_bytes(&bytes))
        .ok_or_else(|| Error::new(format!("{}: not a Roblox place or model file", path.display())))?;
    load_bytes(&bytes, format).map_err(|error| error.context(path.display().to_string()))
}

/// Reads a place or model from memory.
pub fn load_bytes(bytes: &[u8], format: Format) -> Result<Instance> {
    match format {
        Format::PlaceXml | Format::ModelXml => place_xml::parse(bytes),
        Format::PlaceBinary | Format::ModelBinary => binary::parse(bytes),
    }
}

/// Writes a place tree as `.rbxlx` XML.
pub fn save_xml(tree: &Instance) -> String {
    place_xml::write(tree)
}

/// Writes a place tree as a binary `.rbxl` (uncompressed chunks; see [`binary::write`]).
pub fn save_binary(tree: &Instance) -> Result<Vec<u8>> {
    binary::write(tree)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_from_extension() {
        assert_eq!(Format::from_path("a.rbxlx"), Some(Format::PlaceXml));
        assert_eq!(Format::from_path("B.RBXL"), Some(Format::PlaceBinary));
        assert_eq!(Format::from_path("model.rbxm"), Some(Format::ModelBinary));
        assert_eq!(Format::from_path("notes.txt"), None);
    }

    #[test]
    fn format_from_magic_bytes() {
        assert_eq!(Format::from_bytes(b"<roblox!x"), Some(Format::PlaceBinary));
        assert_eq!(Format::from_bytes(b"<?xml version=\"1.0\"?><roblox>"), Some(Format::PlaceXml));
        assert_eq!(Format::from_bytes(b"hello"), None);
    }
}
