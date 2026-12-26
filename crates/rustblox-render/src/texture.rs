//! Textures: an RGBA image the rasteriser samples once per pixel.
//!
//! Roblox draws a `Texture`/`Decal` by multiplying the part's colour by the image, with the
//! image repeated every `StudsPerTileU`/`StudsPerTileV` studs. RustBlox does the same thing:
//! [`Scene`](crate::Scene) carries the tile size, every [`Face`](crate::Face) carries the
//! coordinates, and [`Texture::sample`] does wrapped bilinear filtering.
//!
//! ```no_run
//! use rustblox_render::Texture;
//!
//! // Any PNG will do: the decoder lives in `rustblox-codec`, so no image crate is needed.
//! let bytes = std::fs::read("brick.png")?;
//! let texture = Texture::decode_png(&bytes)?;
//! # Ok::<(), rustblox_core::Error>(())
//! ```

use rustblox_core::{Color3, Error, Result};

/// An RGBA8 image used as a texture.
#[derive(Clone, Debug, PartialEq)]
pub struct Texture {
    /// Width in texels.
    pub width: u32,
    /// Height in texels.
    pub height: u32,
    /// `width * height * 4` bytes of RGBA, top row first.
    pub pixels: Vec<u8>,
}

impl Texture {
    /// Wraps an existing RGBA buffer, checking that its length matches the size.
    pub fn from_rgba(width: u32, height: u32, pixels: Vec<u8>) -> Result<Texture> {
        if width == 0 || height == 0 {
            return Err(Error::new("texture: zero width or height"));
        }
        let expected = width as usize * height as usize * 4;
        if pixels.len() != expected {
            return Err(Error::new(format!(
                "texture: {}x{} needs {} bytes, got {}",
                width,
                height,
                expected,
                pixels.len()
            )));
        }
        Ok(Texture { width, height, pixels })
    }

    /// Decodes a PNG file into a texture.
    pub fn decode_png(bytes: &[u8]) -> Result<Texture> {
        let image = rustblox_codec::decode_png(bytes)?;
        Texture::from_rgba(image.width, image.height, image.pixels)
    }

    /// Builds a checkerboard, which is what a place with no texture looks like in Studio and a
    /// handy stand-in for tests and demos.
    pub fn checker(size: u32, squares: u32, first: Color3, second: Color3) -> Texture {
        let size = size.max(1);
        let squares = squares.max(1);
        let (r0, g0, b0) = first.clamp().to_rgb_u8();
        let (r1, g1, b1) = second.clamp().to_rgb_u8();
        let mut pixels = Vec::with_capacity(size as usize * size as usize * 4);
        for y in 0..size {
            for x in 0..size {
                let cell = (x * squares / size + y * squares / size) % 2;
                let (r, g, b) = if cell == 0 { (r0, g0, b0) } else { (r1, g1, b1) };
                pixels.extend_from_slice(&[r, g, b, 255]);
            }
        }
        Texture { width: size, height: size, pixels }
    }

    /// One texel as 8-bit channels; out-of-range coordinates wrap.
    pub fn texel(&self, x: u32, y: u32) -> (u8, u8, u8, u8) {
        let index = (y as usize % self.height as usize) * self.width as usize
            + (x as usize % self.width as usize);
        let offset = index * 4;
        (
            self.pixels[offset],
            self.pixels[offset + 1],
            self.pixels[offset + 2],
            self.pixels[offset + 3],
        )
    }

    /// Samples the texture at `(u, v)`, in tiles, with wrapping and bilinear filtering.
    pub fn sample(&self, u: f32, v: f32) -> Color3 {
        if !u.is_finite() || !v.is_finite() {
            return Color3::from_rgb(0, 0, 0);
        }
        let x = u.rem_euclid(self.width as f32);
        let y = v.rem_euclid(self.height as f32);
        let x0 = x.floor();
        let y0 = y.floor();
        let fx = x - x0;
        let fy = y - y0;
        let (x0, y0) = (x0 as u32, y0 as u32);
        let x1 = (x0 + 1) % self.width;
        let y1 = (y0 + 1) % self.height;

        let texels = [
            (self.texel(x0, y0), (1.0 - fx) * (1.0 - fy)),
            (self.texel(x1, y0), fx * (1.0 - fy)),
            (self.texel(x0, y1), (1.0 - fx) * fy),
            (self.texel(x1, y1), fx * fy),
        ];

        let mut r = 0.0;
        let mut g = 0.0;
        let mut b = 0.0;
        for ((tr, tg, tb, _), weight) in texels {
            r += f32::from(tr) / 255.0 * weight;
            g += f32::from(tg) / 255.0 * weight;
            b += f32::from(tb) / 255.0 * weight;
        }
        Color3::new(r, g, b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_bad_buffers() {
        assert!(Texture::from_rgba(0, 4, Vec::new()).is_err());
        assert!(Texture::from_rgba(2, 2, vec![0; 15]).is_err());
        assert!(Texture::from_rgba(2, 2, vec![0; 16]).is_ok());
    }

    #[test]
    fn a_checkerboard_alternates() {
        let texture = Texture::checker(4, 2, Color3::from_rgb(255, 0, 0), Color3::from_rgb(0, 0, 255));
        assert_eq!(texture.texel(0, 0), (255, 0, 0, 255));
        assert_eq!(texture.texel(3, 0), (0, 0, 255, 255));
        assert_eq!(texture.texel(0, 3), (0, 0, 255, 255));
        // Sampling in the middle of a cell returns that cell's colour.
        assert_eq!(texture.sample(0.5, 0.5).to_rgb_u8(), (255, 0, 0));
        assert_eq!(texture.sample(2.5, 0.5).to_rgb_u8(), (0, 0, 255));
    }

    #[test]
    fn sampling_wraps_around() {
        let texture = Texture::from_rgba(
            2,
            1,
            vec![10, 20, 30, 255, 200, 210, 220, 255],
        )
        .unwrap();
        // u = 2 is one full tile to the right, so it lands back on the first texel.
        assert_eq!(texture.sample(2.0, 0.0).to_rgb_u8(), (10, 20, 30));
        assert_eq!(texture.sample(-2.0, 0.0).to_rgb_u8(), (10, 20, 30));
        assert_eq!(texture.sample(1.0, 0.0).to_rgb_u8(), (200, 210, 220));
    }

    #[test]
    fn a_decoded_png_becomes_a_texture() {
        let pixels = vec![255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255];
        let png = rustblox_codec::encode_png(2, 2, &pixels).unwrap();
        let texture = Texture::decode_png(&png).unwrap();
        assert_eq!(texture.width, 2);
        assert_eq!(texture.height, 2);
        assert_eq!(texture.texel(0, 0), (255, 0, 0, 255));
        assert_eq!(texture.pixels, pixels);
    }
}
