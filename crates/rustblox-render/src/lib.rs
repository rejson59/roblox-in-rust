#![forbid(unsafe_code)]

//! # rustblox-render
//!
//! A small software renderer for Roblox place trees.
//!
//! It does not try to look like Roblox's renderer — no lighting engine, no shadows, no
//! meshes — but it does answer the question "what is in this place?" without Roblox Studio:
//!
//! 1. [`Scene::from_instance`] walks the tree, tessellates every `BasePart` according to its
//!    `shape` (block, ball, cylinder, wedge, corner wedge — see [`shapes`]) and records the
//!    colours, texture coordinates and the bounding box;
//! 2. [`render`] projects those triangles through a [`Camera`](rustblox_core::Camera), clips
//!    them against the near plane, rasterises them with a z-buffer and flat shading;
//! 3. [`render_to_png`] encodes the result with the dependency-free PNG encoder;
//! 4. [`to_halfblocks`] turns the same image into coloured terminal text, for a client that
//!    has no window;
//! 5. [`export_obj`] writes the same geometry as Wavefront OBJ for Blender.
//!
//! ```
//! use rustblox_core::{CFrame, Color3, Instance, Vector3};
//!
//! // Usually the tree comes from `rustblox_rbx::load("place.rbxlx")`; the renderer only needs
//! // an `Instance`.
//! let part = Instance::new("Part", "Block")
//!     .with_property("CFrame", CFrame::identity())
//!     .with_property("size", Vector3::splat(4.0))
//!     .with_property("Color3uint8", Color3::from_rgb(200, 40, 40));
//! let tree = Instance::with_class("Workspace").with_child(part);
//!
//! let scene = rustblox_render::Scene::from_instance(&tree);
//! assert_eq!(scene.triangle_count(), 12);
//!
//! let camera = rustblox_core::Camera::framing_orbit(&scene.bounds, 45.0, 30.0, 16.0 / 9.0, 70.0);
//! let options = rustblox_render::RenderOptions {
//!     camera,
//!     width: 320,
//!     height: 180,
//!     ..rustblox_render::RenderOptions::default()
//! };
//! let png = rustblox_render::render_to_png(&scene, &options)?;
//! assert_eq!(&png[..4], b"\x89PNG");
//! # Ok::<(), rustblox_core::Error>(())
//! ```

pub mod ansi;
pub mod obj;
pub mod raster;
pub mod scene;
pub mod shapes;
pub mod texture;

pub use ansi::{halfblock_size, to_halfblocks};
pub use obj::export_obj;
pub use raster::{render, Image, RenderOptions};
pub use scene::{Face, Scene};
pub use texture::Texture;

use rustblox_core::Result;

/// Renders a scene and encodes it as a PNG file.
pub fn render_to_png(scene: &Scene, options: &RenderOptions) -> Result<Vec<u8>> {
    let image = render(scene, options);
    rustblox_codec::encode_png(image.width, image.height, &image.pixels)
}
