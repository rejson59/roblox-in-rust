# Architecture

RustBlox is a workspace of six small crates. Dependencies only ever point inwards — nothing
depends on the CLI, and the two "leaf" layers (`codec`, `core`) depend on nothing but `std`.

```text
                      rustblox-cli  (the `rustblox` binary)
                        │     │     │
             ┌──────────┘     │     └────────────┐
             ▼                ▼                  ▼
   rustblox-render      rustblox-rbx       rustblox-api
        │    │               │   │              │
        │    └──────► rustblox-codec ◄┘         │
        │                    │                  │
        └────────────► rustblox-core ◄──────────┘
                             (std only)
```

| Crate | Responsibility | Depends on |
|---|---|---|
| `rustblox-core` | datatypes, instance tree, camera, AABB | — |
| `rustblox-codec` | LZ4, DEFLATE/zlib, CRC-32/Adler-32, PNG | `core` (for `Error`) |
| `rustblox-rbx` | `.rbxlx`/`.rbxmx` and `.rbxl`/`.rbxm` readers + writers | `core`, `codec` |
| `rustblox-render` | scene building, rasteriser, OBJ | `core`, `codec` |
| `rustblox-api` | JSON, HTTP transport, Web API / Open Cloud | `core` |
| `rustblox-cli` | argument parsing, commands, output formatting | all of the above |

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
      ├─► Scene::from_instance()       BasePart → 12 triangles, colours, bounds
      │        │
      │        ├─► render()            camera → view space → clip → project → z-buffer → pixels
      │        │       └─► encode_png()   stored-DEFLATE PNG → file
      │        └─► export_obj()        Wavefront OBJ → file
      │
      └─► CLI printers                 info / tree / props
```

`rustblox-api` is a separate branch of the diagram: it never touches place files. It turns
`Client` method calls into `HttpRequest`s, hands them to a `Transport` (by default a `curl`
subprocess, which supplies TLS), parses the JSON answer with `rustblox_api::json` and maps it
into `models::{User, Game, Server, Thumbnail}`.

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
| `crates/rustblox-render/src/raster.rs` | near-plane clipping and the barycentric z-buffer |
| `crates/rustblox-api/src/http.rs` | `curl --include` output → `HttpResponse`, redirect chains included |
| `tools/rbxref.py` | the independent Python reference of the same algorithms |

## Testing strategy

1. **Unit tests** next to the code, for maths and parsers (`cargo test`).
2. **Vector tests** with bytes produced elsewhere: the LZ4 block `[0x15,'a',0x01,0x00,0x00]`,
   three zlib streams generated by Python's `zlib` (one per DEFLATE block type), and the exact
   86 bytes of a 2×2 PNG.
3. **Round-trip tests:** parse → write → parse must reproduce the tree, for XML and (within the
   format's per-class property rules) for binary.
4. **Example tests** with numbers printed by `tools/rbxref.py`, not by the Rust code itself.
5. **End-to-end tests** that spawn the compiled binary and check its output and the files it
   writes.
