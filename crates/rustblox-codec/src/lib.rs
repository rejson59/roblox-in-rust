#![forbid(unsafe_code)]

//! # rustblox-codec
//!
//! The three "boring but necessary" codecs RustBlox needs, written from scratch so the
//! workspace stays free of dependencies:
//!
//! * [`lz4`] — LZ4 block compression, used by binary `.rbxl` chunks;
//! * [`inflate`] — DEFLATE/zlib decompression, used by older `.rbxl` chunks;
//! * [`png`] — a PNG encoder for the software renderer's output and a decoder for the images
//!   the Roblox APIs return;
//! * [`checksum`] — CRC-32 and Adler-32, needed by both.
//!
//! Correctness matters more than speed here: everything is written for clarity and is
//! covered by tests with byte vectors generated independently of this implementation.

pub mod checksum;
pub mod inflate;
pub mod lz4;
pub mod png;

pub use checksum::{adler32, crc32};
pub use inflate::{zlib_compress_stored, zlib_decompress};
pub use lz4::{compress_block, decompress_block};
pub use png::{decode_png, encode_png, DecodedImage};
