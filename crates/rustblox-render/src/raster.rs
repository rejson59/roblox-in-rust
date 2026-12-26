//! The rasteriser: near-plane clipping, perspective projection, z-buffer, flat shading.
//!
//! This is a textbook software renderer, deliberately: clip each triangle against the near
//! plane in view space, project its corners to pixel coordinates, then fill every pixel whose
//! barycentric coordinates are all inside the triangle and whose interpolated depth is nearer
//! than what was drawn there before. No back-face culling, so a mis-wound triangle cannot
//! punch a hole in a part; lighting is a single directional lambert term plus ambient.
//!
//! Texture coordinates are interpolated the same way as depth and, when a
//! [`Texture`](crate::Texture) is supplied, multiplied into the shaded albedo per pixel.

use crate::scene::Scene;
use crate::texture::Texture;
use rustblox_core::{Camera, Color3, Vector3};

/// Everything the renderer needs besides the scene itself.
#[derive(Clone, Debug)]
pub struct RenderOptions {
    /// The camera to render from.
    pub camera: Camera,
    /// Output width in pixels.
    pub width: u32,
    /// Output height in pixels.
    pub height: u32,
    /// Whether to apply directional shading (off = flat albedo, handy for debugging).
    pub shading: bool,
    /// Sky colour at the top of the image.
    pub sky_top: Color3,
    /// Sky colour at the bottom of the image.
    pub sky_bottom: Color3,
    /// How much light reaches surfaces facing away from the light, in `0.0..=1.0`.
    pub ambient: f32,
    /// An optional texture, multiplied into every part's colour.
    ///
    /// A place's own `Texture`/`Decal` instances name their image by asset id and the bytes
    /// live on Roblox's CDN; supply the image here and the geometry's coordinates will line up
    /// with it.
    pub texture: Option<Texture>,
}

impl Default for RenderOptions {
    fn default() -> Self {
        RenderOptions {
            camera: Camera::default(),
            width: 1280,
            height: 720,
            shading: true,
            sky_top: Color3::from_rgb(32, 52, 78),
            sky_bottom: Color3::from_rgb(176, 200, 214),
            ambient: 0.32,
            texture: None,
        }
    }
}

/// An RGBA8 image, top row first.
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// `width * height * 4` bytes of RGBA.
    pub pixels: Vec<u8>,
}

impl Image {
    /// A black image of the given size.
    pub fn new(width: u32, height: u32) -> Image {
        Image {
            width,
            height,
            pixels: vec![0; width as usize * height as usize * 4],
        }
    }

    /// Writes one pixel, clamping `color` into range.
    pub fn set_pixel(&mut self, x: u32, y: u32, color: Color3) {
        if x >= self.width || y >= self.height {
            return;
        }
        let index = (y as usize * self.width as usize + x as usize) * 4;
        let (r, g, b) = color.clamp().to_rgb_u8();
        self.pixels[index] = r;
        self.pixels[index + 1] = g;
        self.pixels[index + 2] = b;
        self.pixels[index + 3] = 255;
    }

    /// Reads one pixel back as 8-bit channels.
    pub fn pixel(&self, x: u32, y: u32) -> (u8, u8, u8) {
        if x >= self.width || y >= self.height {
            return (0, 0, 0);
        }
        let index = (y as usize * self.width as usize + x as usize) * 4;
        (self.pixels[index], self.pixels[index + 1], self.pixels[index + 2])
    }
}

/// The direction the light travels in (pointing down and slightly to the side).
const LIGHT_DIRECTION: Vector3 = Vector3 { x: -0.45, y: -1.0, z: -0.35 };

/// Renders a scene into an image.
pub fn render(scene: &Scene, options: &RenderOptions) -> Image {
    let width = options.width.max(1);
    let height = options.height.max(1);
    let mut image = Image::new(width, height);

    // Sky gradient.
    let last_row = (height - 1).max(1) as f32;
    for y in 0..height {
        let blend = y as f32 / last_row;
        let sky = options.sky_top.lerp(options.sky_bottom, blend);
        for x in 0..width {
            image.set_pixel(x, y, sky);
        }
    }

    let mut depth_buffer = vec![f32::INFINITY; width as usize * height as usize];
    let camera = options.camera;
    let fov_scale = camera.focal_length(height as f32);
    let half_width = width as f32 * 0.5;
    let half_height = height as f32 * 0.5;
    let light = LIGHT_DIRECTION.unit();
    let ambient = options.ambient.clamp(0.0, 1.0);
    let texture = options.texture.as_ref();

    for face in &scene.faces {
        let color = if options.shading {
            let edge1 = face.vertices[1] - face.vertices[0];
            let edge2 = face.vertices[2] - face.vertices[0];
            let normal = edge1.cross(edge2).unit();
            let lambert = normal.dot(light).abs();
            face.color.scale(ambient + (1.0 - ambient) * lambert).clamp()
        } else {
            face.color
        };

        let view = [
            camera.view_space(face.vertices[0]),
            camera.view_space(face.vertices[1]),
            camera.view_space(face.vertices[2]),
        ];

        for triangle in clip_near(view, camera.z_near) {
            let mut screen = [(0.0_f32, 0.0_f32, 0.0_f32); 3];
            let mut valid = true;
            for index in 0..3 {
                let point = triangle[index];
                if point.z < camera.z_near || !point.z.is_finite() {
                    valid = false;
                    break;
                }
                screen[index] = (
                    point.x * fov_scale / point.z + half_width,
                    half_height - point.y * fov_scale / point.z,
                    point.z,
                );
            }
            if !valid {
                continue;
            }
            rasterize_triangle(&mut image, &mut depth_buffer, screen, color, face.uv, texture);
        }
    }

    image
}

/// Clips a view-space triangle against the near plane, returning 0..=2 triangles.
pub fn clip_near(vertices: [Vector3; 3], z_near: f32) -> Vec<[Vector3; 3]> {
    let mut polygon: Vec<Vector3> = Vec::with_capacity(4);
    for index in 0..3 {
        let current = vertices[index];
        let next = vertices[(index + 1) % 3];
        let current_inside = current.z >= z_near;
        let next_inside = next.z >= z_near;
        if current_inside {
            polygon.push(current);
        }
        if current_inside != next_inside {
            let denominator = next.z - current.z;
            if denominator.abs() > f32::EPSILON {
                let t = (z_near - current.z) / denominator;
                polygon.push(current + (next - current) * t.clamp(0.0, 1.0));
            }
        }
    }

    let mut triangles = Vec::new();
    let count = polygon.len();
    if count >= 3 {
        for index in 1..(count - 1) {
            triangles.push([polygon[0], polygon[index], polygon[index + 1]]);
        }
    }
    triangles
}

/// Screen-space vertex: `(x, y, depth)`.
type ScreenPoint = (f32, f32, f32);

fn rasterize_triangle(
    image: &mut Image,
    depth_buffer: &mut [f32],
    points: [ScreenPoint; 3],
    color: Color3,
    uv: [[f32; 2]; 3],
    texture: Option<&Texture>,
) {
    let (x0, y0, d0) = points[0];
    let (x1, y1, d1) = points[1];
    let (x2, y2, d2) = points[2];

    let area = (x1 - x0) * (y2 - y0) - (x2 - x0) * (y1 - y0);
    if !area.is_finite() || area.abs() < 1e-6 {
        return;
    }

    let min_x = x0.min(x1).min(x2).floor().max(0.0);
    let max_x = x0.max(x1).max(x2).ceil().min(image.width as f32 - 1.0);
    let min_y = y0.min(y1).min(y2).floor().max(0.0);
    let max_y = y0.max(y1).max(y2).ceil().min(image.height as f32 - 1.0);
    if min_x > max_x || min_y > max_y {
        return;
    }

    let (r, g, b) = color.clamp().to_rgb_u8();

    for y in (min_y as u32)..=(max_y as u32) {
        for x in (min_x as u32)..=(max_x as u32) {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;

            let w0 = ((x1 - px) * (y2 - py) - (y1 - py) * (x2 - px)) / area;
            let w1 = ((x2 - px) * (y0 - py) - (y2 - py) * (x0 - px)) / area;
            let w2 = 1.0 - w0 - w1;

            let inside = w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0;
            if !inside {
                continue;
            }

            let depth = w0 * d0 + w1 * d1 + w2 * d2;
            let index = y as usize * image.width as usize + x as usize;
            if depth <= 0.0 || depth >= depth_buffer[index] {
                continue;
            }
            depth_buffer[index] = depth;
            let offset = index * 4;
            match texture {
                Some(texture) => {
                    let u = w0 * uv[0][0] + w1 * uv[1][0] + w2 * uv[2][0];
                    let v = w0 * uv[0][1] + w1 * uv[1][1] + w2 * uv[2][1];
                    let (tr, tg, tb) = texture.sample(u, v).clamp().to_rgb_u8();
                    image.pixels[offset] = mul_channel(r, tr);
                    image.pixels[offset + 1] = mul_channel(g, tg);
                    image.pixels[offset + 2] = mul_channel(b, tb);
                }
                None => {
                    image.pixels[offset] = r;
                    image.pixels[offset + 1] = g;
                    image.pixels[offset + 2] = b;
                }
            }
            image.pixels[offset + 3] = 255;
        }
    }
}

/// Multiplies two 8-bit channels without leaving `u8`.
fn mul_channel(base: u8, texture: u8) -> u8 {
    ((u16::from(base) * u16::from(texture) + 127) / 255) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustblox_core::{radians, CFrame, Instance};

    fn cube(position: Vector3, size: f32, color: Color3) -> Instance {
        Instance::new("Part", "Cube")
            .with_property("CFrame", CFrame::from_position(position))
            .with_property("size", Vector3::splat(size))
            .with_property("Color3uint8", color)
    }

    fn options(width: u32, height: u32) -> RenderOptions {
        RenderOptions {
            camera: Camera::look_at(Vector3::new(0.0, 0.0, 10.0), Vector3::ZERO),
            width,
            height,
            ..RenderOptions::default()
        }
    }

    #[test]
    fn empty_scene_is_a_sky_gradient() {
        let scene = Scene::default();
        let image = render(&scene, &options(8, 8));
        assert_ne!(image.pixel(0, 0), image.pixel(0, 7));
        assert_eq!(image.pixel(0, 0), (32, 52, 78));
        assert_eq!(image.pixel(0, 7), (176, 200, 214));
    }

    #[test]
    fn a_cube_covers_the_centre_of_the_image() {
        let mut scene = Scene::default();
        scene.faces = crate::scene::box_faces(
            CFrame::from_position(Vector3::ZERO),
            Vector3::splat(4.0),
            Color3::from_rgb(200, 40, 40),
        );
        let image = render(&scene, &options(64, 64));
        let (r, _, _) = image.pixel(32, 32);
        let (sky_r, _, _) = image.pixel(1, 1);
        assert!(r > 60, "centre pixel should be the cube, got r={}", r);
        assert_ne!((r, 0, 0), (sky_r, 0, 0));
        // Corners stay sky.
        assert_eq!(image.pixel(0, 0), (32, 52, 78));
    }

    #[test]
    fn the_nearer_cube_wins_the_depth_test() {
        let red = Color3::from_rgb(255, 0, 0);
        let blue = Color3::from_rgb(0, 0, 255);
        let mut scene = Scene::default();
        scene.faces = crate::scene::box_faces(CFrame::from_position(Vector3::ZERO), Vector3::splat(2.0), red);
        scene.faces.extend(crate::scene::box_faces(
            CFrame::from_position(Vector3::new(0.0, 0.0, 4.0)),
            Vector3::splat(2.0),
            blue,
        ));
        let image = render(&scene, &options(64, 64));
        let (r, _, b) = image.pixel(32, 32);
        assert!(b > r, "the blue cube at z=4 is nearer the camera: r={}, b={}", r, b);
    }

    #[test]
    fn clip_near_keeps_the_visible_part() {
        let view = [
            Vector3::new(-1.0, -1.0, -2.0),
            Vector3::new(1.0, -1.0, 1.0),
            Vector3::new(0.0, 1.0, 1.0),
        ];
        let triangles = clip_near(view, 0.1);
        assert!(!triangles.is_empty());
        for triangle in &triangles {
            for vertex in triangle {
                assert!(vertex.z >= 0.1 - 1e-5, "vertex behind the near plane: {}", vertex.z);
            }
        }
    }

    #[test]
    fn clip_near_drops_geometry_behind_the_camera() {
        let view = [
            Vector3::new(0.0, 0.0, -5.0),
            Vector3::new(1.0, 0.0, -6.0),
            Vector3::new(0.0, 1.0, -7.0),
        ];
        assert!(clip_near(view, 0.1).is_empty());
    }

    #[test]
    fn a_texture_varies_the_colour_inside_one_face() {
        let mut scene = Scene::default();
        scene.faces = crate::scene::box_faces(
            CFrame::from_position(Vector3::ZERO),
            Vector3::splat(4.0),
            Color3::from_rgb(255, 255, 255),
        );
        let flat = render(&scene, &options(64, 64));
        let mut options = options(64, 64);
        options.texture = Some(crate::Texture::checker(
            32,
            4,
            Color3::from_rgb(255, 255, 255),
            Color3::from_rgb(0, 0, 0),
        ));
        let textured = render(&scene, &options);

        let mut bright = 0;
        let mut dark = 0;
        for y in 20..44 {
            for x in 20..44 {
                let (r, _, _) = textured.pixel(x, y);
                let (flat_r, _, _) = flat.pixel(x, y);
                assert!(r <= flat_r, "a texture can only darken a part");
                if r > 180 {
                    bright += 1;
                } else if r < 60 {
                    dark += 1;
                }
            }
        }
        assert!(bright > 0 && dark > 0, "expected both checker cells, bright={}, dark={}", bright, dark);
    }

    #[test]
    fn a_rotated_camera_still_renders() {
        let mut scene = Scene::default();
        scene.faces = crate::scene::box_faces(
            CFrame::angles(0.0, radians(30.0), radians(15.0)),
            Vector3::new(4.0, 1.0, 2.0),
            Color3::from_rgb(90, 200, 120),
        );
        let mut options = options(48, 48);
        options.camera = Camera::orbit(Vector3::ZERO, 30.0, 20.0, 12.0);
        let image = render(&scene, &options);
        let mut colored = 0;
        for y in 0..48 {
            for x in 0..48 {
                let (r, g, b) = image.pixel(x, y);
                if g > r && g > b {
                    colored += 1;
                }
            }
        }
        assert!(colored > 20, "expected the green box to cover pixels, saw {}", colored);
    }
}
