//! DEFLATE (RFC 1951) and zlib (RFC 1950) decompression, plus a stored-block compressor.
//!
//! Binary Roblox files written before the LZ4 switch wrap every chunk in a zlib stream, so a
//! place-file reader needs a full DEFLATE decoder: fixed Huffman blocks, dynamic Huffman
//! blocks and stored blocks. The decoder follows the structure of Mark Adler's `puff.c`
//! (canonical Huffman codes decoded bit by bit), which is short and easy to trust.
//!
//! [`zlib_compress_stored`] is the compressor counterpart: it emits stored (uncompressed)
//! blocks inside a valid zlib wrapper. It is used by the PNG encoder and by the round-trip
//! tests, not for saving space.

use crate::checksum::adler32;
use rustblox_core::{Error, Result};

/// Length codes 257..=285: base length for each code.
const LENGTH_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];

/// Extra bits consumed by each length code.
const LENGTH_EXTRA: [u32; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];

/// Distance codes 0..=29: base distance for each code.
const DISTANCE_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049,
    3073, 4097, 6145, 8193, 12289, 16385, 24577,
];

/// Extra bits consumed by each distance code.
const DISTANCE_EXTRA: [u32; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];

/// The order in which the code-length code lengths are stored in a dynamic block.
const CODE_LENGTH_ORDER: [usize; 19] =
    [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

/// Decompresses a zlib stream (two-byte header, DEFLATE data, Adler-32 trailer).
pub fn zlib_decompress(input: &[u8]) -> Result<Vec<u8>> {
    if input.len() < 6 {
        return Err(Error::new("zlib: stream is too short to hold a header and a trailer"));
    }
    let cmf = input[0];
    let flg = input[1];
    if cmf & 0x0F != 8 {
        return Err(Error::new("zlib: not a DEFLATE stream (CM is not 8)"));
    }
    if (u16::from(cmf) << 8 | u16::from(flg)) % 31 != 0 {
        return Err(Error::new("zlib: header check bits do not match"));
    }
    if flg & 0x20 != 0 {
        return Err(Error::new("zlib: preset dictionaries are not supported"));
    }

    let body_end = input.len() - 4;
    let mut inflater = Inflater::new(&input[2..body_end]);
    let output = inflater.run()?;

    let trailer = &input[body_end..];
    let expected =
        u32::from_be_bytes([trailer[0], trailer[1], trailer[2], trailer[3]]);
    let actual = adler32(&output);
    if expected != actual {
        return Err(Error::new(format!(
            "zlib: adler32 mismatch (expected {:08X}, computed {:08X})",
            expected, actual
        )));
    }
    Ok(output)
}

/// Wraps `data` in a zlib stream made of stored (uncompressed) DEFLATE blocks.
pub fn zlib_compress_stored(data: &[u8]) -> Vec<u8> {
    let mut output = Vec::with_capacity(data.len() + data.len() / 65_535 * 5 + 16);
    output.push(0x78);
    output.push(0x01);

    if data.is_empty() {
        // One empty final stored block.
        output.extend_from_slice(&[0x01, 0x00, 0x00, 0xFF, 0xFF]);
    } else {
        let mut offset = 0;
        while offset < data.len() {
            let length = (data.len() - offset).min(65_535);
            let is_final = offset + length >= data.len();
            output.push(u8::from(is_final));
            output.push((length & 0xFF) as u8);
            output.push(((length >> 8) & 0xFF) as u8);
            output.push((!length & 0xFF) as u8);
            output.push(((!length >> 8) & 0xFF) as u8);
            output.extend_from_slice(&data[offset..offset + length]);
            offset += length;
        }
    }

    let checksum = adler32(data);
    output.extend_from_slice(&checksum.to_be_bytes());
    output
}

struct BitReader<'a> {
    data: &'a [u8],
    bit_position: usize,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        BitReader { data, bit_position: 0 }
    }

    fn read_bit(&mut self) -> Result<u32> {
        let byte_index = self.bit_position / 8;
        let byte = *self
            .data
            .get(byte_index)
            .ok_or_else(|| Error::new("inflate: unexpected end of stream"))?;
        let bit = (byte >> (self.bit_position % 8)) & 1;
        self.bit_position += 1;
        Ok(u32::from(bit))
    }

    fn read_bits(&mut self, count: u32) -> Result<u32> {
        let mut value = 0_u32;
        for index in 0..count {
            value |= self.read_bit()? << index;
        }
        Ok(value)
    }

    fn align_to_byte(&mut self) {
        self.bit_position = (self.bit_position + 7) & !7;
    }
}

/// A canonical Huffman table, stored as the symbol counts per code length plus the symbols
/// sorted by code, exactly like `puff.c`.
struct Huffman {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl Huffman {
    fn new(lengths: &[u8]) -> Result<Huffman> {
        let mut counts = [0_u16; 16];
        for &length in lengths {
            if length as usize >= counts.len() {
                return Err(Error::new("inflate: code length out of range"));
            }
            counts[length as usize] += 1;
        }
        counts[0] = 0;

        let mut offsets = [0_u16; 16];
        for length in 1..16 {
            offsets[length] = offsets[length - 1] + counts[length - 1];
        }

        let mut symbols = vec![0_u16; lengths.len()];
        for (symbol, &length) in lengths.iter().enumerate() {
            if length != 0 {
                let slot = offsets[length as usize] as usize;
                if slot >= symbols.len() {
                    return Err(Error::new("inflate: Huffman table overflow"));
                }
                symbols[slot] = symbol as u16;
                offsets[length as usize] += 1;
            }
        }
        Ok(Huffman { counts, symbols })
    }

    fn decode(&self, bits: &mut BitReader<'_>) -> Result<u16> {
        let mut code: i32 = 0;
        let mut first: i32 = 0;
        let mut index: i32 = 0;
        for length in 1..16 {
            code |= bits.read_bit()? as i32;
            let count = self.counts[length] as i32;
            if code - first < count {
                let position = index + (code - first);
                let symbol = self
                    .symbols
                    .get(position as usize)
                    .ok_or_else(|| Error::new("inflate: Huffman symbol out of range"))?;
                return Ok(*symbol);
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err(Error::new("inflate: invalid Huffman code"))
    }
}

struct Inflater<'a> {
    bits: BitReader<'a>,
    output: Vec<u8>,
}

impl<'a> Inflater<'a> {
    fn new(data: &'a [u8]) -> Self {
        Inflater { bits: BitReader::new(data), output: Vec::new() }
    }

    fn run(&mut self) -> Result<Vec<u8>> {
        loop {
            let is_final = self.bits.read_bit()? == 1;
            let block_type = self.bits.read_bits(2)?;
            match block_type {
                0 => self.read_stored()?,
                1 => {
                    let (literal, distance) = fixed_tables()?;
                    self.read_compressed(&literal, &distance)?;
                }
                2 => {
                    let (literal, distance) = self.read_dynamic_tables()?;
                    self.read_compressed(&literal, &distance)?;
                }
                _ => return Err(Error::new("inflate: reserved block type")),
            }
            if is_final {
                break;
            }
        }
        Ok(std::mem::take(&mut self.output))
    }

    fn read_stored(&mut self) -> Result<()> {
        self.bits.align_to_byte();
        let length = self.bits.read_bits(16)? as usize;
        let complement = self.bits.read_bits(16)? as usize;
        if length != (!complement & 0xFFFF) {
            return Err(Error::new("inflate: stored block length check failed"));
        }
        for _ in 0..length {
            let byte = self.bits.read_bits(8)? as u8;
            self.output.push(byte);
        }
        Ok(())
    }

    fn read_compressed(&mut self, literal: &Huffman, distance: &Huffman) -> Result<()> {
        loop {
            let symbol = literal.decode(&mut self.bits)?;
            if symbol < 256 {
                self.output.push(symbol as u8);
                continue;
            }
            if symbol == 256 {
                return Ok(());
            }

            let length_index = (symbol - 257) as usize;
            if length_index >= LENGTH_BASE.len() {
                return Err(Error::new("inflate: invalid length symbol"));
            }
            let length = LENGTH_BASE[length_index] as usize
                + self.bits.read_bits(LENGTH_EXTRA[length_index])? as usize;

            let distance_symbol = distance.decode(&mut self.bits)? as usize;
            if distance_symbol >= DISTANCE_BASE.len() {
                return Err(Error::new("inflate: invalid distance symbol"));
            }
            let distance_value = DISTANCE_BASE[distance_symbol] as usize
                + self.bits.read_bits(DISTANCE_EXTRA[distance_symbol])? as usize;

            if distance_value == 0 || distance_value > self.output.len() {
                return Err(Error::new("inflate: distance points before the output"));
            }
            let start = self.output.len() - distance_value;
            for step in 0..length {
                let byte = self.output[start + step];
                self.output.push(byte);
            }
        }
    }

    fn read_dynamic_tables(&mut self) -> Result<(Huffman, Huffman)> {
        let literal_count = self.bits.read_bits(5)? as usize + 257;
        let distance_count = self.bits.read_bits(5)? as usize + 1;
        let code_length_count = self.bits.read_bits(4)? as usize + 4;
        if code_length_count > 19 {
            return Err(Error::new("inflate: too many code length codes"));
        }

        let mut code_lengths = [0_u8; 19];
        for index in 0..code_length_count {
            code_lengths[CODE_LENGTH_ORDER[index]] = self.bits.read_bits(3)? as u8;
        }
        let code_length_table = Huffman::new(&code_lengths)?;

        let total = literal_count + distance_count;
        let mut lengths: Vec<u8> = Vec::with_capacity(total);
        while lengths.len() < total {
            let symbol = code_length_table.decode(&mut self.bits)?;
            match symbol {
                0..=15 => lengths.push(symbol as u8),
                16 => {
                    let previous = *lengths
                        .last()
                        .ok_or_else(|| Error::new("inflate: repeat code with no previous length"))?;
                    let repeat = 3 + self.bits.read_bits(2)? as usize;
                    for _ in 0..repeat {
                        lengths.push(previous);
                    }
                }
                17 => {
                    let repeat = 3 + self.bits.read_bits(3)? as usize;
                    for _ in 0..repeat {
                        lengths.push(0);
                    }
                }
                18 => {
                    let repeat = 11 + self.bits.read_bits(7)? as usize;
                    for _ in 0..repeat {
                        lengths.push(0);
                    }
                }
                _ => return Err(Error::new("inflate: invalid code length symbol")),
            }
        }
        if lengths.len() != total {
            return Err(Error::new("inflate: code lengths overflow the declared table"));
        }

        let literal = Huffman::new(&lengths[..literal_count])?;
        let distance = Huffman::new(&lengths[literal_count..])?;
        Ok((literal, distance))
    }
}

fn fixed_tables() -> Result<(Huffman, Huffman)> {
    let mut literal_lengths = [0_u8; 288];
    for (symbol, length) in literal_lengths.iter_mut().enumerate() {
        *length = match symbol {
            0..=143 => 8,
            144..=255 => 9,
            256..=279 => 7,
            _ => 8,
        };
    }
    let literal = Huffman::new(&literal_lengths)?;
    let distance = Huffman::new(&[5_u8; 30])?;
    Ok((literal, distance))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_round_trip() {
        let data = b"RustBlox stores this verbatim".to_vec();
        let compressed = zlib_compress_stored(&data);
        assert_eq!(compressed[0], 0x78);
        assert_eq!(zlib_decompress(&compressed).unwrap(), data);
    }

    #[test]
    fn stored_round_trip_across_block_boundaries() {
        let data: Vec<u8> = (0..200_000_u32).map(|value| (value % 256) as u8).collect();
        let compressed = zlib_compress_stored(&data);
        assert_eq!(zlib_decompress(&compressed).unwrap(), data);
    }

    #[test]
    fn empty_stream() {
        let compressed = zlib_compress_stored(b"");
        assert_eq!(zlib_decompress(&compressed).unwrap(), Vec::<u8>::new());
    }

    #[test]
    fn rejects_a_bad_header() {
        assert!(zlib_decompress(&[0x00, 0x00, 0x00, 0x00, 0x00, 0x00]).is_err());
        assert!(zlib_decompress(&[0x78, 0x9C]).is_err());
    }

    #[test]
    fn rejects_a_corrupted_checksum() {
        let mut compressed = zlib_compress_stored(b"checksum me");
        let last = compressed.len() - 1;
        compressed[last] ^= 0xFF;
        assert!(zlib_decompress(&compressed).is_err());
    }

    fn hex(text: &str) -> Vec<u8> {
        let digits: Vec<u8> = text.bytes().filter(|byte| byte.is_ascii_hexdigit()).collect();
        digits
            .chunks(2)
            .map(|pair| {
                let high = (pair[0] as char).to_digit(16).unwrap_or(0) as u8;
                let low = (pair[1] as char).to_digit(16).unwrap_or(0) as u8;
                high * 16 + low
            })
            .collect()
    }

    // The three vectors below were produced by Python's `zlib.compress` (levels 0, 1 and 6)
    // and each starts with a different DEFLATE block type: stored, fixed Huffman, dynamic
    // Huffman. Together they exercise every path of the decoder.

    #[test]
    fn decodes_a_stored_block() {
        let compressed = hex("7801011700e8ff68656c6c6f2068656c6c6f2068656c6c6f2068656c6c6f680308b1");
        let output = zlib_decompress(&compressed).unwrap();
        assert_eq!(output, b"hello hello hello hello".to_vec());
    }

    #[test]
    fn decodes_a_fixed_huffman_block() {
        let compressed = hex(
            "78010b2a2d2e71cac9afb052485408ca4f02b21492733253f34a74148a52cb8b324b4a52f31432f3\
             148280ea14017889104a",
        );
        let output = zlib_decompress(&compressed).unwrap();
        assert_eq!(output, b"RustBlox: a Roblox client, rewritten in Rust!".to_vec());
    }

    #[test]
    fn decodes_a_dynamic_huffman_block() {
        let compressed = hex(
            "789c15905bb2844008433734e502dc0da3a911bd4354e26b567f697ee82ae0249d0eabcb080938\
             48674c44e0463267775069a7080b0a115bc784bb60a2210c9983cece346a70251d8bdc03df9ba9\
             74a771fed83013af8884d5c6e925d7650364dce815b2a96688aecdf7c1027a03237ee4d4f56189\
             c5aacad62f5c9f494f1662091b03c61df6733cc80776c56b2f9739ab2b33519e6bf1af8e38d892\
             a9559647bfd9a36b4fc255bab4fa7adea8a7488b4a42b7e268fd39e5088db8e7dc2c7d643b08f7\
             decb826fdf8a0795503e154e7f3582c2b855abba9c38a2bd4d79be58e83b5bd2e4758e0b8afff6\
             265b9892bed68ad5e293fdf7fc07f997a980",
        );
        let output = zlib_decompress(&compressed).unwrap();
        assert_eq!(output.len(), 407, "unexpected dynamic-block payload length");
        let text = String::from_utf8(output).unwrap();
        assert!(text.starts_with(".epitaoetteeuooionhoenexesosjiieotsavtoeanotennq."));
        assert!(text.ends_with("aangs:mv"));
    }
}
