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

## v0.2 — a better renderer and a real viewer

* Wedge, corner-wedge and truss geometry instead of boxes.
* `MeshPart` support: download the mesh asset (`assetdelivery.roblox.com`), parse its
  `MeshData`/`CSG` blob, cache it on disk. This is the single biggest visual upgrade.
* Textures and `SurfaceAppearance` decoding (KTX2/DDS → RGBA), material base colours.
* Proper lambert + hemisphere ambient, soften the flat-shaded look; optional shadow map.
* `rustblox-viewer`: an interactive window (feature-gated `wgpu` + `winit`, or a tiny
  software-rendered X11/Wayland window at first) with orbit/pan/zoom and a clickable tree.
* `rustblox serve`: a local HTTP server that renders on demand — `GET /render?place=…&yaw=…` —
  so the renderer can back a web UI without a GPU.

## v0.3 — the native client shell (the RustCord part)

RustCord is a native Discord client: chat list, message view, login through a webview. The
Roblox equivalent — a native *website/launcher* client — is entirely doable:

* Login inside an embedded webview (`wry`/`tao`) or by pasting the `.ROBLOSECURITY` cookie, then
  session handling (`auth.roblox.com/v2/logout`, CSRF token dance on `POST` requests).
* Native UI with `egui`: profile, friends list and presence, avatar thumbnails, game browser with
  icons/thumbnails, server lists, join-link copying, notifications.
* Place browser that renders the place's thumbnail *and* a RustBlox orbit view of the `.rbxlx`
  you have locally.
* Asset uploads/downloads through Open Cloud, DataStore viewer, Messaging Service console.

None of this touches the game protocol: it is the same HTTPS endpoints the website uses.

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
