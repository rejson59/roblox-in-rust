#![forbid(unsafe_code)]

//! # rustblox-core
//!
//! The data model every other RustBlox crate builds on:
//!
//! * [`Vector2`], [`Vector3`] – the usual 2D/3D vectors;
//! * [`Matrix3`], [`CFrame`] – Roblox's rotate-then-translate transform, including the
//!   `CFrame.Angles` / `CFrame.fromEulerAnglesXYZ` conventions;
//! * [`Color3`], [`BrickColor`] – colours, including the BrickColor palette lookup;
//! * [`Value`] – a loosely typed property value, the way a `.rbxlx`/`.rbxl` file stores one;
//! * [`Instance`] – the scene tree (`Workspace`, `Part`, `Script`, ...), and [`PartType`],
//!   the `shape` of a brick (`Block`, `Ball`, `Cylinder`, `Wedge`, `CornerWedge`);
//! * [`Camera`] – a pinhole camera used by the software renderer;
//! * [`Aabb`] – an axis-aligned bounding box, used for framing the camera.
//!
//! Everything here is dependency-free (`std` only) and deterministic, so the crate is
//! unit-testable without any fixture files.

pub mod aabb;
pub mod camera;
pub mod cframe;
pub mod color;
pub mod error;
pub mod instance;
pub mod math;
pub mod part_type;
pub mod value;
pub mod vector;

pub use aabb::Aabb;
pub use camera::{Camera, ProjectedPoint};
pub use cframe::CFrame;
pub use color::{BrickColor, Color3};
pub use error::{Error, Result};
pub use instance::Instance;
pub use math::Matrix3;
pub use part_type::PartType;
pub use value::Value;
pub use vector::{Vector2, Vector3};

/// Roblox stores angles in radians everywhere except in a handful of properties;
/// this is `deg * PI / 180` with a plain `f32` PI, kept in one place on purpose.
pub fn radians(degrees: f32) -> f32 {
    degrees * (std::f32::consts::PI / 180.0)
}

/// Inverse of [`radians`].
pub fn degrees(radians: f32) -> f32 {
    radians * (180.0 / std::f32::consts::PI)
}
