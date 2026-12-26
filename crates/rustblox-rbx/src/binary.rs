//! The binary place/model format: `.rbxl` and `.rbxm`.
//!
//! A binary Roblox file is a 32-byte header followed by length-prefixed *chunks*. Chunks are
//! either stored raw or compressed with LZ4/zlib; the reader sniffs which one, so both old
//! (zlib) and new (LZ4) files work.
//!
//! ```text
//! header : "<roblox!" 89 FF 0D 0A 1A 0A  u16 version  u32 classes  u32 instances  8 x 00
//! chunk  : [4] name  u32 compressed_len  u32 uncompressed_len  u32 reserved  payload
//! ```
//!
//! The interesting chunks are `INST` (a class and the referents that belong to it), `PRNT`
//! (child -> parent links), `PROP` (values for one property of every instance of a class),
//! `SSTR` (shared strings) and `END`. Everything is little-endian.
//!
//! ## What is exact and what is best effort
//!
//! The chunk framing, the interleaved-integer encoding and the property types RustBlox reads
//! and writes are implemented exactly as described above, and [`write`]/[`parse`] round-trip
//! in the tests. Two corners are deliberately lenient, and are called out in the warnings the
//! parser returns: `SSTR` (rare; parsed as a plain string table) and property types RustBlox
//! does not model yet (those properties are skipped instead of failing the whole file).

use rustblox_codec::{decompress_block, zlib_decompress};
use rustblox_core::{
    BrickColor, CFrame, Color3, Error, Instance, Result, Value, Vector2, Vector3,
};
use std::collections::BTreeMap;

/// The eight magic bytes of a binary place file.
pub const MAGIC: &[u8] = b"<roblox!";
const SIGNATURE: [u8; 6] = [0x89, 0xFF, 0x0D, 0x0A, 0x1A, 0x0A];
const HEADER_SIZE: usize = 32;
const CHUNK_HEADER_SIZE: usize = 16;

/// A parsed binary file: the tree plus anything the parser had to skip.
#[derive(Clone, Debug)]
pub struct Place {
    /// The instance tree, rooted at a `DataModel`.
    pub root: Instance,
    /// Human readable notes about properties or chunks RustBlox could not decode.
    pub warnings: Vec<String>,
}

/// Parses a binary place or model file.
pub fn parse(bytes: &[u8]) -> Result<Instance> {
    Ok(parse_detailed(bytes)?.root)
}

/// Parses a binary place or model file, keeping the warnings.
pub fn parse_detailed(bytes: &[u8]) -> Result<Place> {
    let chunks = read_chunks(bytes)?;
    let mut class_names: BTreeMap<u32, String> = BTreeMap::new();
    let mut class_referents: BTreeMap<u32, Vec<i32>> = BTreeMap::new();
    let mut parents: Vec<(i32, i32)> = Vec::new();
    let mut shared_strings: Vec<String> = Vec::new();
    let mut pending_properties: Vec<(u32, String, u8, Vec<u8>)> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();

    for chunk in &chunks {
        let mut reader = Reader::new(&chunk.payload);
        match &chunk.name {
            b"INST" => {
                let class_id = reader.read_u32()?;
                let class_name = reader.read_string()?;
                let _instantiation_scheme = reader.read_u8()?;
                let count = reader.read_u32()? as usize;
                let referents = read_interleaved_i32(&mut reader, count)?;
                class_names.insert(class_id, class_name);
                class_referents.insert(class_id, referents);
            }
            b"PRNT" => {
                let count = reader.read_u32()? as usize;
                let children = read_interleaved_i32(&mut reader, count)?;
                let parent_list = read_interleaved_i32(&mut reader, count)?;
                for (child, parent) in children.iter().zip(parent_list.iter()) {
                    parents.push((*child, *parent));
                }
            }
            b"SSTR" => match read_shared_strings(&mut reader) {
                Ok(strings) => shared_strings = strings,
                Err(error) => warnings.push(format!("SSTR chunk skipped: {}", error)),
            },
            b"PROP" => {
                let class_id = reader.read_u32()?;
                let name = reader.read_string()?;
                let type_id = reader.read_u8()?;
                pending_properties.push((class_id, name, type_id, chunk.payload[reader.position..].to_vec()));
            }
            b"META" => {}
            b"END\0" => break,
            other => warnings.push(format!(
                "unknown chunk {:?} skipped",
                String::from_utf8_lossy(*other)
            )),
        }
    }

    // Build one instance per referent, in a deterministic order.
    let mut instances: BTreeMap<i32, Instance> = BTreeMap::new();
    for (class_id, referents) in &class_referents {
        let class_name = class_names
            .get(class_id)
            .cloned()
            .unwrap_or_else(|| format!("UnknownClass{}", class_id));
        for referent in referents {
            instances.insert(*referent, Instance::with_class(class_name.clone()));
        }
    }

    // Apply property chunks: values arrive in the same order as the class's referents.
    for (class_id, name, type_id, payload) in &pending_properties {
        let referents = match class_referents.get(class_id) {
            Some(referents) => referents.clone(),
            None => {
                warnings.push(format!("property {} refers to unknown class {}", name, class_id));
                continue;
            }
        };
        let mut reader = Reader::new(payload);
        let values = match read_property_values(&mut reader, *type_id, referents.len(), &shared_strings)
        {
            Ok(values) => values,
            Err(error) => {
                warnings.push(format!("property {} skipped: {}", name, error));
                continue;
            }
        };
        for (referent, value) in referents.iter().zip(values.into_iter()) {
            let value = match value {
                Some(value) => value,
                None => continue,
            };
            if let Some(instance) = instances.get_mut(referent) {
                if name == "Name" {
                    if let Some(text) = value.as_str() {
                        instance.name = text.to_string();
                    }
                } else {
                    instance.properties.insert(name.clone(), value);
                }
            }
        }
    }

    // Attach children.
    let mut children_of: BTreeMap<i32, Vec<i32>> = BTreeMap::new();
    let mut has_parent: Vec<i32> = Vec::new();
    for (child, parent) in &parents {
        children_of.entry(*parent).or_default().push(*child);
        has_parent.push(*child);
    }

    let mut root = Instance::with_class("DataModel");
    let top_level: Vec<i32> = instances
        .keys()
        .copied()
        .filter(|referent| !has_parent.contains(referent))
        .collect();
    for referent in top_level {
        root.add_child(build_instance(referent, &instances, &children_of));
    }
    if root.children.is_empty() {
        root.add_child(Instance::with_class("Workspace"));
    }

    Ok(Place { root, warnings })
}

fn build_instance(
    referent: i32,
    instances: &BTreeMap<i32, Instance>,
    children_of: &BTreeMap<i32, Vec<i32>>,
) -> Instance {
    let mut instance = match instances.get(&referent) {
        Some(instance) => instance.clone(),
        None => Instance::with_class("Unknown"),
    };
    if let Some(children) = children_of.get(&referent) {
        for child in children {
            instance.add_child(build_instance(*child, instances, children_of));
        }
    }
    instance
}

fn read_shared_strings(reader: &mut Reader<'_>) -> Result<Vec<String>> {
    let count = reader.read_u32()? as usize;
    let mut strings = Vec::with_capacity(count.min(4096));
    for _ in 0..count {
        let _hash = reader.read_u32()?;
        strings.push(reader.read_string()?);
    }
    Ok(strings)
}

/// Reads the `InterleavedInt32` encoding used for referent arrays.
fn read_interleaved_i32(reader: &mut Reader<'_>, count: usize) -> Result<Vec<i32>> {
    let transformed = reader.read_u8()? != 0;
    let mut values = Vec::with_capacity(count);
    if !transformed {
        for _ in 0..count {
            values.push(reader.read_i32()?);
        }
        return Ok(values);
    }
    if count == 0 {
        return Ok(values);
    }
    let mut previous = reader.read_i32()?;
    values.push(previous);
    for _ in 1..count {
        let raw = reader.read_u8()?;
        let delta = ((raw >> 1) as i8) ^ -((raw & 1) as i8);
        if delta == 0 {
            previous = reader.read_i32()?;
        } else {
            previous += delta as i32;
        }
        values.push(previous);
    }
    Ok(values)
}

/// One property value slot per instance; `None` means "leave the default".
type PropertyValues = Vec<Option<Value>>;

fn read_property_values(
    reader: &mut Reader<'_>,
    type_id: u8,
    count: usize,
    shared_strings: &[String],
) -> Result<PropertyValues> {
    let mut values: PropertyValues = Vec::with_capacity(count);
    for _ in 0..count {
        let value = match type_id {
            1 => Value::String(reader.read_string()?),
            2 => Value::Bool(reader.read_u8()? != 0),
            3 => Value::Int(i64::from(reader.read_i32()?)),
            4 => Value::Float(f64::from(reader.read_f32()?)),
            5 => Value::Float(reader.read_f64()?),
            11 => Value::BrickColor(BrickColor::new(reader.read_u32()? as u16)),
            12 => {
                let r = reader.read_f32()?;
                let g = reader.read_f32()?;
                let b = reader.read_f32()?;
                Value::Color3(Color3::new(r, g, b))
            }
            13 => Value::Vector2(Vector2::new(reader.read_f32()?, reader.read_f32()?)),
            14 => Value::Vector3(Vector3::new(
                reader.read_f32()?,
                reader.read_f32()?,
                reader.read_f32()?,
            )),
            16 => {
                let mut rows = [0.0_f32; 12];
                for row in rows.iter_mut() {
                    *row = reader.read_f32()?;
                }
                Value::CFrame(CFrame::from_rows(&rows))
            }
            18 => Value::Enum(reader.read_u32()?.to_string()),
            19 => Value::Referent(reader.read_i32()?.to_string()),
            26 => Value::Color3(Color3::from_rgb(
                reader.read_u8()?,
                reader.read_u8()?,
                reader.read_u8()?,
            )),
            27 => Value::Int(reader.read_i64()?),
            28 => {
                let index = reader.read_u32()? as usize;
                Value::String(
                    shared_strings
                        .get(index)
                        .cloned()
                        .ok_or_else(|| Error::new(format!("shared string {} is missing", index)))?,
                )
            }
            29 => Value::String(reader.read_string()?),
            other => {
                return Err(Error::new(format!(
                    "unsupported property type id {} (see binaryformat.md)",
                    other
                )))
            }
        };
        values.push(Some(value));
    }
    Ok(values)
}

struct Chunk {
    name: [u8; 4],
    payload: Vec<u8>,
}

fn read_chunks(bytes: &[u8]) -> Result<Vec<Chunk>> {
    if bytes.len() < HEADER_SIZE {
        return Err(Error::new("binary: file is shorter than the 32-byte header"));
    }
    if !bytes.starts_with(MAGIC) {
        return Err(Error::new("binary: missing the <roblox! magic"));
    }
    let mut offset = HEADER_SIZE;
    let mut chunks = Vec::new();

    while offset + CHUNK_HEADER_SIZE <= bytes.len() {
        let header = &bytes[offset..offset + CHUNK_HEADER_SIZE];
        let mut name = [0_u8; 4];
        name.copy_from_slice(&header[0..4]);
        let compressed_len = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
        let uncompressed_len =
            u32::from_le_bytes([header[8], header[9], header[10], header[11]]) as usize;
        offset += CHUNK_HEADER_SIZE;

        let payload_len = if compressed_len == 0 { uncompressed_len } else { compressed_len };
        if offset + payload_len > bytes.len() {
            return Err(Error::new(format!(
                "binary: chunk {:?} claims {} bytes but only {} remain",
                String::from_utf8_lossy(&name),
                payload_len,
                bytes.len() - offset
            )));
        }
        let payload = &bytes[offset..offset + payload_len];
        offset += payload_len;

        let payload = if compressed_len == 0 {
            payload.to_vec()
        } else {
            decompress_chunk(payload, uncompressed_len)?
        };
        chunks.push(Chunk { name, payload });
        if &name == b"END\0" || &name == b"END " {
            break;
        }
    }
    Ok(chunks)
}

/// Decompresses a chunk payload, sniffing whether it is a zlib stream or an LZ4 block.
fn decompress_chunk(payload: &[u8], expected_len: usize) -> Result<Vec<u8>> {
    let looks_like_zlib = payload.len() >= 2
        && payload[0] & 0x0F == 8
        && ((u16::from(payload[0]) << 8 | u16::from(payload[1])) % 31 == 0);
    if looks_like_zlib {
        if let Ok(data) = zlib_decompress(payload) {
            return Ok(data);
        }
    }
    decompress_block(payload, expected_len)
}

// ---------------------------------------------------------------------------------------
// Writing
// ---------------------------------------------------------------------------------------

/// A flattened instance, ready to be written.
struct FlatInstance {
    referent: i32,
    class_name: String,
    parent: Option<i32>,
    name: String,
    properties: BTreeMap<String, Value>,
}

/// Serialises an instance tree as a binary `.rbxl`/`.rbxm` file with uncompressed chunks.
pub fn write(tree: &Instance) -> Result<Vec<u8>> {
    let mut flat: Vec<FlatInstance> = Vec::new();
    let roots: Vec<&Instance> = if tree.class_name == "DataModel" {
        tree.children.iter().collect()
    } else {
        vec![tree]
    };
    for root in roots {
        flatten(root, None, &mut flat);
    }

    // Group referents by class, in first-seen order, and assign class ids.
    let mut class_order: Vec<String> = Vec::new();
    let mut class_members: BTreeMap<String, Vec<i32>> = BTreeMap::new();
    for instance in &flat {
        if !class_members.contains_key(&instance.class_name) {
            class_order.push(instance.class_name.clone());
        }
        class_members.entry(instance.class_name.clone()).or_default().push(instance.referent);
    }

    let mut chunks: Vec<([u8; 4], Vec<u8>)> = Vec::new();

    for (class_id, class_name) in class_order.iter().enumerate() {
        let referents = match class_members.get(class_name) {
            Some(referents) => referents,
            None => continue,
        };
        let mut payload = Vec::new();
        write_u32(&mut payload, class_id as u32);
        write_string(&mut payload, class_name);
        payload.push(0); // instantiation scheme: plain instances
        write_u32(&mut payload, referents.len() as u32);
        payload.push(0); // referents are stored plainly
        for referent in referents {
            write_i32(&mut payload, *referent);
        }
        chunks.push((*b"INST", payload));
    }

    // One PROP chunk per (class, property) that every member of the class carries.
    for (class_id, class_name) in class_order.iter().enumerate() {
        let referents = match class_members.get(class_name) {
            Some(referents) => referents,
            None => continue,
        };
        let members: Vec<&FlatInstance> = referents
            .iter()
            .filter_map(|referent| flat.iter().find(|item| item.referent == *referent))
            .collect();

        let mut keys: Vec<String> = Vec::new();
        if let Some(first) = members.first() {
            keys = first.properties.keys().cloned().collect();
        }
        for key in keys {
            let mut type_id = None;
            let mut all_present = true;
            for member in &members {
                match member.properties.get(&key) {
                    Some(value) => {
                        let id = property_type_id(value);
                        match id {
                            Some(id) => {
                                if let Some(existing) = type_id {
                                    if existing != id {
                                        all_present = false;
                                        break;
                                    }
                                } else {
                                    type_id = Some(id);
                                }
                            }
                            None => {
                                all_present = false;
                                break;
                            }
                        }
                    }
                    None => {
                        all_present = false;
                        break;
                    }
                }
            }
            let type_id = match (all_present, type_id) {
                (true, Some(type_id)) => type_id,
                _ => continue,
            };

            let mut payload = Vec::new();
            write_u32(&mut payload, class_id as u32);
            write_string(&mut payload, &key);
            payload.push(type_id);
            for member in &members {
                if let Some(value) = member.properties.get(&key) {
                    write_value(&mut payload, value)?;
                }
            }
            chunks.push((*b"PROP", payload));
        }
    }

    // Parent links.
    let mut children: Vec<i32> = Vec::new();
    let mut parents: Vec<i32> = Vec::new();
    for instance in &flat {
        if let Some(parent) = instance.parent {
            children.push(instance.referent);
            parents.push(parent);
        }
    }
    let mut payload = Vec::new();
    write_u32(&mut payload, children.len() as u32);
    payload.push(0);
    for child in &children {
        write_i32(&mut payload, *child);
    }
    payload.push(0);
    for parent in &parents {
        write_i32(&mut payload, *parent);
    }
    chunks.push((*b"PRNT", payload));
    chunks.push(([b'E', b'N', b'D', 0], Vec::new()));

    // Assemble the file.
    let mut output = Vec::new();
    output.extend_from_slice(MAGIC);
    output.extend_from_slice(&SIGNATURE);
    write_u16(&mut output, 0);
    write_u32(&mut output, class_order.len() as u32);
    write_u32(&mut output, flat.len() as u32);
    output.extend_from_slice(&[0_u8; 8]);

    for (name, payload) in &chunks {
        output.extend_from_slice(name);
        write_u32(&mut output, 0); // compressed length: 0 = stored raw
        write_u32(&mut output, payload.len() as u32);
        write_u32(&mut output, 0);
        output.extend_from_slice(payload);
    }
    Ok(output)
}

fn flatten(instance: &Instance, parent: Option<i32>, out: &mut Vec<FlatInstance>) {
    let referent = out.len() as i32;
    out.push(FlatInstance {
        referent,
        class_name: instance.class_name.clone(),
        parent,
        name: instance.name.clone(),
        properties: instance.properties.clone(),
    });
    for child in &instance.children {
        flatten(child, Some(referent), out);
    }
}

fn property_type_id(value: &Value) -> Option<u8> {
    match value {
        Value::String(_) | Value::Content(_) => Some(1),
        Value::Bool(_) => Some(2),
        Value::Int(number) if *number >= i32::MIN as i64 && *number <= i32::MAX as i64 => Some(3),
        Value::Int(_) => Some(27),
        Value::Float(_) => Some(5),
        Value::Vector2(_) => Some(13),
        Value::Vector3(_) => Some(14),
        Value::CFrame(_) => Some(16),
        Value::Color3(_) => Some(12),
        Value::BrickColor(_) => Some(11),
        Value::Enum(_) => Some(18),
        Value::Referent(_) => Some(19),
        Value::Raw(_) => None,
    }
}

fn write_value(payload: &mut Vec<u8>, value: &Value) -> Result<()> {
    match value {
        Value::String(text) | Value::Content(text) => write_string(payload, text),
        Value::Bool(flag) => payload.push(u8::from(*flag)),
        Value::Int(number) if *number >= i32::MIN as i64 && *number <= i32::MAX as i64 => {
            write_i32(payload, *number as i32)
        }
        Value::Int(number) => {
            payload.extend_from_slice(&number.to_le_bytes());
        }
        Value::Float(number) => payload.extend_from_slice(&number.to_le_bytes()),
        Value::Vector2(vector) => {
            payload.extend_from_slice(&vector.x.to_le_bytes());
            payload.extend_from_slice(&vector.y.to_le_bytes());
        }
        Value::Vector3(vector) => {
            payload.extend_from_slice(&vector.x.to_le_bytes());
            payload.extend_from_slice(&vector.y.to_le_bytes());
            payload.extend_from_slice(&vector.z.to_le_bytes());
        }
        Value::CFrame(cframe) => {
            for number in cframe.to_rows() {
                payload.extend_from_slice(&number.to_le_bytes());
            }
        }
        Value::Color3(color) => {
            payload.extend_from_slice(&color.r.to_le_bytes());
            payload.extend_from_slice(&color.g.to_le_bytes());
            payload.extend_from_slice(&color.b.to_le_bytes());
        }
        Value::BrickColor(color) => write_u32(payload, u32::from(color.number())),
        Value::Enum(text) => {
            let token = text.parse::<u32>().unwrap_or(0);
            write_u32(payload, token);
        }
        Value::Referent(text) => {
            let referent = text.parse::<i32>().unwrap_or(0);
            write_i32(payload, referent);
        }
        Value::Raw(text) => {
            return Err(Error::new(format!(
                "cannot serialise a raw property value to the binary format: {}",
                text
            )))
        }
    }
    Ok(())
}

fn write_u16(output: &mut Vec<u8>, value: u16) {
    output.extend_from_slice(&value.to_le_bytes());
}

fn write_u32(output: &mut Vec<u8>, value: u32) {
    output.extend_from_slice(&value.to_le_bytes());
}

fn write_i32(output: &mut Vec<u8>, value: i32) {
    output.extend_from_slice(&value.to_le_bytes());
}

fn write_string(output: &mut Vec<u8>, text: &str) {
    write_u32(output, text.len() as u32);
    output.extend_from_slice(text.as_bytes());
}

// ---------------------------------------------------------------------------------------
// A little-endian reader
// ---------------------------------------------------------------------------------------

struct Reader<'a> {
    data: &'a [u8],
    position: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Reader { data, position: 0 }
    }

    fn take(&mut self, count: usize) -> Result<&'a [u8]> {
        if self.position + count > self.data.len() {
            return Err(Error::new(format!(
                "binary: unexpected end of chunk (wanted {} bytes at offset {}, chunk is {})",
                count,
                self.position,
                self.data.len()
            )));
        }
        let slice = &self.data[self.position..self.position + count];
        self.position += count;
        Ok(slice)
    }

    fn read_u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn read_u16(&mut self) -> Result<u16> {
        let bytes = self.take(2)?;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    fn read_u32(&mut self) -> Result<u32> {
        let bytes = self.take(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn read_i32(&mut self) -> Result<i32> {
        Ok(self.read_u32()? as i32)
    }

    fn read_i64(&mut self) -> Result<i64> {
        let bytes = self.take(8)?;
        let mut array = [0_u8; 8];
        array.copy_from_slice(bytes);
        Ok(i64::from_le_bytes(array))
    }

    fn read_f32(&mut self) -> Result<f32> {
        Ok(f32::from_bits(self.read_u32()?))
    }

    fn read_f64(&mut self) -> Result<f64> {
        Ok(f64::from_bits(self.read_i64()? as u64))
    }

    fn read_string(&mut self) -> Result<String> {
        let length = self.read_u32()? as usize;
        let bytes = self.take(length)?;
        Ok(String::from_utf8_lossy(bytes).into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_tree() -> Instance {
        let baseplate = Instance::new("Part", "Baseplate")
            .with_property("size", Vector3::new(512.0, 20.0, 512.0))
            .with_property("CFrame", CFrame::from_xyz(0.0, -10.0, 0.0))
            .with_property("Color3uint8", Color3::from_rgb(163, 162, 165))
            .with_property("Anchored", true);
        let spawn = Instance::new("SpawnLocation", "SpawnLocation")
            .with_property("size", Vector3::new(12.0, 1.0, 12.0))
            .with_property("CFrame", CFrame::from_xyz(0.0, 0.5, 0.0));
        Instance::with_class("Workspace").with_child(baseplate).with_child(spawn)
    }

    #[test]
    fn round_trips_through_the_binary_format() {
        let tree = Instance::with_class("DataModel").with_child(sample_tree());
        let bytes = write(&tree).unwrap();
        assert!(bytes.starts_with(MAGIC));

        let parsed = parse(&bytes).unwrap();
        assert_eq!(parsed.count(), tree.count());
        let workspace = parsed.child("Workspace").unwrap();
        let baseplate = workspace.child("Baseplate").unwrap();
        assert_eq!(baseplate.class_name, "Part");
        assert_eq!(baseplate.size(), Some(Vector3::new(512.0, 20.0, 512.0)));
        assert_eq!(baseplate.cframe().unwrap().position, Vector3::new(0.0, -10.0, 0.0));
        assert_eq!(baseplate.color(), Some(Color3::from_rgb(163, 162, 165)));
        assert!(baseplate.anchored());
        assert_eq!(workspace.children.len(), 2);
    }

    #[test]
    fn header_is_thirty_two_bytes() {
        let bytes = write(&Instance::with_class("DataModel")).unwrap();
        assert_eq!(&bytes[0..8], MAGIC);
        assert_eq!(&bytes[8..14], &SIGNATURE);
        assert_eq!(&bytes[24..32], &[0_u8; 8]);
    }

    #[test]
    fn rejects_a_file_without_the_magic() {
        let error = parse(b"not a place file at all, not even close").unwrap_err();
        assert!(error.to_string().contains("magic"), "got {}", error);
    }

    #[test]
    fn rejects_a_truncated_chunk() {
        let mut bytes = write(&Instance::with_class("DataModel")).unwrap();
        // Keep the 32-byte header and a chunk header that promises more payload than remains.
        bytes.truncate(HEADER_SIZE + CHUNK_HEADER_SIZE + 4);
        assert!(parse(&bytes).is_err());
    }

    #[test]
    fn interleaved_referents_decode_both_forms() {
        // Plain form: flag 0, then three little-endian i32 values.
        let plain = [0_u8, 1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0];
        let mut reader = Reader::new(&plain);
        assert_eq!(read_interleaved_i32(&mut reader, 3).unwrap(), vec![1, 2, 3]);

        // Transformed form: flag 1, then a first value, then one zigzag-encoded delta per
        // element; a delta of 0 means an absolute i32 follows instead.
        let transformed = [1_u8, 10, 0, 0, 0, 2, 0, 3, 0, 0, 0];
        let mut reader = Reader::new(&transformed);
        let values = read_interleaved_i32(&mut reader, 3).unwrap();
        assert_eq!(values, vec![10, 11, 3]);
    }

    #[test]
    fn zlib_compressed_chunks_are_detected() {
        // A zlib stream that inflates to a single u32 little-endian 7.
        let payload = rustblox_codec::zlib_compress_stored(&[7, 0, 0, 0]);
        let decompressed = decompress_chunk(&payload, 4).unwrap();
        assert_eq!(decompressed, vec![7, 0, 0, 0]);
    }
}
