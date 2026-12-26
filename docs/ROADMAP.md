# Roadmap

An honest plan, in the order things are worth doing.

## v0.1 — the file-level engine (done)

* `rustblox-core`: `Vector2/3`, `Matrix3`, `CFrame`, `Color3`, `BrickColor`, `Value`, `Instance`,
  `Camera`, `Aabb`.
* `rustblox-codec`: LZ4 blocks, DEFLATE/zlib, CRC-32/Adler-32, PNG writer.
* `rustblox-rbx`: XML place/model read + write; binary place/model read + write.
* `rustblox-render`: box scene building, near-plane clipping, z-buffered rasteriser, OBJ export.
* `rustblox-api`: JSON parser, `curl` transport, Web API + Open Cloud endpoints.
* `rustblox-cli`: `info`, `tree`, `props`, `render`, `obj`, `convert`, `colors`, `api`.
* Examples, reference implementation (`tools/rbxref.py`), tests, CI.

## v0.2 — a client, and a renderer worth looking at (done)

* **`rustblox-client`**: the application. Home menu, place browser, live 3D viewport (orbit, zoom,
  shading and texture toggles), account screen, help, background Web API fetches, and `--still`
  for CI. Terminal-based on purpose: `std` only, no GUI dependencies.
* **Every `Enum.PartType`**: `Ball`, `Block`, `Cylinder`, `Wedge`, `CornerWedge` tessellated with
  the documented triangle counts (12 / 8 / 6 / 64 / 224).
* **Textures**: object-space coordinates, per-face planar mapping, wrapped bilinear sampling,
  `StudsPerTile` scaling, `--texture` and `--checker` in the CLI.
* **PNG decoder** in `rustblox-codec`: greyscale, RGB, palette, grey+alpha, RGBA, all filters,
  CRC-verified — the client can show real Roblox images without the `image` crate.
* **ANSI output**: `to_halfblocks` turns any render into 24-bit colour text; `rustblox render
  --ansi` prints it, and the client's viewport is built on it.

## v0.3 — closer to the engine

* `MeshPart` support: download the mesh asset (`assetdelivery.roblox.com`), parse its
  `MeshData`/`CSG` blob, cache it on disk. This is the single biggest visual upgrade left.
* `SurfaceAppearance` decoding (KTX2/DDS → RGBA) and material base colours; a real texture cache
  keyed by `rbxassetid://` so a place's own `Texture`/`Decal` instances draw themselves.
* Terrain: decode the voxel grid and emit a surface mesh.
* Proper lambert + hemisphere ambient, optionally a shadow map, and a `--raytrace`-style
  supersampled still mode for screenshots.
* Trusses, `SpawnLocation` decals, billboard `SurfaceGui` text.
* A native window (`wgpu`/`winit`, feature-gated so the default build stays dependency-free)
  reusing the same renderer, if the project ever accepts dependencies.

## v0.4 — the rest of the website, in the client

The client already reads the public Web API. The next step is to make every part of the website
reachable from it, which is completely legitimate — it is the same HTTPS surface the browser uses:

* Friends and presence, avatar thumbnails (decoded with `rustblox-codec` and drawn in colour),
  profile pages, notifications.
* Game pages: icons, player counts, server lists, share links. "Play" copies the join link / opens
  the place file when you have it, and explains why it cannot start a live session.
* The CSRF token dance for `POST` requests (`XSRF-TOKEN` cookie + `X-CSRF-TOKEN` header) so the
  client can authenticate, log out and edit account settings for real.
* Open Cloud consoles: DataStore browser, Messaging Service publisher, asset uploads.

## v0.4 — authoring and tooling

* Luau: syntax highlighting and *static* analysis of `Script` sources (a parser is realistic; a
  full interpreter is a project of its own).
* Diff two places (`rustblox diff a.rbxlx b.rbxlx`): added/removed instances, changed properties.
* Batch rendering: render every place in a folder to a contact sheet, for asset archives.
* `rustblox pack`/`unpack`: extract `Content`/`rbxassetid://` references and download them.
* Binary writer upgraded to per-class default property sets and compressed chunks.

## What RustBlox will *not* do

* **Speak the game protocol.** The client↔server session is proprietary, dynamically
  transformed and encrypted; reverse-engineering it is both a moving target and a terms-of-service
  problem. Nothing here logs into a game, spawns a character, or replicates physics.
* **Bypass anything.** No anti-cheat workarounds, no account automation, no "exploits", no
  scraping tools aimed at evading rate limits.
* **Bundle Roblox assets or code.** Only user-supplied files, public API responses, and
  CC-licensed test data (RustBlox's own example places are hand-written).
* **Pretend to be Studio.** Reading and writing place files is interoperable by design; being a
  script IDE, terrain editor and physics sandbox is a decade of work and not the goal.

## Ideas parked for later

* `wasm32` build of `rustblox-rbx` + `rustblox-render` so the whole pipeline runs in a browser
  tab (no GPU, no server).
* A `rustblox-fuzz` harness for the parsers, with a corpus of malformed `.rbxl` files.
* Benchmark suite: parse + render time per million triangles, tracked in CI.
