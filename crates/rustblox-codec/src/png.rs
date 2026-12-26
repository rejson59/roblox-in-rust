//! A minimal PNG encoder *and* decoder (8-bit, non-interlaced).
//!
//! The decoder is what lets the client show real Roblox images — avatar headshots come back
//! from `thumbnails.roblox.com` as PNG — without a dependency. It handles greyscale, RGB,
//! palette, greyscale+alpha and RGBA images at 8 bits per channel, all five row filters, and
//! verifies every chunk CRC.
//!
//! The renderer needs to write what it drew to a file that every image viewer and browser
//! understands, without pulling in the `image` crate. PNG's requirements are modest:
//! a signature, an `IHDR` header, one `IDAT` chunk holding a zlib stream of filtered
//! scanlines, and an `IEND` chunk. This encoder emits filter 0 (none) for every row and wraps
//! the pixels in *stored* (uncompressed) DEFLATE blocks, so the output is larger than a
//! proper encoder's but bit-for-bit predictable — which makes it testable.

use crate::checksum::crc32;
use crate::inflate::{zlib_compress_stored, zlib_decompress};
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


/// A decoded image: 8-bit RGBA, top row first.
#[derive(Clone, Debug, PartialEq)]
pub struct DecodedImage {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// `width * height * 4` bytes of RGBA.
    pub pixels: Vec<u8>,
}

impl DecodedImage {
    /// Reads one pixel back as 8-bit channels.
    pub fn pixel(&self, x: u32, y: u32) -> (u8, u8, u8, u8) {
        if x >= self.width || y >= self.height {
            return (0, 0, 0, 0);
        }
        let index = (y as usize * self.width as usize + x as usize) * 4;
        (
            self.pixels[index],
            self.pixels[index + 1],
            self.pixels[index + 2],
            self.pixels[index + 3],
        )
    }
}

/// Decodes a PNG file into RGBA pixels.
pub fn decode_png(bytes: &[u8]) -> Result<DecodedImage> {
    if !bytes.starts_with(&SIGNATURE) {
        return Err(Error::new("png: file does not start with the PNG signature"));
    }

    let mut offset = 8_usize;
    let mut width = 0_u32;
    let mut height = 0_u32;
    let mut bit_depth = 0_u8;
    let mut colour_type = 0_u8;
    let mut interlace = 0_u8;
    let mut palette: Vec<[u8; 3]> = Vec::new();
    let mut transparency: Vec<u8> = Vec::new();
    let mut compressed: Vec<u8> = Vec::new();
    let mut seen_header = false;

    while offset + 8 <= bytes.len() {
        let length = u32::from_be_bytes([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
        ]) as usize;
        let kind: [u8; 4] = [bytes[offset + 4], bytes[offset + 5], bytes[offset + 6], bytes[offset + 7]];
        let data_start = offset + 8;
        let data_end = match data_start.checked_add(length) {
            Some(end) => end,
            None => return Err(Error::new("png: chunk length overflows")),
        };
        if data_end + 4 > bytes.len() {
            return Err(Error::new("png: truncated chunk"));
        }
        let data = &bytes[data_start..data_end];

        let stored_crc = u32::from_be_bytes([
            bytes[data_end],
            bytes[data_end + 1],
            bytes[data_end + 2],
            bytes[data_end + 3],
        ]);
        let mut crc_input = Vec::with_capacity(4 + data.len());
        crc_input.extend_from_slice(&kind);
        crc_input.extend_from_slice(data);
        if crc32(&crc_input) != stored_crc {
            return Err(Error::new(format!(
                "png: {} chunk has a bad CRC",
                String::from_utf8_lossy(&kind)
            )));
        }

        match &kind {
            b"IHDR" => {
                if data.len() < 13 {
                    return Err(Error::new("png: IHDR chunk is too short"));
                }
                width = u32::from_be_bytes([data[0], data[1], data[2], data[3]]);
                height = u32::from_be_bytes([data[4], data[5], data[6], data[7]]);
                bit_depth = data[8];
                colour_type = data[9];
                if data[10] != 0 {
                    return Err(Error::new("png: unknown compression method"));
                }
                if data[11] != 0 {
                    return Err(Error::new("png: unknown filter method"));
                }
                interlace = data[12];
                seen_header = true;
            }
            b"PLTE" => {
                palette.clear();
                for entry in data.chunks(3) {
                    if entry.len() == 3 {
                        palette.push([entry[0], entry[1], entry[2]]);
                    }
                }
            }
            b"tRNS" => transparency = data.to_vec(),
            b"IDAT" => compressed.extend_from_slice(data),
            b"IEND" => break,
            _ => {}
        }
        offset = data_end + 4;
    }

    if !seen_header {
        return Err(Error::new("png: no IHDR chunk"));
    }
    if bit_depth != 8 {
        return Err(Error::new(format!(
            "png: only 8 bits per channel are supported, this image uses {}",
            bit_depth
        )));
    }
    if interlace != 0 {
        return Err(Error::new("png: interlaced images are not supported"));
    }
    if width == 0 || height == 0 {
        return Err(Error::new("png: image has a zero dimension"));
    }
    if compressed.is_empty() {
        return Err(Error::new("png: no IDAT data"));
    }

    let channels = match colour_type {
        0 => 1, // greyscale
        2 => 3, // RGB
        3 => 1, // palette index
        4 => 2, // greyscale + alpha
        6 => 4, // RGBA
        other => {
            return Err(Error::new(format!(
                "png: unsupported colour type {} (truecolour/palette/greyscale with 8 bits only)",
                other
            )))
        }
    };
    if colour_type == 3 && palette.is_empty() {
        return Err(Error::new("png: palette image without a PLTE chunk"));
    }

    let stride = width as usize * channels;
    let expected = height as usize * (stride + 1);
    let raw = zlib_decompress(&compressed)?;
    if raw.len() < expected {
        return Err(Error::new(format!(
            "png: expected {} bytes of pixel data, got {}",
            expected,
            raw.len()
        )));
    }

    // Undo the per-row filters.
    let mut samples = vec![0_u8; height as usize * stride];
    let mut previous = vec![0_u8; stride];
    let mut cursor = 0_usize;
    for row in 0..height as usize {
        let filter = raw[cursor];
        cursor += 1;
        let mut line = raw[cursor..cursor + stride].to_vec();
        cursor += stride;
        unfilter(filter, &mut line, &previous, channels)?;
        samples[row * stride..(row + 1) * stride].copy_from_slice(&line);
        previous = line;
    }

    // Expand to RGBA.
    let pixel_count = width as usize * height as usize;
    let mut pixels = Vec::with_capacity(pixel_count * 4);
    for index in 0..pixel_count {
        match colour_type {
            0 => {
                let grey = samples[index];
                pixels.extend_from_slice(&[grey, grey, grey, 255]);
            }
            2 => {
                let base = index * 3;
                pixels.extend_from_slice(&[
                    samples[base],
                    samples[base + 1],
                    samples[base + 2],
                    255,
                ]);
            }
            3 => {
                let entry = palette
                    .get(samples[index] as usize)
                    .copied()
                    .unwrap_or([0, 0, 0]);
                let alpha = transparency.get(samples[index] as usize).copied().unwrap_or(255);
                pixels.extend_from_slice(&[entry[0], entry[1], entry[2], alpha]);
            }
            4 => {
                let grey = samples[index * 2];
                let alpha = samples[index * 2 + 1];
                pixels.extend_from_slice(&[grey, grey, grey, alpha]);
            }
            _ => {
                let base = index * 4;
                pixels.extend_from_slice(&samples[base..base + 4]);
            }
        }
    }

    Ok(DecodedImage { width, height, pixels })
}

fn unfilter(filter: u8, line: &mut [u8], previous: &[u8], bytes_per_pixel: usize) -> Result<()> {
    match filter {
        0 => {}
        1 => {
            for index in bytes_per_pixel..line.len() {
                line[index] = line[index].wrapping_add(line[index - bytes_per_pixel]);
            }
        }
        2 => {
            for index in 0..line.len() {
                line[index] = line[index].wrapping_add(previous[index]);
            }
        }
        3 => {
            for index in 0..line.len() {
                let left = if index >= bytes_per_pixel {
                    u16::from(line[index - bytes_per_pixel])
                } else {
                    0
                };
                let up = u16::from(previous[index]);
                line[index] = line[index].wrapping_add(((left + up) / 2) as u8);
            }
        }
        4 => {
            for index in 0..line.len() {
                let left = if index >= bytes_per_pixel {
                    line[index - bytes_per_pixel]
                } else {
                    0
                };
                let up = previous[index];
                let up_left = if index >= bytes_per_pixel {
                    previous[index - bytes_per_pixel]
                } else {
                    0
                };
                line[index] = line[index].wrapping_add(paeth(left, up, up_left));
            }
        }
        other => {
            return Err(Error::new(format!("png: unknown filter type {}", other)));
        }
    }
    Ok(())
}

/// The PNG Paeth predictor (RFC 2083, section 6.6).
fn paeth(left: u8, up: u8, up_left: u8) -> u8 {
    let p = i32::from(left) + i32::from(up) - i32::from(up_left);
    let pa = (p - i32::from(left)).abs();
    let pb = (p - i32::from(up)).abs();
    let pc = (p - i32::from(up_left)).abs();
    if pa <= pb && pa <= pc {
        left
    } else if pb <= pc {
        up
    } else {
        up_left
    }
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
    fn decodes_an_rgb_image_with_sub_and_paeth_filters() {
        // 3x2 RGB, row 0 filtered with Sub (1), row 1 with Paeth (4).
        let png = hex(
            "89504e470d0a1a0a0000000d49484452000000030000000208020000001216f14d\
             000000184944415478da63fccfc0c008c62cdc22721ac6727201d10032d00484895e4ea1\
             0000000049454e44ae426082",
        );
        let image = decode_png(&png).unwrap();
        assert_eq!(image.width, 3);
        assert_eq!(image.height, 2);
        assert_eq!(
            image.pixels,
            hex("ff0000ff00ff00ff0000ffff0a141eff28323cff46505aff")
        );
        assert_eq!(image.pixel(0, 0), (255, 0, 0, 255));
        assert_eq!(image.pixel(2, 1), (70, 80, 90, 255));
    }

    #[test]
    fn decodes_a_palette_image_with_an_up_filter() {
        let png = hex(
            "89504e470d0a1a0a0000000d49484452000000020000000208030000004568fd16\
             00000009504c5445ff00000080ffffff0088739a770000000e4944415478da6360606462\
             fa0f000113010576eae9ec0000000049454e44ae426082",
        );
        let image = decode_png(&png).unwrap();
        assert_eq!(image.pixels, hex("ff0000ff0080ffffffff00ffff0000ff"));
        assert_eq!(image.pixel(1, 0), (0, 128, 255, 255));
    }

    #[test]
    fn decodes_rgba_with_average_filter() {
        let png = hex(
            "89504e470d0a1a0a0000000d4948445200000002000000010806000000f4227f8a\
             000000114944415478da6366646266616565630300009500244dd28ac50000000049454e\
             44ae426082",
        );
        let image = decode_png(&png).unwrap();
        assert_eq!(image.pixels, hex("0102030405060708"));
    }

    #[test]
    fn round_trips_through_our_own_encoder() {
        let pixels = vec![
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
        ];
        let png = encode_png(2, 2, &pixels).unwrap();
        let image = decode_png(&png).unwrap();
        assert_eq!(image.width, 2);
        assert_eq!(image.height, 2);
        assert_eq!(image.pixels, pixels);
    }

    #[test]
    fn rejects_broken_or_unsupported_images() {
        assert!(decode_png(b"not a png").is_err());
        // A 1x1 image whose IDAT CRC is wrong.
        let mut png = encode_png(1, 1, &[1, 2, 3, 4]).unwrap();
        let last = png.len() - 20;
        png[last] ^= 0xFF;
        assert!(decode_png(&png).is_err());
    }

    #[test]
    fn larger_images_keep_the_signature_and_end_chunk() {
        let pixels = vec![128_u8; 40 * 30 * 4];
        let png = encode_png(40, 30, &pixels).unwrap();
        assert_eq!(&png[..8], &SIGNATURE);
        assert_eq!(&png[png.len() - 8..png.len() - 4], b"IEND");
    }
}
