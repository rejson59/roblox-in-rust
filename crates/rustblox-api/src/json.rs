//! A small JSON reader, enough for Roblox's HTTP APIs.
//!
//! Roblox answers with ordinary JSON: objects, arrays, strings, numbers, booleans and null.
//! This module parses that into a [`Json`] tree and gives it typed accessors, so the API
//! models can be filled without a serialisation framework. Writing JSON is limited to
//! [`Json::escape`] and [`Json::from_pairs`], which is all the request bodies need.

use rustblox_core::{Error, Result};

/// A parsed JSON value.
#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    /// `null`
    Null,
    /// `true` / `false`
    Bool(bool),
    /// Any number (JSON does not distinguish integers from floats).
    Number(f64),
    /// A string.
    String(String),
    /// An array.
    Array(Vec<Json>),
    /// An object, keeping key order.
    Object(Vec<(String, Json)>),
}

impl Json {
    /// Looks a key up in an object.
    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Object(fields) => fields
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value),
            _ => None,
        }
    }

    /// Looks a key up, returning the string when the value is a string.
    pub fn string_at(&self, key: &str) -> Option<&str> {
        self.get(key).and_then(Json::as_str)
    }

    /// Looks a key up, returning the integer when the value is a whole number.
    pub fn i64_at(&self, key: &str) -> Option<i64> {
        self.get(key).and_then(Json::as_i64)
    }

    /// Looks a key up, returning the number when the value is numeric.
    pub fn f64_at(&self, key: &str) -> Option<f64> {
        self.get(key).and_then(Json::as_f64)
    }

    /// Looks a key up, returning the boolean when the value is a boolean.
    pub fn bool_at(&self, key: &str) -> Option<bool> {
        self.get(key).and_then(Json::as_bool)
    }

    /// The element at `index` of an array.
    pub fn at(&self, index: usize) -> Option<&Json> {
        match self {
            Json::Array(items) => items.get(index),
            _ => None,
        }
    }

    /// The elements of an array.
    pub fn as_array(&self) -> Option<&Vec<Json>> {
        match self {
            Json::Array(items) => Some(items),
            _ => None,
        }
    }

    /// The value as a string.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Json::String(text) => Some(text),
            _ => None,
        }
    }

    /// The value as a number.
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Json::Number(value) => Some(*value),
            _ => None,
        }
    }

    /// The value as an integer, truncating fractions like JavaScript does.
    pub fn as_i64(&self) -> Option<i64> {
        self.as_f64().map(|value| value as i64)
    }

    /// The value as a boolean.
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Json::Bool(value) => Some(*value),
            _ => None,
        }
    }

    /// Whether the value is `null`.
    pub fn is_null(&self) -> bool {
        matches!(self, Json::Null)
    }

    /// Builds an object out of key/value pairs.
    pub fn from_pairs(pairs: Vec<(&str, Json)>) -> Json {
        Json::Object(
            pairs
                .into_iter()
                .map(|(key, value)| (key.to_string(), value))
                .collect(),
        )
    }

    /// Serialises the value back to compact JSON.
    pub fn render(&self) -> String {
        match self {
            Json::Null => "null".to_string(),
            Json::Bool(value) => value.to_string(),
            Json::Number(value) => {
                if value.fract() == 0.0 && value.abs() < 1e15 {
                    format!("{}", *value as i64)
                } else {
                    format!("{}", value)
                }
            }
            Json::String(text) => format!("\"{}\"", Json::escape(text)),
            Json::Array(items) => {
                let rendered: Vec<String> = items.iter().map(Json::render).collect();
                format!("[{}]", rendered.join(","))
            }
            Json::Object(fields) => {
                let rendered: Vec<String> = fields
                    .iter()
                    .map(|(key, value)| format!("\"{}\":{}", Json::escape(key), value.render()))
                    .collect();
                format!("{{{}}}", rendered.join(","))
            }
        }
    }

    /// Escapes a string for use inside JSON quotes.
    pub fn escape(text: &str) -> String {
        let mut escaped = String::with_capacity(text.len());
        for character in text.chars() {
            match character {
                '"' => escaped.push_str("\\\""),
                '\\' => escaped.push_str("\\\\"),
                '\n' => escaped.push_str("\\n"),
                '\r' => escaped.push_str("\\r"),
                '\t' => escaped.push_str("\\t"),
                control if (control as u32) < 0x20 => {
                    escaped.push_str(&format!("\\u{:04x}", control as u32));
                }
                other => escaped.push(other),
            }
        }
        escaped
    }
}

/// Parses a JSON document.
pub fn parse(text: &str) -> Result<Json> {
    let mut parser = Parser { characters: text.chars().collect(), position: 0 };
    parser.skip_whitespace();
    let value = parser.parse_value()?;
    parser.skip_whitespace();
    if parser.position != parser.characters.len() {
        return Err(parser.error("trailing characters after the JSON value"));
    }
    Ok(value)
}

/// Parses a JSON document from bytes (invalid UTF-8 is rejected).
pub fn parse_bytes(bytes: &[u8]) -> Result<Json> {
    let text = std::str::from_utf8(bytes).map_err(|error| Error::new(error.to_string()))?;
    parse(text)
}

struct Parser {
    characters: Vec<char>,
    position: usize,
}

impl Parser {
    fn error(&self, message: &str) -> Error {
        Error::new(format!("json at character {}: {}", self.position, message))
    }

    fn peek(&self) -> Option<char> {
        self.characters.get(self.position).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let character = self.peek();
        if character.is_some() {
            self.position += 1;
        }
        character
    }

    fn skip_whitespace(&mut self) {
        while let Some(character) = self.peek() {
            if character.is_whitespace() {
                self.position += 1;
            } else {
                break;
            }
        }
    }

    fn expect(&mut self, expected: char) -> Result<()> {
        match self.bump() {
            Some(found) if found == expected => Ok(()),
            Some(found) => Err(self.error(&format!("expected '{}', found '{}'", expected, found))),
            None => Err(self.error(&format!("expected '{}', found end of input", expected))),
        }
    }

    fn parse_value(&mut self) -> Result<Json> {
        match self.peek() {
            None => Err(self.error("unexpected end of input")),
            Some('{') => self.parse_object(),
            Some('[') => self.parse_array(),
            Some('"') => Ok(Json::String(self.parse_string()?)),
            Some('t') => {
                self.parse_literal("true")?;
                Ok(Json::Bool(true))
            }
            Some('f') => {
                self.parse_literal("false")?;
                Ok(Json::Bool(false))
            }
            Some('n') => {
                self.parse_literal("null")?;
                Ok(Json::Null)
            }
            Some(_) => self.parse_number(),
        }
    }

    fn parse_literal(&mut self, literal: &str) -> Result<()> {
        for expected in literal.chars() {
            match self.bump() {
                Some(found) if found == expected => {}
                _ => return Err(self.error(&format!("expected {:?}", literal))),
            }
        }
        Ok(())
    }

    fn parse_object(&mut self) -> Result<Json> {
        self.expect('{')?;
        let mut fields: Vec<(String, Json)> = Vec::new();
        self.skip_whitespace();
        if self.peek() == Some('}') {
            self.bump();
            return Ok(Json::Object(fields));
        }
        loop {
            self.skip_whitespace();
            let key = self.parse_string()?;
            self.skip_whitespace();
            self.expect(':')?;
            self.skip_whitespace();
            let value = self.parse_value()?;
            fields.push((key, value));
            self.skip_whitespace();
            match self.bump() {
                Some(',') => continue,
                Some('}') => break,
                Some(found) => return Err(self.error(&format!("expected ',' or '}}', found '{}'", found))),
                None => return Err(self.error("unterminated object")),
            }
        }
        Ok(Json::Object(fields))
    }

    fn parse_array(&mut self) -> Result<Json> {
        self.expect('[')?;
        let mut items = Vec::new();
        self.skip_whitespace();
        if self.peek() == Some(']') {
            self.bump();
            return Ok(Json::Array(items));
        }
        loop {
            self.skip_whitespace();
            items.push(self.parse_value()?);
            self.skip_whitespace();
            match self.bump() {
                Some(',') => continue,
                Some(']') => break,
                Some(found) => return Err(self.error(&format!("expected ',' or ']', found '{}'", found))),
                None => return Err(self.error("unterminated array")),
            }
        }
        Ok(Json::Array(items))
    }

    fn parse_string(&mut self) -> Result<String> {
        self.expect('"')?;
        let mut text = String::new();
        loop {
            match self.bump() {
                None => return Err(self.error("unterminated string")),
                Some('"') => return Ok(text),
                Some('\\') => match self.bump() {
                    Some('"') => text.push('"'),
                    Some('\\') => text.push('\\'),
                    Some('/') => text.push('/'),
                    Some('b') => text.push('\u{0008}'),
                    Some('f') => text.push('\u{000C}'),
                    Some('n') => text.push('\n'),
                    Some('r') => text.push('\r'),
                    Some('t') => text.push('\t'),
                    Some('u') => {
                        let first = self.parse_hex4()?;
                        let character = if (0xD800..0xDC00).contains(&first) {
                            // A UTF-16 surrogate pair: expect the low half next.
                            self.expect('\\')?;
                            self.expect('u')?;
                            let second = self.parse_hex4()?;
                            let combined = 0x10000
                                + ((first - 0xD800) << 10)
                                + (second.wrapping_sub(0xDC00) & 0x3FF);
                            char::from_u32(combined).unwrap_or('\u{FFFD}')
                        } else {
                            char::from_u32(first).unwrap_or('\u{FFFD}')
                        };
                        text.push(character);
                    }
                    Some(other) => return Err(self.error(&format!("bad escape '\\{}'", other))),
                    None => return Err(self.error("unterminated escape")),
                },
                Some(character) => text.push(character),
            }
        }
    }

    fn parse_hex4(&mut self) -> Result<u32> {
        let mut value = 0_u32;
        for _ in 0..4 {
            let digit = match self.bump() {
                Some(character) => character
                    .to_digit(16)
                    .ok_or_else(|| self.error("expected a hex digit"))?,
                None => return Err(self.error("unterminated \\u escape")),
            };
            value = value * 16 + digit;
        }
        Ok(value)
    }

    fn parse_number(&mut self) -> Result<Json> {
        let start = self.position;
        while let Some(character) = self.peek() {
            let keep = character.is_ascii_digit()
                || character == '-'
                || character == '+'
                || character == '.'
                || character == 'e'
                || character == 'E';
            if keep {
                self.position += 1;
            } else {
                break;
            }
        }
        let text: String = self.characters[start..self.position].iter().collect();
        if text.is_empty() {
            return Err(self.error("expected a value"));
        }
        text.parse::<f64>()
            .map(Json::Number)
            .map_err(|error| self.error(&format!("bad number {:?}: {}", text, error)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_roblox_user_response() {
        let document = r#"{
            "id": 156,
            "name": "Roblox",
            "displayName": "Roblox",
            "description": "The official Roblox account.",
            "created": "2006-02-27T21:06:40.3Z",
            "isBanned": false,
            "hasVerifiedBadge": true
        }"#;
        let json = parse(document).unwrap();
        assert_eq!(json.i64_at("id"), Some(156));
        assert_eq!(json.string_at("name"), Some("Roblox"));
        assert_eq!(json.bool_at("hasVerifiedBadge"), Some(true));
        assert_eq!(json.string_at("missing"), None);
    }

    #[test]
    fn parses_arrays_of_objects() {
        let document = r#"[{"universeId": 1, "name": "A"}, {"universeId": 2, "name": "B"}]"#;
        let json = parse(document).unwrap();
        let items = json.as_array().unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[1].string_at("name"), Some("B"));
        assert_eq!(items[0].i64_at("universeId"), Some(1));
    }

    #[test]
    fn handles_escapes_and_unicode() {
        let json = parse(r#"{"text": "line\nbreak \u0041 \ud83d\ude00 \"quoted\""}"#).unwrap();
        assert_eq!(json.string_at("text"), Some("line\nbreak A 😀 \"quoted\""));
    }

    #[test]
    fn handles_numbers() {
        let json = parse(r#"[0, -1.5, 1e3, 2500000000]"#).unwrap();
        let items = json.as_array().unwrap();
        assert_eq!(items[0].as_i64(), Some(0));
        assert_eq!(items[1].as_f64(), Some(-1.5));
        assert_eq!(items[2].as_i64(), Some(1000));
        assert_eq!(items[3].as_i64(), Some(2_500_000_000));
    }

    #[test]
    fn rejects_broken_documents() {
        assert!(parse("{").is_err());
        assert!(parse("{\"a\": }").is_err());
        assert!(parse("[1, 2").is_err());
        assert!(parse("2 3").is_err());
        assert!(parse("").is_err());
    }

    #[test]
    fn renders_and_reparses() {
        let json = Json::from_pairs(vec![
            ("universeId", Json::Number(42.0)),
            ("name", Json::String("My \"place\"".to_string())),
            ("private", Json::Bool(true)),
        ]);
        let rendered = json.render();
        assert_eq!(rendered, r#"{"universeId":42,"name":"My \"place\"","private":true}"#);
        assert_eq!(parse(&rendered).unwrap(), json);
    }
}
