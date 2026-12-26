//! Command line parsing, hand-rolled so the CLI stays dependency-free.
//!
//! Two syntaxes are supported: `--name value` and `--name=value`. A short list of names is
//! declared as switches (no value), so `rustblox render place.rbxlx --no-shading --out a.png`
//! works without surprises.

use rustblox_core::{Error, Result};
use std::collections::BTreeMap;

/// The parsed command line.
#[derive(Clone, Debug, Default)]
pub struct Args {
    positional: Vec<String>,
    values: BTreeMap<String, String>,
    switches: Vec<String>,
}

impl Args {
    /// Parses `arguments` (without the program name). `switch_names` lists the flags that take
    /// no value; everything else starting with `--` consumes the next argument.
    pub fn parse(arguments: &[String], switch_names: &[&str]) -> Result<Args> {
        let mut args = Args::default();
        let mut index = 0;
        while index < arguments.len() {
            let argument = &arguments[index];
            if let Some(rest) = argument.strip_prefix("--") {
                if rest.is_empty() {
                    return Err(Error::new("empty flag '--'"));
                }
                if let Some((name, value)) = rest.split_once('=') {
                    args.values.insert(name.to_string(), value.to_string());
                    index += 1;
                    continue;
                }
                if switch_names.contains(&rest) {
                    args.switches.push(rest.to_string());
                    index += 1;
                    continue;
                }
                let value = arguments
                    .get(index + 1)
                    .ok_or_else(|| Error::new(format!("flag --{} needs a value", rest)))?;
                if value.starts_with("--") {
                    return Err(Error::new(format!("flag --{} needs a value", rest)));
                }
                args.values.insert(rest.to_string(), value.clone());
                index += 2;
                continue;
            }
            args.positional.push(argument.clone());
            index += 1;
        }
        Ok(args)
    }

    /// The positional arguments, in order.
    pub fn positional(&self) -> &[String] {
        &self.positional
    }

    /// The positional argument at `index`.
    pub fn at(&self, index: usize) -> Option<&str> {
        self.positional.get(index).map(|text| text.as_str())
    }

    /// The positional argument at `index`, or an error naming what was expected.
    pub fn require_at(&self, index: usize, what: &str) -> Result<&str> {
        self.at(index)
            .ok_or_else(|| Error::new(format!("missing {} on the command line", what)))
    }

    /// Whether a switch was given.
    pub fn has(&self, name: &str) -> bool {
        self.switches.iter().any(|switch| switch == name)
    }

    /// The value of a flag, if it was given.
    pub fn flag(&self, name: &str) -> Option<&str> {
        self.values.get(name).map(|text| text.as_str())
    }

    /// The value of a flag or a fallback.
    pub fn flag_or(&self, name: &str, fallback: &str) -> String {
        match self.flag(name) {
            Some(value) => value.to_string(),
            None => fallback.to_string(),
        }
    }

    /// The value of a flag, or an error if it is missing.
    pub fn require(&self, name: &str) -> Result<&str> {
        self.flag(name)
            .ok_or_else(|| Error::new(format!("missing required flag --{}", name)))
    }

    /// A numeric flag parsed as `f32`.
    pub fn number(&self, name: &str) -> Result<Option<f32>> {
        match self.flag(name) {
            Some(text) => text
                .parse::<f32>()
                .map(Some)
                .map_err(|_| Error::new(format!("--{} expects a number, got {:?}", name, text))),
            None => Ok(None),
        }
    }

    /// A numeric flag parsed as `u32`.
    pub fn integer(&self, name: &str) -> Result<Option<u32>> {
        match self.flag(name) {
            Some(text) => text
                .parse::<u32>()
                .map(Some)
                .map_err(|_| Error::new(format!("--{} expects a whole number, got {:?}", name, text))),
            None => Ok(None),
        }
    }

    /// An id flag parsed as `u64`.
    pub fn id(&self, name: &str) -> Result<Option<u64>> {
        match self.flag(name) {
            Some(text) => text
                .trim()
                .parse::<u64>()
                .map(Some)
                .map_err(|_| Error::new(format!("--{} expects an id, got {:?}", name, text))),
            None => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(arguments: &[&str]) -> Args {
        let owned: Vec<String> = arguments.iter().map(|text| text.to_string()).collect();
        Args::parse(&owned, &["no-shading", "help"]).unwrap()
    }

    #[test]
    fn reads_positionals_flags_and_switches() {
        let args = parse(&["render", "place.rbxlx", "--out", "shot.png", "--no-shading"]);
        assert_eq!(args.at(0), Some("render"));
        assert_eq!(args.at(1), Some("place.rbxlx"));
        assert_eq!(args.flag("out"), Some("shot.png"));
        assert!(args.has("no-shading"));
        assert!(!args.has("help"));
    }

    #[test]
    fn supports_equals_syntax() {
        let args = parse(&["render", "--width=1920", "--height=1080"]);
        assert_eq!(args.integer("width").unwrap(), Some(1920));
        assert_eq!(args.integer("height").unwrap(), Some(1080));
        assert_eq!(args.integer("fov").unwrap(), None);
    }

    #[test]
    fn rejects_a_flag_without_a_value() {
        let owned = vec!["--out".to_string()];
        assert!(Args::parse(&owned, &[]).is_err());
        let owned = vec!["--out".to_string(), "--width".to_string()];
        assert!(Args::parse(&owned, &[]).is_err());
    }

    #[test]
    fn parses_numbers_and_ids() {
        let args = parse(&["--yaw", "45.5", "--universe", "1818"]);
        assert_eq!(args.number("yaw").unwrap(), Some(45.5));
        assert_eq!(args.id("universe").unwrap(), Some(1818));
        let bad = parse(&["--yaw", "up"]);
        assert!(bad.number("yaw").is_err());
    }

    #[test]
    fn require_reports_the_missing_flag() {
        let args = parse(&["render"]);
        let error = args.require("out").unwrap_err();
        assert!(error.to_string().contains("--out"));
        assert!(args.require_at(5, "a place file").is_err());
    }
}
