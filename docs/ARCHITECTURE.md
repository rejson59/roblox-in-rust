# Architecture

RustBlox is a workspace of seven small crates. Dependencies only ever point inwards — nothing
depends on a binary crate, and the two "leaf" layers (`codec`, `core`) depend on nothing but
`std`.

```text
        rustblox-client (the app)          rustblox-cli (the `rustblox` tool)
            │      │      │                   │     │     │
     ┌──────┘      │      └──────┐     ┌──────┘     │     └───────┐
     ▼             ▼             ▼     ▼            ▼             ▼
rustblox-render  rustblox-rbx  rustblox-api  (same three crates)
     │    │           │   │          │
     │    └──► rustblox-codec ◄──────┘
     │                │
     └──────────► rustblox-core ◄─────┘
                  (std only)
```

| Crate | Responsibility | Depends on |
|---|---|---|
| `rustblox-core` | datatypes, instance tree, camera, AABB | — |
| `rustblox-codec` | LZ4, DEFLATE/zlib, CRC-32/Adler-32, PNG | `core` (for `Error`) |
| `rustblox-rbx` | `.rbxlx`/`.rbxmx` and `.rbxl`/`.rbxm` readers + writers | `core`, `codec` |
| `rustblox-render` | shape tessellation, textures, rasteriser, PNG/OBJ/ANSI output | `core`, `codec` |
| `rustblox-api` | JSON, HTTP transport, Web API / Open Cloud | `core` |
| `rustblox-client` | screens, camera, terminal, event loop (the application) | `core`, `rbx`, `render`, `api` |
| `rustblox-cli` | argument parsing, commands, output formatting | `core`, `rbx`, `render`, `api` |

## Data flow: from a file to a picture

```text
place file bytes
      │
      │  rustblox_rbx::load()          picks XML or binary by extension, then by magic
      ▼
format-specific parser
      │  place_xml::{parse, write}     <Item class=…> → Instance
      │  binary::{parse, write}        INST/PRNT/PROP/SSTR chunks → Instance
      ▼
Instance tree  (rustblox_core::Instance)
      │   class_name, name, BTreeMap<String, Value>, children
      │
      ├─► Scene::from_instance()       BasePart → PartType-specific triangles, UVs, bounds
      │        │        │
      │        │        └─► shapes::part_faces()   block 12, wedge 8, corner wedge 6,
      │        │                                   cylinder 64, ball 224 triangles
      │        ├─► render()            camera → view space → clip → project → z-buffer → pixels
      │        │       ├─► encode_png()    stored-DEFLATE PNG → file
      │        │       └─► to_halfblocks() 24-bit colour + `▀` → terminal frame
      │        └─► export_obj()        Wavefront OBJ with `vt` per corner → file
      │
      └─► printers                     info / tree / props / client screens
```

`rustblox-api` is a separate branch of the diagram: it never touches place files. It turns
`Client` method calls into `HttpRequest`s, hands them to a `Transport` (by default a `curl`
subprocess, which supplies TLS), parses the JSON answer with `rustblox_api::json` and maps it
into `models::{User, Game, Server, Thumbnail}`.

## The client

`rustblox-client` is a full-screen terminal application, deliberately: a window would need
`winit`/`egui`/`wgpu`, and this project's premise is that the rewrite stands on `std` alone. The
pieces are separate on purpose so a native window can replace the last one without touching the
engine:

| Module | Responsibility |
|---|---|
| `app.rs` | the state machine: screens, menu, orbit camera, toggles, background fetches |
| `view.rs` | a frame is a `String`: header, body, footer, and the viewport |
| `terminal.rs` | `stty` raw mode, alternate screen, terminal size, escape-sequence decoding |
| `places.rs` | place discovery and lazy loading, plus the Web API game/friend lists |
| `main.rs` | argument parsing, the event loop, `--still` for CI |

A frame is built like this: the terminal is measured, the viewport is rendered at
`2 × columns × 4 × rows` pixels (two pixels per character cell horizontally because `▀` stacks
two rows vertically), `to_halfblocks` downsamples it by averaging, and the result is padded to the
terminal exactly. Nothing is drawn incrementally, so a frame is a pure function of the app state —
which is why the layout is unit-tested and why `--still` can dump one frame to stdout.

Network calls happen on background threads (`std::thread` + `std::sync::mpsc`); the event loop
polls them and never blocks on a socket, so orbiting a place stays responsive while a game list
loads.

## Design decisions

**Zero dependencies.** Every part of the pipeline that a crate normally provides (`serde`,
`reqwest`, `image`, `lz4`, `flate2`, `clap`, `thiserror`) is either implemented here or replaced
by a smaller mechanism. That keeps `cargo build` offline-capable, the audit surface tiny, and
the repository readable end to end — which is the whole point of a "rewritten from scratch"
project. The cost is honest and documented: the PNG encoder writes uncompressed DEFLATE blocks,
the JSON parser is small, and the HTTP client shells out to `curl` for TLS.

**No `unsafe`.** Every crate begins with `#![forbid(unsafe_code)]`. There is no FFI, no raw
pointer, no transmute.

**Text in, text out.** Everything the CLI prints is plain text on stdout; errors go to stderr
and set a non-zero exit code. `rustblox info examples/showcase.rbxlx` is meant to be scriptable.

**The instance tree is the only scene representation.** There is no "engine" object, no ECS, no
scene graph beyond `Instance { class_name, name, properties, children }`. Parsers produce it,
the renderer consumes it, the CLI prints it. Anything that needs more structure can add it
without changing the format layer.

**Datatypes are values, not references.** `Vector3`, `CFrame`, `Color3` are `Copy`; `Matrix3`
stores its columns the way Roblox's `CFrame` does, so `CFrame::from_rows` reads a place file's
twelve numbers directly, without a conversion matrix.

**Property names are the serialised ones.** `Part.Size` is stored as `size`, its colour as
`Color3uint8`. Rather than guess, `Instance` offers `size()`, `cframe()`, `color()`,
`brick_color()`, `transparency()`, `material()`, `anchored()` which look up the names that
actually occur in files.

## Where the interesting code is

| File | Why look at it |
|---|---|
| `crates/rustblox-core/src/cframe.rs` | the `CFrame` conventions: rotation columns, `lookAt`, composition order |
| `crates/rustblox-rbx/src/binary.rs` | the chunked binary format, interleaved referents, property type ids |
| `crates/rustblox-codec/src/inflate.rs` | a full DEFLATE decoder (fixed, dynamic and stored blocks) |
| `crates/rustblox-codec/src/png.rs` | the PNG encoder *and* the decoder (all five row filters, palette, tRNS, CRC checks) |
| `crates/rustblox-render/src/shapes.rs` | every `Enum.PartType` tessellated in local space, plus planar UV mapping |
| `crates/rustblox-render/src/texture.rs` | wrapped bilinear sampling, checkerboard generator |
| `crates/rustblox-render/src/ansi.rs` | half-block downsampling to 24-bit colour text |
| `crates/rustblox-client/src/app.rs` | the client's state machine, head-lessly testable |
| `crates/rustblox-render/src/raster.rs` | near-plane clipping and the barycentric z-buffer |
| `crates/rustblox-api/src/http.rs` | `curl --include` output → `HttpResponse`, redirect chains included |
| `tools/rbxref.py` | the independent Python reference of the same algorithms |

## Testing strategy

1. **Unit tests** next to the code, for maths and parsers (`cargo test`).
2. **Vector tests** with bytes produced elsewhere: the LZ4 block `[0x15,'a',0x01,0x00,0x00]`,
   three zlib streams generated by Python's `zlib` (one per DEFLATE block type), the exact
   86 bytes of a 2×2 PNG, and three byte-exact PNG *inputs* (RGB with Sub+Paeth filters, palette
   with Up, RGBA with Average) whose decoded RGBA is asserted.
3. **Round-trip tests:** parse → write → parse must reproduce the tree, for XML and (within the
   format's per-class property rules) for binary.
4. **Example tests** with numbers printed by `tools/rbxref.py`, not by the Rust code itself.
5. **End-to-end tests** that spawn the compiled binary and check its output and the files it
   writes.
