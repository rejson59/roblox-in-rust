//! A tiny, lenient XML parser, enough for `.rbxlx`/`.rbxmx` files.
//!
//! Place files are machine-written XML: elements, attributes, text, comments, CDATA and the
//! five predefined entities. That is exactly what this parser handles — no DTDs, no
//! namespaces, no schema validation, no streaming. The whole document becomes a tree of
//! [`XmlNode`]s, which [`crate::place_xml`] then turns into instances.

use rustblox_core::{Error, Result};

/// One element of a parsed XML document.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct XmlNode {
    /// The element name, e.g. `"Item"`.
    pub name: String,
    /// Attributes in document order.
    pub attributes: Vec<(String, String)>,
    /// Direct text content, with entities decoded and CDATA appended.
    pub text: String,
    /// Child elements, in document order.
    pub children: Vec<XmlNode>,
}

impl XmlNode {
    /// The value of an attribute.
    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// The first child element with this name.
    pub fn child(&self, name: &str) -> Option<&XmlNode> {
        self.children.iter().find(|child| child.name == name)
    }

    /// All child elements with this name.
    pub fn children_named(&self, name: &str) -> Vec<&XmlNode> {
        self.children.iter().filter(|child| child.name == name).collect()
    }

    /// The text of the first child element with this name.
    pub fn child_text(&self, name: &str) -> Option<&str> {
        self.child(name).map(|child| child.text_trimmed())
    }

    /// The text of this element without surrounding whitespace.
    pub fn text_trimmed(&self) -> &str {
        self.text.trim()
    }
}

/// Parses a complete XML document and returns its root element.
pub fn parse(source: &str) -> Result<XmlNode> {
    parse_bytes(source.as_bytes())
}

/// Parses a complete XML document from raw bytes.
pub fn parse_bytes(source: &[u8]) -> Result<XmlNode> {
    let mut reader = Reader::new(source);
    parse_document(&mut reader)
}

struct Reader<'a> {
    data: &'a [u8],
    position: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Reader { data, position: 0 }
    }

    fn eof(&self) -> bool {
        self.position >= self.data.len()
    }

    fn peek(&self) -> Option<u8> {
        self.data.get(self.position).copied()
    }

    fn bump(&mut self) -> Option<u8> {
        let byte = self.peek();
        if byte.is_some() {
            self.position += 1;
        }
        byte
    }

    fn starts_with(&self, needle: &[u8]) -> bool {
        self.data[self.position.min(self.data.len())..].starts_with(needle)
    }

    fn skip(&mut self, count: usize) {
        self.position = (self.position + count).min(self.data.len());
    }

    fn skip_whitespace(&mut self) {
        while let Some(byte) = self.peek() {
            if byte.is_ascii_whitespace() {
                self.position += 1;
            } else {
                break;
            }
        }
    }

    fn read_while(&mut self, keep: fn(u8) -> bool) -> &'a [u8] {
        let start = self.position;
        while let Some(byte) = self.peek() {
            if keep(byte) {
                self.position += 1;
            } else {
                break;
            }
        }
        &self.data[start..self.position]
    }

    fn expect(&mut self, byte: u8) -> Result<()> {
        match self.bump() {
            Some(found) if found == byte => Ok(()),
            Some(found) => Err(Error::new(format!(
                "expected '{}', found '{}' at byte {}",
                byte as char, found as char, self.position - 1
            ))),
            None => Err(Error::new(format!(
                "expected '{}', found end of file",
                byte as char
            ))),
        }
    }

    fn slice(&self, start: usize, end: usize) -> String {
        let end = end.min(self.data.len());
        String::from_utf8_lossy(&self.data[start.min(end)..end]).into_owned()
    }
}

fn is_name_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b':' || byte == b'-' || byte == b'.'
}

fn parse_document(reader: &mut Reader<'_>) -> Result<XmlNode> {
    loop {
        reader.skip_whitespace();
        if reader.eof() {
            return Err(Error::new("XML document contains no root element"));
        }
        if reader.starts_with(b"<?") {
            skip_until(reader, b"?>")?;
        } else if reader.starts_with(b"<!--") {
            skip_until(reader, b"-->")?;
        } else if reader.starts_with(b"<!") {
            skip_until(reader, b">")?;
        } else if reader.peek() == Some(b'<') {
            return parse_element(reader);
        } else {
            return Err(Error::new("unexpected text before the root element"));
        }
    }
}

fn skip_until(reader: &mut Reader<'_>, terminator: &[u8]) -> Result<()> {
    while !reader.eof() {
        if reader.starts_with(terminator) {
            reader.skip(terminator.len());
            return Ok(());
        }
        reader.bump();
    }
    Err(Error::new(format!(
        "unterminated markup, expected {:?}",
        String::from_utf8_lossy(terminator)
    )))
}

fn parse_element(reader: &mut Reader<'_>) -> Result<XmlNode> {
    reader.expect(b'<')?;
    let name = String::from_utf8_lossy(reader.read_while(is_name_byte)).into_owned();
    if name.is_empty() {
        return Err(Error::new("element without a name"));
    }

    let mut attributes: Vec<(String, String)> = Vec::new();
    let self_closing;
    loop {
        reader.skip_whitespace();
        match reader.peek() {
            None => return Err(Error::new(format!("unterminated start tag <{}>", name))),
            Some(b'/') => {
                reader.bump();
                reader.expect(b'>')?;
                self_closing = true;
                break;
            }
            Some(b'>') => {
                reader.bump();
                self_closing = false;
                break;
            }
            Some(_) => {
                let key = String::from_utf8_lossy(reader.read_while(is_name_byte)).into_owned();
                if key.is_empty() {
                    return Err(Error::new(format!("malformed attribute in <{}>", name)));
                }
                reader.skip_whitespace();
                reader.expect(b'=')?;
                reader.skip_whitespace();
                let value = parse_attribute_value(reader)?;
                attributes.push((key, value));
            }
        }
    }

    let mut node = XmlNode { name, attributes, text: String::new(), children: Vec::new() };
    if self_closing {
        return Ok(node);
    }

    let mut text = String::new();
    loop {
        if reader.eof() {
            return Err(Error::new(format!("unterminated element <{}>", node.name)));
        }
        if reader.starts_with(b"</") {
            reader.skip(2);
            let closing = String::from_utf8_lossy(reader.read_while(is_name_byte)).into_owned();
            reader.skip_whitespace();
            reader.expect(b'>')?;
            if closing != node.name {
                return Err(Error::new(format!(
                    "mismatched closing tag </{}> for <{}>",
                    closing, node.name
                )));
            }
            node.text = text;
            return Ok(node);
        }
        if reader.starts_with(b"<!--") {
            skip_until(reader, b"-->")?;
        } else if reader.starts_with(b"<![CDATA[") {
            reader.skip(9);
            let start = reader.position;
            while !reader.starts_with(b"]]>") {
                if reader.eof() {
                    return Err(Error::new("unterminated CDATA section"));
                }
                reader.bump();
            }
            let cdata = reader.slice(start, reader.position);
            text.push_str(&cdata);
            reader.skip(3);
        } else if reader.starts_with(b"<?") {
            skip_until(reader, b"?>")?;
        } else if reader.peek() == Some(b'<') {
            let child = parse_element(reader)?;
            node.children.push(child);
        } else {
            let start = reader.position;
            while let Some(byte) = reader.peek() {
                if byte == b'<' {
                    break;
                }
                reader.bump();
            }
            let chunk = reader.slice(start, reader.position);
            text.push_str(&decode_entities(&chunk));
        }
    }
}

fn parse_attribute_value(reader: &mut Reader<'_>) -> Result<String> {
    let quote = match reader.peek() {
        Some(b'"') | Some(b'\'') => reader.bump().unwrap(),
        _ => return Err(Error::new("attribute value is not quoted")),
    };
    let start = reader.position;
    while let Some(byte) = reader.peek() {
        if byte == quote {
            let value = reader.slice(start, reader.position);
            reader.bump();
            return Ok(decode_entities(&value));
        }
        reader.bump();
    }
    Err(Error::new("unterminated attribute value"))
}

/// Decodes the five predefined entities plus numeric character references.
pub fn decode_entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    let mut decoded = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(index) = rest.find('&') {
        decoded.push_str(&rest[..index]);
        let tail = &rest[index..];
        let end = match tail.find(';') {
            Some(end) if end <= 12 => end,
            _ => {
                decoded.push('&');
                rest = &tail[1..];
                continue;
            }
        };
        let entity = &tail[1..end];
        let replacement = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => {
                if let Some(number) = entity.strip_prefix('#') {
                    let code = if let Some(hex) = number.strip_prefix('x').or(number.strip_prefix('X')) {
                        u32::from_str_radix(hex, 16).ok()
                    } else {
                        number.parse::<u32>().ok()
                    };
                    code.and_then(char::from_u32)
                } else {
                    None
                }
            }
        };
        match replacement {
            Some(character) => {
                decoded.push(character);
                rest = &tail[end + 1..];
            }
            None => {
                decoded.push('&');
                rest = &tail[1..];
            }
        }
    }
    decoded.push_str(rest);
    decoded
}

/// Escapes text for use inside an element or a double-quoted attribute value.
pub fn escape_entities(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            _ => escaped.push(character),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nested_elements_and_attributes() {
        let document = r#"<?xml version="1.0"?>
<!-- a comment -->
<roblox version="4">
  <Item class="Part" referent="RBX1">
    <Properties>
      <string name="Name">Block &amp; Co</string>
      <bool name="Anchored">true</bool>
    </Properties>
    <Item class="Part" referent="RBX2"/>
  </Item>
</roblox>"#;
        let root = parse(document).unwrap();
        assert_eq!(root.name, "roblox");
        assert_eq!(root.attribute("version"), Some("4"));
        let item = root.child("Item").unwrap();
        assert_eq!(item.attribute("class"), Some("Part"));
        let properties = item.child("Properties").unwrap();
        assert_eq!(properties.child_text("string"), Some("Block & Co"));
        assert_eq!(properties.child("bool").unwrap().text_trimmed(), "true");
        assert_eq!(item.children_named("Item").len(), 1);
    }

    #[test]
    fn handles_cdata_and_numeric_entities() {
        let root = parse(r#"<a><b><![CDATA[x<y]]></b><c>&#65;&#x42;</c></a>"#).unwrap();
        assert_eq!(root.child("b").unwrap().text, "x<y");
        assert_eq!(root.child("c").unwrap().text, "AB");
    }

    #[test]
    fn rejects_mismatched_tags() {
        let error = parse("<a><b></a>").unwrap_err();
        assert!(error.to_string().contains("mismatched"), "got {}", error);
    }

    #[test]
    fn rejects_unterminated_elements() {
        assert!(parse("<a><b></b>").is_err());
    }

    #[test]
    fn entity_round_trip() {
        let text = "a & b < c > d \" e ' f";
        assert_eq!(decode_entities(&escape_entities(text)), text);
    }

    #[test]
    fn lone_ampersand_survives() {
        assert_eq!(decode_entities("Tom & Jerry"), "Tom & Jerry");
    }
}
