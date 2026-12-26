# RustBlox

**Roblox place files — read, understood and rendered — without Roblox.**

[![CI](https://github.com/rejson59/RustBlox/actions/workflows/ci.yml/badge.svg)](https://github.com/rejson59/RustBlox/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Rust](https://img.shields.io/badge/rust-1.72%2B-e67e22)
![Dependencies](https://img.shields.io/badge/dependencies-0-3ba55c)

RustBlox is a from-scratch Rust re-implementation of the parts of the Roblox stack that can
honestly be rebuilt: the **place and model file formats**, the **instance tree**, an
**offline renderer**, and a client for the **public Web API / Open Cloud**. It is inspired by
[RustCord](https://github.com/VRonGitHub/RustCord) — the same idea (a native client written in
Rust instead of the vendor's stack), applied to Roblox's engine-side, file-level world.

![examples/showcase.rbxlx rendered by RustBlox](docs/screenshots/showcase.png)

*A staircase, a platform with a tower, a tilted ramp, an arch and three crates — read out of
`examples/showcase.rbxlx` and rasterised by RustBlox's software renderer.*

## What it does today (v0.1.0)

| Area | Status |
|---|---|
| `.rbxlx` / `.rbxmx` (XML places and models) | read **and** write |
| `.rbxl` / `.rbxm` (binary places and models) | read and write (chunk framing, `INST`/`PRNT`/`PROP`/`SSTR`, LZ4 **and** zlib chunks) |
| Datatypes | `Vector2`, `Vector3`, `Matrix3`, `CFrame`, `Color3`, `BrickColor`, property values |
| Scene building | every `BasePart` becomes a box with its `CFrame`, `size`, colour and transparency |
| Renderer | z-buffered software rasteriser, near-plane clipping, flat directional shading, sky gradient, PNG output |
| Export | Wavefront OBJ for Blender |
| CLI | `info`, `tree`, `props`, `render`, `obj`, `convert`, `colors`, `api` |
| Web API | `whoami`, user by id/name, friends, game details, public servers, thumbnails |
| Open Cloud | DataStore reads, Messaging Service publishes |
| Dependencies | **zero** — no `serde`, no `reqwest`, no `image`, no build scripts, no `unsafe` |

## Quick start

```bash
git clone https://github.com/rejson59/RustBlox
cd RustBlox
cargo build --release            # stable Rust 1.72+, nothing else needed

./target/release/rustblox info   examples/showcase.rbxlx
./target/release/rustblox tree   examples/showcase.rbxlx --depth 2
./target/release/rustblox props  examples/showcase.rbxlx Workspace/TowerTop
./target/release/rustblox render examples/showcase.rbxlx --out out.png --width 1600 --height 900
./target/release/rustblox obj    examples/showcase.rbxlx --out out.obj
./target/release/rustblox convert examples/showcase.rbxlx --out out.rbxl
```

Rendering is plain CPU work, so it needs no GPU, no display and no Roblox installation:

```bash
rustblox render examples/baseplate.rbxlx --out baseplate.png \
        --yaw 45 --pitch 30 --fov 70 --width 1280 --height 720
rustblox render myplace.rbxlx --out shot.png --camera 60,40,60 --look 0,5,0 --no-shading
```

The API commands speak the same HTTPS endpoints the website uses. They need `curl` on `PATH`
(that is how TLS is handled without pulling in a TLS crate):

```bash
export ROBLOSECURITY="the value of the .ROBLOSECURITY cookie"
rustblox api whoami
rustblox api user 1
rustblox api game 1818
rustblox api servers 1818
rustblox api thumbnail 1 --size 420x420

export ROBLOX_API_KEY="your Open Cloud key"
rustblox api datastore --universe 1234 --store PlayerData --key "player/42"
rustblox api message   --universe 1234 --topic Restart --message "server restarting"
```

## Crates

| Crate | What lives there |
|---|---|
| [`rustblox-core`](crates/rustblox-core) | datatypes, the instance tree, the camera, bounding boxes |
| [`rustblox-codec`](crates/rustblox-codec) | LZ4 blocks, DEFLATE/zlib, CRC-32/Adler-32, PNG writer |
| [`rustblox-rbx`](crates/rustblox-rbx) | XML place/model reader + writer, binary `.rbxl`/`.rbxm` reader + writer |
| [`rustblox-render`](crates/rustblox-render) | scene building from instances, software rasteriser, OBJ export |
| [`rustblox-api`](crates/rustblox-api) | JSON parser, HTTP transport, Web API and Open Cloud endpoints |
| [`rustblox-cli`](crates/rustblox-cli) | the `rustblox` binary |

See [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) for the flow of data, and
[`docs/FILE-FORMATS.md`](docs/FILE-FORMATS.md) for the formats themselves.

## What RustBlox is *not*

* **Not a replacement for the Roblox player.** The live client↔server protocol is proprietary,
  undocumented and encrypted; RustBlox does not touch it, and nothing here logs into the game,
  joins experiences, or bypasses any protection. This is deliberate: see
  [`docs/ROADMAP.md`](docs/ROADMAP.md) for what is realistic and what is not.
* **Not affiliated with Roblox Corporation.** "Roblox" is a trademark of Roblox Corporation.
  RustBlox ships no Roblox code or assets; it parses publicly documented file formats.
* **Not a physics engine, not a Luau runtime, not a shader-perfect renderer.** Parts are drawn
  as boxes with flat shading; `Script` sources are preserved as text but never executed.

Use it as a file-format toolkit, a scene inspector, a batch screenshotter or a research
project — not as a client that pretends to be the Roblox app.

## How it is built and checked

* **Zero dependencies and zero `unsafe`:** every crate starts with `#![forbid(unsafe_code)]`,
  there are no build scripts and no procedural macros, so `cargo build` works offline on any
  platform.
* **Every layer is tested:** unit tests per module (vector maths, `CFrame` conventions, palette,
  place parsing, LZ4/zlib vectors generated by Python's `zlib`, the exact bytes of a PNG, JSON
  parsing, HTTP response splitting, argument parsing), integration tests per crate, and
  end-to-end tests that run the real binary against `examples/baseplate.rbxlx`.
* **`tools/rbxref.py` is an independent reference implementation** of the same pipeline in
  Python: it prints the numbers the Rust tests assert (`python3 tools/rbxref.py check ...`) and
  produced the screenshot above. If the Rust code and the reference disagree, one of them is
  wrong — which is exactly the point.
* **Rust 1.72+, edition 2021**; CI runs `rustfmt --check`, the whole test suite, a release
  build on Linux/macOS/Windows, and `clippy` as an advisory pass.

## Po polsku (skrót)

RustBlox to napisany od zera w Ruście odpowiednik tego, czym RustCord jest dla Discorda — ale
po stronie *plików i silnika* Robloxa, bo tylko ta część jest publiczna i legalna do
odtworzenia. Czyta i zapisuje place/modele (`.rbxlx`, `.rbxmx`, `.rbxl`, `.rbxm`), buduje z nich
scenę i renderuje ją do PNG (albo OBJ-a do Blendera) programowym rasteryzerem, a do tego gada
z publicznym Web API i Open Cloud (cookie `.ROBLOSECURITY`, klucz API, DataStore, Messaging
Service). Zero zależności, zero `unsafe`, brak własnego protokołu gry — to świadoma decyzja, nie
brak ambicji: szczegóły w `docs/ROADMAP.md`.

```bash
cargo build --release
./target/release/rustblox info examples/showcase.rbxlx
./target/release/rustblox render examples/showcase.rbxlx --out moj_render.png
```

## License

MIT — see [LICENSE](LICENSE).
