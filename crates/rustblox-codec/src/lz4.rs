//! LZ4 block compression, as used by modern binary Roblox files.
//!
//! Roblox stores each `.rbxl` chunk as either a *raw* LZ4 block (no frame header, no
//! checksum) or as a raw zlib stream. This module implements the block format:
//!
//! ```text
//! sequence := token literals [offset match_length]
//! token    := (literal_length << 4) | (match_length - 4)
//! ```
//!
//! Lengths of 15 or more are extended with 255-valued bytes. [`compress_block`] only emits
//! literals (a valid LZ4 block that just does not compress); it exists so the binary writer
//! and the round-trip tests have a legal block to produce.

use rustblox_core::{Error, Result};

/// Decompresses one LZ4 block.
///
/// `expected_size` is the size the file declares for the decompressed chunk; it is used for
/// the initial allocation and as a sanity limit on how far the block may expand.
pub fn decompress_block(input: &[u8], expected_size: usize) -> Result<Vec<u8>> {
    let mut output: Vec<u8> = Vec::with_capacity(expected_size.max(16));
    let mut index = 0_usize;

    while index < input.len() {
        let token = input[index];
        index += 1;

        let mut literal_length = (token >> 4) as usize;
        if literal_length == 15 {
            loop {
                let extra = *input
                    .get(index)
                    .ok_or_else(|| Error::new("lz4: truncated literal length"))?
                    as usize;
                index += 1;
                literal_length += extra;
                if extra != 255 {
                    break;
                }
            }
        }

        if literal_length > 0 {
            let end = index
                .checked_add(literal_length)
                .ok_or_else(|| Error::new("lz4: literal length overflow"))?;
            if end > input.len() {
                return Err(Error::new("lz4: truncated literals"));
            }
            output.extend_from_slice(&input[index..end]);
            index = end;
        }

        // The last sequence of a block ends after its literals.
        if index >= input.len() {
            break;
        }

        if index + 2 > input.len() {
            return Err(Error::new("lz4: truncated match offset"));
        }
        let offset = u16::from_le_bytes([input[index], input[index + 1]]) as usize;
        index += 2;

        let mut match_length = (token & 0x0F) as usize;
        if match_length == 15 {
            loop {
                let extra = *input
                    .get(index)
                    .ok_or_else(|| Error::new("lz4: truncated match length"))?
                    as usize;
                index += 1;
                match_length += extra;
                if extra != 255 {
                    break;
                }
            }
        }
        match_length += 4;

        if offset == 0 || offset > output.len() {
            return Err(Error::new(format!(
                "lz4: match offset {} points before the start of the output ({} bytes)",
                offset,
                output.len()
            )));
        }
        if expected_size > 0 && output.len() + match_length > expected_size {
            return Err(Error::new("lz4: block expands past the declared size"));
        }

        // Overlapping copies are legal and common: copy byte by byte.
        let start = output.len() - offset;
        for step in 0..match_length {
            let byte = output[start + step];
            output.push(byte);
        }
    }

    Ok(output)
}

/// Compresses a slice into a literal-only LZ4 block.
///
/// This is the simplest valid encoding: one sequence whose token carries all the literals.
/// It never makes data bigger by more than 0.4%, which is fine for the binary writer.
pub fn compress_block(input: &[u8]) -> Vec<u8> {
    let literal_length = input.len();
    let mut output = Vec::with_capacity(literal_length + literal_length / 255 + 8);

    if literal_length < 15 {
        output.push((literal_length as u8) << 4);
    } else {
        output.push(0xF0);
        let mut remaining = literal_length - 15;
        while remaining >= 255 {
            output.push(255);
            remaining -= 255;
        }
        output.push(remaining as u8);
    }
    output.extend_from_slice(input);
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `[0x15, 'a', 0x01, 0x00, 0x00]` is the textbook example: one literal `a`, then a match
    /// of length 9 at offset 1, which expands to ten `a`s.
    #[test]
    fn decompresses_a_match_run() {
        let block = [0x15_u8, b'a', 0x01, 0x00, 0x00];
        let output = decompress_block(&block, 10).unwrap();
        assert_eq!(output, b"aaaaaaaaaa".to_vec());
    }

    #[test]
    fn decompresses_literals_only() {
        let original = b"the quick brown fox jumps over the lazy dog";
        let block = compress_block(original);
        assert_eq!(decompress_block(&block, original.len()).unwrap(), original.to_vec());
    }

    #[test]
    fn long_literals_use_the_255_extension() {
        let original: Vec<u8> = (0..1000_u32).map(|value| (value % 251) as u8).collect();
        let block = compress_block(&original);
        assert_eq!(decompress_block(&block, original.len()).unwrap(), original);
    }

    #[test]
    fn rejects_an_offset_before_the_output() {
        let block = [0x00_u8, 0x05, 0x00];
        assert!(decompress_block(&block, 8).is_err());
    }

    #[test]
    fn rejects_truncated_input() {
        assert!(decompress_block(&[0xF0], 100).is_err());
        assert!(decompress_block(&[0x10, b'a', 0x01], 4).is_err());
    }
}
