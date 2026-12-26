//! `.rbxlx` (place) and `.rbxmx` (model) reading and writing.
//!
//! The XML container is simple:
//!
//! ```xml
//! <roblox version="4">
//!   <Item class="Part" referent="RBX0">
//!     <Properties>
//!       <string name="Name">Baseplate</string>
//!       <Vector3 name="size"><X>512</X><Y>20</Y><Z>512</Z></Vector3>
//!     </Properties>
//!     <Item class="Part" referent="RBX1">...</Item>
//!   </Item>
//! </roblox>
//! ```
//!
//! Every `<Item>` becomes an [`Instance`]; every child of `<Properties>` becomes a property
//! keyed by its `name` attribute. A place file's top-level items are services (`Workspace`,
//! `Lighting`, ...), so [`parse`] wraps them in a `DataModel` root — a model file simply has
//! one item under that root.

use crate::xml::{self, XmlNode};
use rustblox_core::{
    BrickColor, CFrame, Color3, Error, Instance, Result, Value, Vector2, Vector3,
};
use std::collections::BTreeMap;

/// Class name of the root instance [`parse`] returns.
pub const ROOT_CLASS: &str = "DataModel";

/// Parses a `.rbxlx`/`.rbxmx` document into an instance tree rooted at a `DataModel`.
pub fn parse(source: &[u8]) -> Result<Instance> {
    let document = xml::parse_bytes(source)?;
    if document.name != "roblox" {
        return Err(Error::new(format!(
            "expected a <roblox> root element, found <{}>",
            document.name
        )));
    }

    let mut root = Instance::with_class(ROOT_CLASS);
    for node in document.children_named("Item") {
        root.add_child(parse_item(node)?);
    }
    // A place with no services at all still has to look like a place.
    if root.children.is_empty() {
        root.add_child(Instance::with_class("Workspace"));
    }
    Ok(root)
}

fn parse_item(node: &XmlNode) -> Result<Instance> {
    let class_name = node
        .attribute("class")
        .ok_or_else(|| Error::new("<Item> without a class attribute"))?
        .to_string();
    let mut instance = Instance::with_class(class_name);

    if let Some(properties) = node.child("Properties") {
        for property in &properties.children {
            if let Some((key, value)) = parse_property(property) {
                if key == "Name" {
                    if let Some(name) = value.as_str() {
                        instance.name = name.to_string();
                    }
                } else {
                    instance.properties.insert(key, value);
                }
            }
        }
    }
    // `Name` may also arrive as an attribute in hand-written files.
    if let Some(name) = node.attribute("name") {
        instance.name = name.to_string();
    }

    for child in node.children_named("Item") {
        instance.add_child(parse_item(child)?);
    }
    Ok(instance)
}

fn parse_property(node: &XmlNode) -> Option<(String, Value)> {
    let key = node.attribute("name")?.to_string();
    let text = node.text_trimmed().to_string();
    let value = match node.name.as_str() {
        "string" | "ProtectedString" | "BinaryString" | "SharedString" => Value::String(text),
        "bool" => Value::Bool(matches!(text.as_str(), "true" | "True" | "1")),
        "int" | "int64" => Value::Int(text.parse::<i64>().unwrap_or(0)),
        "float" | "double" => Value::Float(text.parse::<f64>().unwrap_or(0.0)),
        "Vector2" => Value::Vector2(Vector2::new(
            child_f32(node, "X").unwrap_or(0.0),
            child_f32(node, "Y").unwrap_or(0.0),
        )),
        "Vector3" => Value::Vector3(Vector3::new(
            child_f32(node, "X").unwrap_or(0.0),
            child_f32(node, "Y").unwrap_or(0.0),
            child_f32(node, "Z").unwrap_or(0.0),
        )),
        "CoordinateFrame" => Value::CFrame(parse_cframe(node)),
        "Color3" => Value::Color3(Color3::new(
            child_f32(node, "R").unwrap_or(0.0),
            child_f32(node, "G").unwrap_or(0.0),
            child_f32(node, "B").unwrap_or(0.0),
        )),
        "Color3uint8" => Value::Color3(parse_color3_uint8(node)),
        "BrickColor" => {
            Value::BrickColor(BrickColor::new(text.parse::<u16>().unwrap_or(194)))
        }
        "token" => Value::Enum(text),
        "Content" => Value::Content(text),
        "Ref" => Value::Referent(text),
        other => {
            // NumberSequence, ColorSequence, UDim, UDim2, Ray, PhysicalProperties, ... : keep
            // the raw markup so `rustblox props` can show *something* and nothing is lost.
            let mut raw = String::new();
            for child in &node.children {
                if !raw.is_empty() {
                    raw.push(' ');
                }
                raw.push_str(&child.name);
                raw.push('=');
                raw.push_str(child.text_trimmed());
            }
            if raw.is_empty() {
                raw = format!("{}:{}", other, text);
            } else {
                raw = format!("{}: {}", other, raw);
            }
            Value::Raw(raw)
        }
    };
    Some((key, value))
}

fn child_f32(node: &XmlNode, name: &str) -> Option<f32> {
    node.child_text(name).and_then(|text| text.parse::<f32>().ok())
}

fn parse_cframe(node: &XmlNode) -> CFrame {
    let mut rows = [0.0_f32; 12];
    let names = ["X", "Y", "Z", "R00", "R01", "R02", "R10", "R11", "R12", "R20", "R21", "R22"];
    for (index, name) in names.iter().enumerate() {
        let default = if matches!(index, 3 | 7 | 11) { 1.0 } else { 0.0 };
        rows[index] = child_f32(node, name).unwrap_or(default);
    }
    CFrame::from_rows(&rows)
}

/// `.rbxlx` writes a `Color3uint8` either as a decimal `u32` (`0xFFRRGGBB`) or as `R`/`G`/`B`
/// children, depending on the writer. Both are handled.
fn parse_color3_uint8(node: &XmlNode) -> Color3 {
    if node.child("R").is_some() {
        return Color3::new(
            child_f32(node, "R").unwrap_or(0.0),
            child_f32(node, "G").unwrap_or(0.0),
            child_f32(node, "B").unwrap_or(0.0),
        );
    }
    let text = node.text_trimmed();
    match text.parse::<u32>() {
        Ok(packed) => Color3::from_rgb(
            ((packed >> 16) & 0xFF) as u8,
            ((packed >> 8) & 0xFF) as u8,
            (packed & 0xFF) as u8,
        ),
        Err(_) => Color3::from_rgb(163, 162, 165),
    }
}

/// Serialises an instance tree as a `.rbxlx` document.
///
/// A `DataModel` root is written as the document's top-level items (services); any other root
/// becomes a single `<Item>`.
pub fn write(tree: &Instance) -> String {
    let mut output = String::new();
    output.push_str("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
    output.push_str("<roblox version=\"4\">\n");
    let mut next_referent = 0_usize;
    if tree.class_name == ROOT_CLASS {
        for child in &tree.children {
            write_item(&mut output, child, 1, &mut next_referent);
        }
    } else {
        write_item(&mut output, tree, 1, &mut next_referent);
    }
    output.push_str("</roblox>\n");
    output
}

fn indent(level: usize) -> String {
    "  ".repeat(level)
}

fn write_item(output: &mut String, instance: &Instance, level: usize, next_referent: &mut usize) {
    let referent = *next_referent;
    *next_referent += 1;
    let pad = indent(level);
    output.push_str(&format!(
        "{}<Item class=\"{}\" referent=\"RBX{}\">\n",
        pad,
        xml::escape_entities(&instance.class_name),
        referent
    ));
    output.push_str(&format!("{}  <Properties>\n", pad));
    output.push_str(&format!(
        "{}    <string name=\"Name\">{}</string>\n",
        pad,
        xml::escape_entities(&instance.name)
    ));
    for (key, value) in &instance.properties {
        write_property(output, key, value, level + 2);
    }
    output.push_str(&format!("{}  </Properties>\n", pad));
    for child in &instance.children {
        write_item(output, child, level + 1, next_referent);
    }
    output.push_str(&format!("{}</Item>\n", pad));
}

fn number(value: f32) -> String {
    let mut text = format!("{}", value);
    if text == "-0" {
        text = "0".to_string();
    }
    text
}

fn write_property(output: &mut String, key: &str, value: &Value, level: usize) {
    let pad = indent(level);
    let key = xml::escape_entities(key);
    match value {
        Value::String(text) => output.push_str(&format!(
            "{}<string name=\"{}\">{}</string>\n",
            pad,
            key,
            xml::escape_entities(text)
        )),
        Value::Bool(value) => output.push_str(&format!(
            "{}<bool name=\"{}\">{}</bool>\n",
            pad, key, value
        )),
        Value::Int(value) => {
            if *value > i32::MAX as i64 || *value < i32::MIN as i64 {
                output.push_str(&format!("{}<int64 name=\"{}\">{}</int64>\n", pad, key, value));
            } else {
                output.push_str(&format!("{}<int name=\"{}\">{}</int>\n", pad, key, value));
            }
        }
        Value::Float(value) => output.push_str(&format!(
            "{}<float name=\"{}\">{}</float>\n",
            pad,
            key,
            number(*value as f32)
        )),
        Value::Vector2(vector) => output.push_str(&format!(
            "{}<Vector2 name=\"{}\"><X>{}</X><Y>{}</Y></Vector2>\n",
            pad,
            key,
            number(vector.x),
            number(vector.y)
        )),
        Value::Vector3(vector) => output.push_str(&format!(
            "{}<Vector3 name=\"{}\"><X>{}</X><Y>{}</Y><Z>{}</Z></Vector3>\n",
            pad,
            key,
            number(vector.x),
            number(vector.y),
            number(vector.z)
        )),
        Value::CFrame(cframe) => {
            let rows = cframe.to_rows();
            let names = ["X", "Y", "Z", "R00", "R01", "R02", "R10", "R11", "R12", "R20", "R21", "R22"];
            output.push_str(&format!("{}<CoordinateFrame name=\"{}\">", pad, key));
            for (index, name) in names.iter().enumerate() {
                output.push_str(&format!("<{}>{}</{}>", name, number(rows[index]), name));
            }
            output.push_str("</CoordinateFrame>\n");
        }
        Value::Color3(color) => output.push_str(&format!(
            "{}<Color3 name=\"{}\"><R>{}</R><G>{}</G><B>{}</B></Color3>\n",
            pad,
            key,
            number(color.r),
            number(color.g),
            number(color.b)
        )),
        Value::BrickColor(color) => output.push_str(&format!(
            "{}<BrickColor name=\"{}\">{}</BrickColor>\n",
            pad,
            key,
            color.number()
        )),
        Value::Enum(text) => output.push_str(&format!(
            "{}<token name=\"{}\">{}</token>\n",
            pad,
            key,
            xml::escape_entities(text)
        )),
        Value::Content(text) => output.push_str(&format!(
            "{}<Content name=\"{}\">{}</Content>\n",
            pad,
            key,
            xml::escape_entities(text)
        )),
        Value::Referent(text) => output.push_str(&format!(
            "{}<Ref name=\"{}\">{}</Ref>\n",
            pad,
            key,
            xml::escape_entities(text)
        )),
        Value::Raw(text) => output.push_str(&format!(
            "{}<string name=\"{}\">{}</string>\n",
            pad,
            key,
            xml::escape_entities(text)
        )),
    }
}

/// Collects `(property name, Value)` pairs of one instance, for tests and the CLI.
pub fn property_pairs(instance: &Instance) -> Vec<(String, Value)> {
    let mut pairs: BTreeMap<String, Value> = BTreeMap::new();
    pairs.insert("Name".to_string(), Value::String(instance.name.clone()));
    for (key, value) in &instance.properties {
        pairs.insert(key.clone(), value.clone());
    }
    pairs.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOCUMENT: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<roblox version="4">
  <Item class="Workspace" referent="RBX0">
    <Properties>
      <string name="Name">Workspace</string>
    </Properties>
    <Item class="Part" referent="RBX1">
      <Properties>
        <string name="Name">Baseplate</string>
        <CoordinateFrame name="CFrame"><X>0</X><Y>-10</Y><Z>0</Z><R00>1</R00><R01>0</R01><R02>0</R02><R10>0</R10><R11>1</R11><R12>0</R12><R20>0</R20><R21>0</R21><R22>1</R22></CoordinateFrame>
        <Vector3 name="size"><X>512</X><Y>20</Y><Z>512</Z></Vector3>
        <BrickColor name="BrickColor">194</BrickColor>
        <bool name="Anchored">true</bool>
        <token name="Material">256</token>
        <Color3uint8 name="Color3uint8">4290822336</Color3uint8>
      </Properties>
    </Item>
  </Item>
</roblox>"#;

    #[test]
    fn parses_a_service_and_a_part() {
        let tree = parse(DOCUMENT.as_bytes()).unwrap();
        assert_eq!(tree.class_name, ROOT_CLASS);
        let workspace = tree.child("Workspace").unwrap();
        assert_eq!(workspace.class_name, "Workspace");
        let part = workspace.child("Baseplate").unwrap();
        assert_eq!(part.class_name, "Part");
        assert_eq!(part.size(), Some(Vector3::new(512.0, 20.0, 512.0)));
        assert_eq!(part.cframe().unwrap().position, Vector3::new(0.0, -10.0, 0.0));
        assert_eq!(part.brick_color(), Some(BrickColor::new(194)));
        assert!(part.anchored());
        assert_eq!(part.material(), Some("256"));
    }

    #[test]
    fn color3uint8_is_unpacked_from_a_packed_integer() {
        // 4290822336 == 0xFFC0C0C0: an opaque light grey, the way Studio stores colours.
        let part_color = parse_color3_uint8(&XmlNode {
            text: "4290822336".to_string(),
            ..XmlNode::default()
        });
        let (r, g, b) = part_color.to_rgb_u8();
        assert_eq!((r, g, b), (0xC0, 0xC0, 0xC0));
    }

    #[test]
    fn round_trips_through_xml() {
        let tree = parse(DOCUMENT.as_bytes()).unwrap();
        let written = write(&tree);
        let reparsed = parse(written.as_bytes()).unwrap();
        assert_eq!(tree, reparsed);
    }

    #[test]
    fn empty_place_gets_a_workspace() {
        let tree = parse(b"<roblox version=\"4\"></roblox>").unwrap();
        assert!(tree.child("Workspace").is_some());
    }

    #[test]
    fn rejects_foreign_documents() {
        assert!(parse(b"<html></html>").is_err());
    }
}
