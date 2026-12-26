# The file formats RustBlox reads and writes

Two containers, four extensions, one instance tree. This page is the short version of what the
parsers do and where they stop; the code is the long version.

## XML places and models — `.rbxlx`, `.rbxmx`

Roblox Studio's "save as XML" format. UTF-8 text, no namespaces, no DTD, no schema:

```xml
<?xml version="1.0" encoding="utf-8"?>
<roblox version="4">
  <Item class="Workspace" referent="RBX0">
    <Properties>
      <string name="Name">Workspace</string>
      <bool name="FilteringEnabled">true</bool>
    </Properties>
    <Item class="Part" referent="RBX1">
      <Properties>
        <string name="Name">Baseplate</string>
        <CoordinateFrame name="CFrame">
          <X>0</X><Y>-10</Y><Z>0</Z>
          <R00>1</R00><R01>0</R01><R02>0</R02>
          <R10>0</R10><R11>1</R11><R12>0</R12>
          <R20>0</R20><R21>0</R21><R22>1</R22>
        </CoordinateFrame>
        <Vector3 name="size"><X>512</X><Y>20</Y><Z>512</Z></Vector3>
        <BrickColor name="BrickColor">194</BrickColor>
        <Color3uint8 name="Color3uint8">4288914085</Color3uint8>
        <bool name="Anchored">true</bool>
      </Properties>
    </Item>
  </Item>
</roblox>
```

* Every `<Item>` is an instance; `class` is its class name; nested `<Item>`s are its children.
* The child element name of a property (`string`, `bool`, `int`, `float`, `Vector3`,
  `CoordinateFrame`, `Color3`, `Color3uint8`, `BrickColor`, `token`, `Content`, `Ref`,
  `ProtectedString`, ...) is its type, and the `name` attribute is its serialised name.
* A place's top-level items are services (`Workspace`, `Lighting`, `Players`, ...); services
  with no children and no properties are usually omitted. RustBlox therefore always returns a
  `DataModel` root, and adds an empty `Workspace` if a file has none.
* `Color3uint8` appears in two flavours in the wild — packed as `0xFFRRGGBB`, or as `R`/`G`/`B`
  children — and both are accepted.
* Anything RustBlox does not model yet (`NumberSequence`, `UDim2`, `Rect`, `Ray`, ...) is kept
  as a `Value::Raw` string so it shows up in `rustblox props` and is not silently dropped.

The writer emits the same shape, with referents numbered `RBX0`, `RBX1`, ... in depth-first
order, properties in alphabetical order, and the `Name` property first.

## Binary places and models — `.rbxl`, `.rbxm`

A 32-byte header followed by length-prefixed chunks, all integers little-endian:

```text
header  "<roblox!"   89 FF 0D 0A 1A 0A   u16 version   u32 classes   u32 instances   8 x 00
chunk   [4] name     u32 compressed_len   u32 uncompressed_len          u32 reserved   payload
```

`compressed_len == 0` means the payload is stored raw. Otherwise the payload is compressed with
**LZ4** (modern files) or **zlib** (older files); RustBlox sniffs which, because a zlib stream
announces itself with a valid two-byte header (the check bits must satisfy `(CMF<<8|FLG) % 31
== 0`), and falls back to LZ4 when that test or the inflate fails.

| Chunk | Contents |
|---|---|
| `META` | key/value metadata, skipped |
| `SSTR` | shared string table, parsed leniently (used by big files) |
| `INST` | one class: `u32` class id, class name, `u8` scheme, `u32` count, referent array |
| `PRNT` | `u32` count, child referent array, parent referent array |
| `PROP` | `u32` class id, property name, `u8` type id, then one value per instance of the class |
| `END\0` | end of file |

Referent arrays use Roblox's `InterleavedInt32` encoding: a `u8` flag, then either plain `i32`s,
or a first value followed by zigzag-encoded `i8` deltas where a delta of `0` means "an absolute
`i32` follows".

Because a `PROP` chunk carries *one property of every instance of one class*, the writer emits a
property only when **every** member of that class has it. A place whose parts have different
property sets therefore loses the odd ones out when converted to binary — the format's rule, not
a bug. Studio itself avoids this by writing every reflected property (including defaults).

### Property type ids RustBlox understands

| id | Type | id | Type |
|---|---|---|---|
| 1 | `String` | 16 | `CFrame` (12 × `f32`) |
| 2 | `Bool` | 18 | `Enum`/token (`u32`) |
| 3 | `Int32` | 19 | `Ref` (`i32` referent) |
| 4 | `Float32` | 26 | `Color3uint8` (3 × `u8`) |
| 5 | `Float64` | 27 | `Int64` |
| 11 | `BrickColor` | 28 | `SharedString` (index into `SSTR`) |
| 12 | `Color3` (3 × `f32`) | 29 | `ProtectedString` |
| 13 | `Vector2` | | |

Anything else (`NumberSequence`, `PhysicalProperties`, `UniqueId`, `Font`, ...) is reported as a
warning and skipped instead of failing the whole file:

```rust
let place = rustblox_rbx::binary::parse_detailed(&bytes)?;
for warning in &place.warnings {
    eprintln!("warning: {}", warning);
}
```

## Compression details

* **LZ4** is the raw block format (`token = literal_length << 4 | (match_length - 4)`, `255`
  extension bytes, 2-byte little-endian offsets, overlapping copies). RustBlox implements the
  decompressor and a literal-only compressor (`rustblox_codec::lz4`).
* **zlib** is a full DEFLATE decoder: stored, fixed-Huffman and dynamic-Huffman blocks, with the
  Adler-32 trailer verified (`rustblox_codec::inflate`).
* **PNG** output uses filter 0 and *stored* DEFLATE blocks inside a zlib wrapper, so the bytes
  are exactly predictable and testable. Files are large (roughly `width × height × 4` bytes);
  `--compress` in `tools/rbxref.py` shows the same image compressed with zlib, for comparison.

## Known limits

* Unions, `MeshPart` meshes, `Terrain` voxels and `SpecialMesh` contents live in separate mesh
  assets or in binary blobs RustBlox does not decode; they render as their bounding box (or not
  at all, for `Terrain`).
* Wedges are drawn as boxes.
* `SSTR` handling is best-effort: rare, and only used by files with very many strings.
* The binary writer produces uncompressed chunks. Roblox accepts them; Roblox-produced files are
  simply smaller.
