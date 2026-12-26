//! Showing a render in a terminal, with 24-bit colour and half blocks.
//!
//! A text cell can hold two colours: the glyph `▀` paints its top half in the foreground
//! colour and its bottom half in the background colour. Two vertical pixels per character
//! column therefore give a square-ish pixel once the usual ~1:2 character aspect is taken into
//! account, which is what this module exploits:
//!
//! ```no_run
//! use rustblox_render::{render, RenderOptions, to_halfblocks};
//! # let scene = rustblox_render::Scene::default();
//! let image = render(&scene, &RenderOptions { width: 640, height: 360, ..RenderOptions::default() });
//! println!("{}", to_halfblocks(&image, 100));
//! ```
//!
//! It is the same code path the interactive client uses for its viewport, just printed instead
//! of drawn in place.

use crate::raster::Image;
use rustblox_core::Color3;

/// The glyph that holds two pixel rows at once.
const HALF_BLOCK: char = '▀';

/// Turns an image into coloured text `columns` characters wide.
///
/// The height follows from the image's aspect ratio; each character covers a box of source
/// pixels, so downscaling averages instead of dropping pixels.
pub fn to_halfblocks(image: &Image, columns: u32) -> String {
    let columns = columns.max(1);
    let cell_width = (image.width as f32 / columns as f32).max(1.0);
    // A character cell is about twice as tall as it is wide, and holds two pixels, so one
    // source pixel column maps to one source pixel row.
    let rows = ((image.height as f32 / (cell_width * 2.0)).round() as u32).max(1);

    let mut output = String::with_capacity((columns as usize * rows as usize) * 24);
    for row in 0..rows {
        for column in 0..columns {
            let top = average_cell(image, column, row * 2, columns, rows);
            let bottom = average_cell(image, column, row * 2 + 1, columns, rows);
            push_color(&mut output, 38, top);
            push_color(&mut output, 48, bottom);
            output.push(HALF_BLOCK);
        }
        output.push_str("\x1b[0m\n");
    }
    output
}

/// The same render, but with the coordinate grid a client needs to align its HUD.
pub fn halfblock_size(image: &Image, columns: u32) -> (u32, u32) {
    let columns = columns.max(1);
    let cell_width = (image.width as f32 / columns as f32).max(1.0);
    let rows = ((image.height as f32 / (cell_width * 2.0)).round() as u32).max(1);
    (columns, rows)
}

fn push_color(output: &mut String, base: u8, color: Color3) {
    let (r, g, b) = color.clamp().to_rgb_u8();
    output.push_str("\x1b[");
    output.push_str(&base.to_string());
    output.push_str(";2;");
    output.push_str(&r.to_string());
    output.push(';');
    output.push_str(&g.to_string());
    output.push(';');
    output.push_str(&b.to_string());
    output.push('m');
}

fn average_cell(image: &Image, column: u32, pixel_row: u32, columns: u32, rows: u32) -> Color3 {
    let cell_height = (image.height as f32 / (rows as f32 * 2.0)).max(1.0);
    let x0 = (column as f32 * image.width as f32 / columns as f32).floor();
    let x1 = ((column + 1) as f32 * image.width as f32 / columns as f32).ceil();
    let y0 = (pixel_row as f32 * cell_height).floor();
    let y1 = ((pixel_row + 1) as f32 * cell_height).ceil();

    let mut r = 0.0;
    let mut g = 0.0;
    let mut b = 0.0;
    let mut count = 0.0;
    let x_start = (x0 as u32).min(image.width.saturating_sub(1));
    let y_start = (y0 as u32).min(image.height.saturating_sub(1));
    let x_end = (x1 as u32).max(x_start + 1).min(image.width);
    let y_end = (y1 as u32).max(y_start + 1).min(image.height);
    for y in y_start..y_end {
        for x in x_start..x_end {
            let (pr, pg, pb) = image.pixel(x, y);
            r += f32::from(pr);
            g += f32::from(pg);
            b += f32::from(pb);
            count += 1.0;
        }
    }
    if count == 0.0 {
        return Color3::from_rgb(0, 0, 0);
    }
    Color3::from_rgb(
        (r / count).round() as u8,
        (g / count).round() as u8,
        (b / count).round() as u8,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raster::Image;

    fn two_tone_image() -> Image {
        let mut image = Image::new(2, 2);
        image.set_pixel(0, 0, Color3::from_rgb(255, 0, 0));
        image.set_pixel(1, 0, Color3::from_rgb(255, 0, 0));
        image.set_pixel(0, 1, Color3::from_rgb(0, 0, 255));
        image.set_pixel(1, 1, Color3::from_rgb(0, 0, 255));
        image
    }

    #[test]
    fn one_character_per_column_and_two_pixels_per_character() {
        let text = to_halfblocks(&two_tone_image(), 2);
        assert_eq!(text.matches(HALF_BLOCK).count(), 2);
        assert!(text.contains("38;2;255;0;0"), "top half should be red: {:?}", text);
        assert!(text.contains("48;2;0;0;255"), "bottom half should be blue: {:?}", text);
        assert!(text.ends_with("\x1b[0m\n"));
    }

    #[test]
    fn the_size_helper_agrees_with_the_output() {
        let image = Image::new(64, 32);
        let text = to_halfblocks(&image, 16);
        let (columns, rows) = halfblock_size(&image, 16);
        assert_eq!(columns, 16);
        assert_eq!(rows, 1);
        assert_eq!(text.lines().count(), rows as usize);
        assert_eq!(text.lines().next().unwrap().matches(HALF_BLOCK).count(), columns as usize);
    }

    #[test]
    fn downscaling_averages_instead_of_dropping_pixels() {
        // Four pixels wide, rendered into two columns: each cell is the mean of two pixels, so
        // a single red pixel at the left becomes half red instead of disappearing.
        let mut image = Image::new(4, 2);
        image.set_pixel(0, 0, Color3::from_rgb(255, 0, 0));
        let text = to_halfblocks(&image, 2);
        assert!(text.contains("38;2;128;0;0"), "expected the averaged colour: {:?}", text);
    }
}
