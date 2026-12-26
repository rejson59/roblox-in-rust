//! A minimal PNG encoder (8-bit RGBA, no interlacing, no filtering).
//!
//! The renderer needs to write what it drew to a file that every image viewer and browser
//! understands, without pulling in the `image` crate. PNG's requirements are modest:
//! a signature, an `IHDR` header, one `IDAT` chunk holding a zlib stream of filtered
//! scanlines, and an `IEND` chunk. This encoder emits filter 0 (none) for every row and wraps
//! the pixels in *stored* (uncompressed) DEFLATE blocks, so the output is larger than a
//! proper encoder's but bit-for-bit predictable — which makes it testable.

use crate::checksum::crc32;
use crate::inflate::zlib_compress_stored;
use rustblox_core::{Error, Result};

const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// Encodes raw RGBA pixels as a PNG file.
///
/// `rgba` must hold `width * height * 4` bytes in row-major order, top row first.
pub fn encode_png(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>> {
    if width == 0 || height == 0 {
        return Err(Error::new("png: image has a zero dimension"));
    }
    let expected = width as usize * height as usize * 4;
    if rgba.len() != expected {
        return Err(Error::new(format!(
            "png: expected {} bytes of RGBA for {}x{}, got {}",
            expected,
            width,
            height,
            rgba.len()
        )));
    }

    // PNG scanlines: each row is prefixed with a filter type byte (0 = none).
    let stride = width as usize * 4;
    let mut scanlines = Vec::with_capacity(height as usize * (stride + 1));
    for row in 0..height as usize {
        scanlines.push(0);
        scanlines.extend_from_slice(&rgba[row * stride..(row + 1) * stride]);
    }

    let mut header = Vec::with_capacity(13);
    header.extend_from_slice(&width.to_be_bytes());
    header.extend_from_slice(&height.to_be_bytes());
    header.push(8); // bit depth
    header.push(6); // colour type: truecolour with alpha
    header.push(0); // compression: deflate
    header.push(0); // filter method: adaptive
    header.push(0); // interlace: none

    let mut output = Vec::with_capacity(scanlines.len() + 128);
    output.extend_from_slice(&SIGNATURE);
    write_chunk(&mut output, b"IHDR", &header);
    write_chunk(&mut output, b"IDAT", &zlib_compress_stored(&scanlines));
    write_chunk(&mut output, b"IEND", &[]);
    Ok(output)
}

fn write_chunk(output: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    output.extend_from_slice(&(data.len() as u32).to_be_bytes());
    output.extend_from_slice(kind);
    output.extend_from_slice(data);
    let mut crc_input = Vec::with_capacity(4 + data.len());
    crc_input.extend_from_slice(kind);
    crc_input.extend_from_slice(data);
    output.extend_from_slice(&crc32(&crc_input).to_be_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn encodes_a_two_by_two_image_exactly() {
        // red, green / blue, white
        let pixels = [255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255];
        let png = encode_png(2, 2, &pixels).unwrap();
        let expected = hex("89504e470d0a1a0a\
             0000000d494844520000000200000002080600000072b60d24\
             0000001d494441547801011200edff00ff0000ff00ff00ff000000ffffffffffff49c809f7adab561b\
             0000000049454e44ae426082");
        assert_eq!(png, expected);
    }

    #[test]
    fn rejects_a_wrong_pixel_count() {
        assert!(encode_png(2, 2, &[0; 15]).is_err());
        assert!(encode_png(0, 4, &[]).is_err());
    }

    #[test]
    fn larger_images_keep_the_signature_and_end_chunk() {
        let pixels = vec![128_u8; 40 * 30 * 4];
        let png = encode_png(40, 30, &pixels).unwrap();
        assert_eq!(&png[..8], &SIGNATURE);
        assert_eq!(&png[png.len() - 8..png.len() - 4], b"IEND");
    }
}
