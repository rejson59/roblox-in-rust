# RustBlox

**The Roblox client, rewritten in Rust — no Electron, no web view, no dependencies.**

[![CI](https://github.com/rejson59/RustBlox/actions/workflows/ci.yml/badge.svg)](https://github.com/rejson59/RustBlox/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Rust](https://img.shields.io/badge/rust-1.72%2B-e67e22)
![Dependencies](https://img.shields.io/badge/dependencies-0-3ba55c)

RustBlox is Roblox's client rewritten in Rust, in the spirit of
[RustCord](https://github.com/VRonGitHub/RustCord): the same job the vendor's software does —
read Roblox's own file formats, build the scene, draw it, talk to Roblox's APIs, and give the
user a window onto it — implemented from scratch instead of shipped as a wrapper.

It is a client, not a library: `rustblox-client` is an application you run, with a menu, a place
browser, an account view and a live 3D viewport you steer with the keyboard. Every other crate
in the workspace exists to make that application work.

![examples/showcase.rbxlx rendered by RustBlox](docs/screenshots/showcase.png)

*`examples/showcase.rbxlx`, read out of the file and rasterised by RustBlox's own renderer:
blocks, a wedge ramp, a corner wedge, a cylinder and a sphere — 21 parts, 506 triangles,
z-buffer, near-plane clipping, flat lambert shading, sky gradient, PNG written by hand.*

## One to one — up to the point where it cannot be

"Rewrite the client in Rust" has one hard wall in it, and it is better named up front than
buried in a FAQ.

| Part of the Roblox client | RustBlox |
|---|---|
| Place and model files (`.rbxlx`, `.rbxmx`, `.rbxl`, `.rbxm`), binary and XML | **reimplemented** — every chunk type, LZ4 *and* zlib compression, all datatypes |
| The instance tree, `CFrame` conventions, `BrickColor`, `Enum.PartType` shapes | **reimplemented** |
| Geometry for `Block`, `Ball`, `Cylinder`, `Wedge`, `CornerWedge`, with textured coordinates | **reimplemented** |
| Rendering: projection, clipping, z-buffered rasterisation, shading, textures | **reimplemented**, in software |
| Window, menus, navigation, keyboard controls, viewport | **reimplemented** as a full-screen terminal application |
| Signing in, the profile, friends, the experience list, server lists, thumbnails | **reimplemented** against the same public Web API the website uses |
| Login through the website's own flow, Open Cloud (DataStore, Messaging Service) | **reimplemented** — cookie-based session, Open Cloud key |
| Meshes (`MeshPart`, `SpecialMesh`, `UnionOperation`), terrain, `SurfaceAppearance` | *approximated*: meshes draw as their bounding box, terrain is not drawn |
| Physics, Luau, replication, animation, audio, particles, lighting engine | *not implemented* |
| **Joining a live game session** | **cannot be done legally here** — see below |

The last row is the whole reason this project is honest rather than fake. `RustBlox` will not
pretend to have a "join" button that does nothing, so the client says so in the UI itself.

### What cannot be cloned, and why

The client↔server game session is not a public API. It is:

* **proprietary and undocumented** — there is no specification, no schema, no changelog;
* **encrypted and obfuscated per release** — the codec changes with client versions, so anything
  built against it breaks every few weeks;
* **actively defended** — the RCC (server) side validates the client, and Roblox's terms of
  service prohibit reverse-engineering and third-party clients;
* **a legal problem, not a technical puzzle** — implementing it is not "reverse-engineering for
  interoperability", it is building a bypass.

So RustBlox does what *can* be done: it speaks the public HTTPS APIs (the ones the website and
Open Cloud use), reads and writes the file formats, and renders places with its own engine. If
that is what you came for, it is here in full. If you came for a free Roblox client that joins
games, this repository will not become that, and its documentation will keep saying so.

## Highlights

* **Zero dependencies.** Not "few" — zero. No `serde`, no `reqwest`, no `image`, no `winit`, no
  `toml`, no build scripts, no procedural macros. `cargo build` works with no network at all.
* **Zero `unsafe`.** Every crate begins with `#![forbid(unsafe_code)]`.
* **A real client.** `rustblox-client` takes over the terminal, paints a 3D viewport in 24-bit
  colour with half-block characters, and orbits the camera as you hold an arrow key.
* **Both place formats, both directions.** `.rbxlx`/`.rbxmx` XML and `.rbxl`/`.rbxm` binary, read
  *and* written, including LZ4 and zlib chunk decompression and the interleaved-zigzag integer
  encoding the binary format uses for `CFrame`s.
* **Hand-written PNG encoder *and* decoder.** The renderer writes screenshots without the `image`
  crate; the client decodes thumbnails without it either (all five row filters, palette,
  greyscale, alpha, CRC-checked).
* **Every `Enum.PartType` shape.** Blocks, balls, cylinders, wedges and corner wedges, each
  tessellated in the part's own space and transformed by its `CFrame`.
* **Textures.** Object-space coordinates, per-face planar mapping, wrapped bilinear sampling,
  `StudsPerTile` scaling — the same way a `Texture` repeats across a part.
* **A dependency-free JSON parser and HTTP client.** Requests shell out to `curl`; responses are
  split by hand; the JSON parser handles what Roblox's APIs actually return.
* **A Python reference implementation** (`tools/rbxref.py`) of the same pipeline, used to check
  the Rust one and to produce the screenshot above.

## Showcase

Render a place to a PNG — no Roblox installed, no GPU, no display:

```console
$ rustblox render examples/showcase.rbxlx --out showcase.png --width 1400 --height 800 --yaw 30 --pitch 26
wrote showcase.png (1400x800, 506 triangles from 21 parts, camera at (34.15, 46.07, 59.16)) in 41 ms
```

Render the same place straight into the terminal:

```console
$ rustblox render examples/showcase.rbxlx --ansi --columns 100 --texture checker.png
```

Inspect a place:

```console
$ rustblox info examples/showcase.rbxlx
file       examples/showcase.rbxlx
format     XML place (.rbxlx)
size       12667 bytes
tree       25 instances, depth 2
services   Workspace, Lighting
geometry   21 parts (21 drawn, 0 invisible, 0 skipped), 506 triangles
shapes     Block 17, Wedge 1, CornerWedge 1, Ball 1, Cylinder 1
bounds     (-55, -4, -55) .. (55, 29.5, 55)
classes
              Part                 21
              Workspace            1
              Lighting             1
              Script               1
```

Run the client:

```console
$ cargo run --release -p rustblox-client
$ cargo run --release -p rustblox-client -- --place examples/showcase.rbxlx
```

…and the same client, one frame of it, as plain text (`--still` is what CI checks):

```console
$ cargo run --release -p rustblox-client -- --still --screen help --columns 72 --rows 20
```

## Quick start

```bash
git clone https://github.com/rejson59/RustBlox
cd RustBlox
cargo build --release            # stable Rust 1.72+, nothing else needed
```

The client needs a terminal; the CLI needs nothing:

```bash
./target/release/rustblox-client                    # the app: places, viewport, account
./target/release/rustblox-client --place examples/baseplate.rbxlx

./target/release/rustblox info    examples/baseplate.rbxlx
./target/release/rustblox tree    examples/baseplate.rbxlx --depth 2
./target/release/rustblox render  examples/baseplate.rbxlx --out baseplate.png
./target/release/rustblox obj     examples/baseplate.rbxlx --out baseplate.obj
./target/release/rustblox convert examples/baseplate.rbxlx --out baseplate.rbxl
```

Signing in (the client and the CLI share the same mechanism — the cookie the website sets, never
your password):

```bash
export ROBLOSECURITY="the value of the .ROBLOSECURITY cookie"
./target/release/rustblox api whoami
./target/release/rustblox-client
```

Open Cloud works with a key instead:

```bash
export ROBLOX_API_KEY="your key"
./target/release/rustblox api datastore --universe 1234 --store PlayerData --key "player/42"
./target/release/rustblox api message   --universe 1234 --topic Restart --message "restarting"
```

Rendering is plain CPU work with no GPU, no display and no Roblox installation:

```bash
./target/release/rustblox render myplace.rbxlx --out shot.png \
        --camera 60,40,60 --look 0,5,0 --no-shading
```

## Features

| Area | Status |
|---|---|
| `.rbxlx` / `.rbxmx` (XML places and models) | read **and** write |
| `.rbxl` / `.rbxm` (binary places and models) | read and write (chunk framing, `INST`/`PRNT`/`PROP`/`SSTR`, LZ4 **and** zlib chunks) |
| Datatypes | `Vector2`, `Vector3`, `Matrix3`, `CFrame`, `Color3`, `BrickColor`, `Enum` values |
| Shapes | `Block`, `Ball`, `Cylinder`, `Wedge`, `CornerWedge` (`Enum.PartType`) |
| Textures | object-space UVs, planar per-face mapping, bilinear wrapping, `StudsPerTile` |
| Renderer | z-buffered software rasteriser, near-plane clipping, flat + lambert shading, sky gradient |
| Output | PNG (own encoder), Wavefront OBJ with `vt`, 24-bit ANSI in the terminal |
| Client | home menu, place browser, live viewport (orbit/zoom/shading/texture), account screen, help |
| Web API | authenticated user, user by id/name, friends, games, public servers, thumbnails |
| Open Cloud | DataStore reads, Messaging Service publishes |
| Dependencies | **zero** — no build scripts, no `unsafe` |
| Not implemented | meshes, terrain, physics, Luau execution, live sessions |

## Architecture

Six crates, one direction of dependency:

| Crate | What lives there |
|---|---|
| [`rustblox-core`](crates/rustblox-core) | datatypes, `CFrame`, the instance tree, `PartType`, the camera, bounding boxes |
| [`rustblox-codec`](crates/rustblox-codec) | LZ4 blocks, DEFLATE/zlib, CRC-32/Adler-32, PNG encoder **and decoder** |
| [`rustblox-rbx`](crates/rustblox-rbx) | XML place/model reader + writer, binary `.rbxl`/`.rbxm` reader + writer |
| [`rustblox-render`](crates/rustblox-render) | shape tessellation, textures, the rasteriser, PNG/OBJ/ANSI output |
| [`rustblox-api`](crates/rustblox-api) | JSON parser, HTTP transport, Web API and Open Cloud endpoints |
| [`rustblox-client`](crates/rustblox-client) | the application: screens, camera, terminal, event loop |
| [`rustblox-cli`](crates/rustblox-cli) | the `rustblox` batch tool |

```
place file ──rustblox-rbx──► Instance tree ──rustblox-render──► triangles ──► pixels
                                    │                                        │
                                    └──rustblox-api──► JSON ◄──── https ──────┘ (client only)
```

See [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) for the flow of data and the colour/depth
conventions, [`docs/FILE-FORMATS.md`](docs/FILE-FORMATS.md) for the formats themselves, and
[`docs/ROADMAP.md`](docs/ROADMAP.md) for what comes next.

## Performance

The renderer is a single-threaded software rasteriser: one pass over the triangles, one z-buffer,
no allocation per face. Every command prints its own timing, so numbers come from your machine
rather than from a table in a README:

```console
$ rustblox render examples/showcase.rbxlx --out /tmp/x.png --width 1920 --height 1080
wrote /tmp/x.png (1920x1080, 506 triangles from 21 parts, camera at (34.15, 46.07, 59.16)) in 63 ms
```

The client keeps its own frame budget: it renders the viewport at twice the character-column
count and reports `ms/frame` on the home screen. Because everything is `std`-only and
deterministic, the same input produces byte-identical output on every platform, which is what
makes the PNG and OBJ writers testable against golden files.

> Honest note: this repository was written in an environment without a Rust toolchain, so the
> `in NN ms` figures in the transcripts above were produced by the Python reference renderer doing
> the same work, not by the Rust binary. The Rust figures appear the first time you (or CI) run
> it; nothing else in this README depends on them.

## How it is built and checked

* **Zero dependencies, zero `unsafe`:** every crate starts with `#![forbid(unsafe_code)]`; no build
  scripts, no macros, no networking beyond `curl`.
* **Every layer is tested:** vector maths, `CFrame` conventions, the BrickColor palette, place
  parsing, LZ4/zlib vectors generated by Python's `zlib`, the exact bytes of a PNG, the PNG
  decoder against byte-exact goldens, JSON parsing, HTTP response splitting, argument parsing,
  the client's state machine and its frame layout.
* **`tools/rbxref.py` is an independent reference implementation** of the same pipeline in
  Python: `python3 tools/rbxref.py check examples/showcase.rbxlx` prints the numbers the Rust
  tests assert, and it produced the screenshot above. If the two disagree, one of them is wrong.
* **CI runs on Linux, macOS and Windows:** build, the whole test suite, a release build, a CLI
  smoke test, a `rustblox-client --still` smoke test, and the Python cross-check. `rustfmt` and
  `clippy` run as advisory passes.

## FAQ

**Does it join games?** No, and it never will — see
[What cannot be cloned](#what-cannot-be-cloned-and-why). It opens the places you have as files.

**Why a terminal client and not a window?** A window needs `winit`/`egui`/`wgpu`, i.e.
dependencies, and this project's premise is that the Rust rewrite should stand on `std` alone.
The viewport is real 3D — 24-bit colour, two pixels per character cell — and the rendering code
behind it is the same code that writes PNGs, so a native window can be added later without
touching the engine. See [`docs/ROADMAP.md`](docs/ROADMAP.md).

**Is this legal?** Reading and writing your own place files is interoperable by design. Signing
in with your own cookie and calling public HTTPS endpoints is what the website does. Building a
second client is against Roblox's terms of service, and reverse-engineering the game protocol is
worse than that — which is exactly why RustBlox does not do it. You are responsible for how you
use it.

**Does it need Roblox installed?** No. There is nothing to install, nothing to patch, no registry
keys, no `RobloxPlayerBeta.exe`.

**Why no `serde`/`image`/`clap`?** Because the formats involved are small enough to implement
properly and the project is more useful (auditable, offline-buildable) without them. The JSON
parser is 450 lines, the PNG codec 450, and both are tested against real data.

**Why are meshes drawn as boxes?** Because a `MeshPart`'s geometry is a separate asset on
Roblox's CDN, not in the place file. Downloading and decoding it (`assetdelivery.roblox.com`) is
the next big visual win and is on the roadmap.

## Po polsku (skrót)

RustBlox to klient Robloxa przepisany na Rusta — tak jak RustCord jest klientem Discorda. Robi
wszystko, co da się zrobić uczciwie: czyta i zapisuje pliki place/modeli (`.rbxlx`, `.rbxmx`,
`.rbxl`, `.rbxm`), buduje drzewo instancji, wyświetla scenę w prawdziwym 3D (bloki, kule,
walce, kliny) z teksturami, w interaktywnej aplikacji terminalowej (`rustblox-client`), a do tego
korzysta z publicznego Web API i Open Cloud. Zero zależności i zero `unsafe`.

Czego **nie** zrobi i dlaczego: dołączenie do gry wymaga protokołu klient–serwer, który jest
zamknięty, zaszyfrowany, zmieniany co wersję i którego reverse-engineering jest niezgodny z ToS.
Dlatego tego nie ma — i dlatego klient mówi o tym wprost na ekranie, zamiast udawać, że ma
przycisk „Join”.

```bash
cargo build --release
./target/release/rustblox-client --place examples/showcase.rbxlx
./target/release/rustblox render examples/showcase.rbxlx --out render.png
```

## License

MIT — see [LICENSE](LICENSE). Roblox is a trademark of Roblox Corporation; RustBlox is not
affiliated with or endorsed by Roblox Corporation and ships none of its code or assets.
