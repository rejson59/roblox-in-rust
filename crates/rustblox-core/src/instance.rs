//! [`Instance`]: one node of the place tree (`Workspace`, `Part`, `Script`, ...).
//!
//! Roblox's data model is a tree of instances, each with a class name, a `Name` and a bag of
//! class-specific properties. RustBlox keeps exactly that and nothing more: no behaviour, no
//! scripting, no replication. Parsers (`.rbxlx`, `.rbxl`) produce an `Instance` tree, the
//! renderer consumes one, and the CLI prints one.
//!
//! Properties are stored by their *serialised* names, which are not always the Luau names:
//! a `Part`'s size is `size` (lower case) and its colour is usually `Color3uint8`. The
//! accessors in this file hide that, so callers use [`Instance::size`], [`Instance::color`]
//! and friends instead of guessing.

use crate::cframe::CFrame;
use crate::color::{BrickColor, Color3};
use crate::part_type::PartType;
use crate::value::Value;
use crate::vector::Vector3;
use std::collections::BTreeMap;

/// Class names that behave like `BasePart` and therefore carry a `CFrame`, a `size` and a
/// colour the renderer can use.
pub const BASE_PART_CLASSES: &[&str] = &[
    "Part",
    "WedgePart",
    "CornerWedgePart",
    "TrussPart",
    "MeshPart",
    "SpawnLocation",
    "Seat",
    "VehicleSeat",
    "UnionOperation",
    "NegateOperation",
];

/// One instance in the place tree.
#[derive(Clone, Debug, PartialEq)]
pub struct Instance {
    /// The class name, e.g. `"Part"`.
    pub class_name: String,
    /// The `Name` property, kept separately because everything looks it up.
    pub name: String,
    /// Every other property, keyed by its serialised name.
    pub properties: BTreeMap<String, Value>,
    /// Child instances, in file order.
    pub children: Vec<Instance>,
}

impl Instance {
    /// Creates an instance with no properties and no children.
    pub fn new(class_name: impl Into<String>, name: impl Into<String>) -> Self {
        Instance {
            class_name: class_name.into(),
            name: name.into(),
            properties: BTreeMap::new(),
            children: Vec::new(),
        }
    }

    /// Creates an instance named after its class, `Instance.new("Part")` style.
    pub fn with_class(class_name: impl Into<String>) -> Self {
        let class_name = class_name.into();
        Instance { name: class_name.clone(), class_name, properties: BTreeMap::new(), children: Vec::new() }
    }

    /// Sets a property, returning the previous value.
    pub fn set(&mut self, key: &str, value: impl Into<Value>) -> Option<Value> {
        self.properties.insert(key.to_string(), value.into())
    }

    /// Sets a property and returns `self`, for chained building.
    pub fn with_property(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.set(key, value);
        self
    }

    /// Looks a property up by its serialised name.
    pub fn property(&self, key: &str) -> Option<&Value> {
        self.properties.get(key)
    }

    /// Looks a property up under several possible serialised names, first match wins.
    pub fn property_any(&self, keys: &[&str]) -> Option<&Value> {
        for key in keys {
            if let Some(value) = self.properties.get(*key) {
                return Some(value);
            }
        }
        None
    }

    /// Removes a property, returning it when present.
    pub fn take(&mut self, key: &str) -> Option<Value> {
        self.properties.remove(key)
    }

    /// Appends a child and returns `self`, for chained building.
    pub fn with_child(mut self, child: Instance) -> Self {
        self.children.push(child);
        self
    }

    /// Appends a child.
    pub fn add_child(&mut self, child: Instance) {
        self.children.push(child);
    }

    /// The first direct child with this name.
    pub fn child(&self, name: &str) -> Option<&Instance> {
        self.children.iter().find(|child| child.name == name)
    }

    /// The first direct child with this name, mutably.
    pub fn child_mut(&mut self, name: &str) -> Option<&mut Instance> {
        self.children.iter_mut().find(|child| child.name == name)
    }

    /// All direct children with this name.
    pub fn children_named(&self, name: &str) -> Vec<&Instance> {
        self.children.iter().filter(|child| child.name == name).collect()
    }

    /// All direct children of this class.
    pub fn children_of_class(&self, class_name: &str) -> Vec<&Instance> {
        self.children.iter().filter(|child| child.class_name == class_name).collect()
    }

    /// The first instance anywhere in the tree (including `self`) of this class.
    pub fn find_first(&self, class_name: &str) -> Option<&Instance> {
        if self.class_name == class_name {
            return Some(self);
        }
        self.children.iter().find_map(|child| child.find_first(class_name))
    }

    /// Every instance anywhere in the tree (including `self`) of this class.
    pub fn find_all(&self, class_name: &str) -> Vec<&Instance> {
        let mut found = Vec::new();
        self.collect_of_class(class_name, &mut found);
        found
    }

    fn collect_of_class<'a>(&'a self, class_name: &str, out: &mut Vec<&'a Instance>) {
        if self.class_name == class_name {
            out.push(self);
        }
        for child in &self.children {
            child.collect_of_class(class_name, out);
        }
    }

    /// Every instance in the tree except `self`, depth first, parents before children.
    pub fn descendants(&self) -> Vec<&Instance> {
        let mut out = Vec::new();
        for child in &self.children {
            child.collect_descendants(&mut out);
        }
        out
    }

    fn collect_descendants<'a>(&'a self, out: &mut Vec<&'a Instance>) {
        out.push(self);
        for child in &self.children {
            child.collect_descendants(out);
        }
    }

    /// Calls `visitor` for every instance in the tree, with its depth (`self` = 0).
    pub fn walk(&self, visitor: &mut dyn FnMut(&Instance, usize)) {
        self.walk_at(visitor, 0);
    }

    fn walk_at(&self, visitor: &mut dyn FnMut(&Instance, usize), depth: usize) {
        visitor(self, depth);
        for child in &self.children {
            child.walk_at(visitor, depth + 1);
        }
    }

    /// How many instances the tree holds, including `self`.
    pub fn count(&self) -> usize {
        1 + self.children.iter().map(|child| child.count()).sum::<usize>()
    }

    /// The deepest nesting level in the tree (a leaf has depth 0).
    pub fn depth(&self) -> usize {
        self.children.iter().map(|child| child.depth() + 1).max().unwrap_or(0)
    }

    /// A `/`-separated path, e.g. `Workspace/Baseplate`.
    pub fn path(parent_path: &str, instance: &Instance) -> String {
        format!("{}/{}", parent_path, instance.name)
    }

    /// `IsA` for the classes RustBlox knows something about.
    pub fn is_a(&self, class_name: &str) -> bool {
        if self.class_name == class_name {
            return true;
        }
        match class_name {
            "BasePart" => self.is_base_part(),
            "PVInstance" => self.is_base_part() || self.class_name == "Model",
            "Instance" => true,
            _ => false,
        }
    }

    /// Whether this instance renders as a solid box/wedge.
    pub fn is_base_part(&self) -> bool {
        BASE_PART_CLASSES.iter().any(|class| *class == self.class_name)
    }

    /// The world `CFrame` of a part, when it has one.
    pub fn cframe(&self) -> Option<CFrame> {
        self.property_any(&["CFrame", "cframe"]).and_then(Value::as_cframe)
    }

    /// The size of a part, when it has one.
    pub fn size(&self) -> Option<Vector3> {
        self.property_any(&["size", "Size"]).and_then(Value::as_vector3)
    }

    /// The shape of a part.
    ///
    /// `WedgePart` and `CornerWedgePart` imply their shape even when `shape` is missing, which
    /// is how Studio itself behaves; everything else falls back to [`PartType::Block`].
    pub fn part_type(&self) -> PartType {
        if self.class_name == "WedgePart" {
            return PartType::Wedge;
        }
        if self.class_name == "CornerWedgePart" {
            return PartType::CornerWedge;
        }
        self.property_any(&["shape", "Shape"])
            .and_then(PartType::from_value_of)
            .unwrap_or_default()
    }

    /// The colour of a part: `Color`/`Color3uint8` if present, otherwise its `BrickColor`.
    pub fn color(&self) -> Option<Color3> {
        let direct = self
            .property_any(&["Color3uint8", "Color", "Color3"])
            .and_then(Value::as_color3);
        if direct.is_some() {
            return direct;
        }
        self.property_any(&["BrickColor"]).and_then(Value::as_color3)
    }

    /// The `BrickColor` of a part, when it carries one.
    pub fn brick_color(&self) -> Option<BrickColor> {
        match self.property("BrickColor") {
            Some(Value::BrickColor(value)) => Some(*value),
            Some(Value::Int(number)) if *number >= 0 && *number <= u16::MAX as i64 => {
                Some(BrickColor::new(*number as u16))
            }
            _ => None,
        }
    }

    /// `Transparency`, defaulting to 0 (fully opaque).
    pub fn transparency(&self) -> f32 {
        self.property_any(&["Transparency", "transparency"])
            .and_then(Value::as_f32)
            .unwrap_or(0.0)
            .clamp(0.0, 1.0)
    }

    /// `Material` as an enum name, e.g. `"Plastic"`.
    pub fn material(&self) -> Option<&str> {
        self.property_any(&["Material", "material"]).and_then(Value::as_str)
    }

    /// `Anchored`, defaulting to `false`.
    pub fn anchored(&self) -> bool {
        self.property_any(&["Anchored", "anchored"]).and_then(Value::as_bool).unwrap_or(false)
    }

    /// `ClassName` in Luau's `DisplayName` style: the class plus the name.
    pub fn label(&self) -> String {
        format!("{} \"{}\"", self.class_name, self.name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workspace() -> Instance {
        let baseplate = Instance::new("Part", "Baseplate")
            .with_property("size", Vector3::new(512.0, 20.0, 512.0))
            .with_property("CFrame", CFrame::from_xyz(0.0, -10.0, 0.0))
            .with_property("BrickColor", BrickColor::new(194));
        let spawn = Instance::new("SpawnLocation", "SpawnLocation")
            .with_property("size", Vector3::new(12.0, 1.0, 12.0))
            .with_property("Color3uint8", Color3::from_rgb(12, 200, 55));
        Instance::with_class("Workspace").with_child(baseplate).with_child(spawn)
    }

    #[test]
    fn counts_and_depths() {
        let tree = workspace();
        assert_eq!(tree.count(), 3);
        assert_eq!(tree.depth(), 1);
        assert_eq!(tree.descendants().len(), 2);
    }

    #[test]
    fn accessors_hide_serialised_names() {
        let tree = workspace();
        let baseplate = tree.child("Baseplate").unwrap();
        assert_eq!(baseplate.size(), Some(Vector3::new(512.0, 20.0, 512.0)));
        assert_eq!(baseplate.color(), Some(Color3::from_rgb(163, 162, 165)));
        assert!(baseplate.is_base_part());

        let spawn = tree.child("SpawnLocation").unwrap();
        assert_eq!(spawn.color(), Some(Color3::from_rgb(12, 200, 55)));
        assert_eq!(spawn.transparency(), 0.0);
    }

    #[test]
    fn search_and_is_a() {
        let tree = workspace();
        assert_eq!(tree.find_all("Part").len(), 1);
        assert!(tree.find_first("SpawnLocation").is_some());
        assert!(tree.find_first("Part").unwrap().is_a("BasePart"));
        assert!(tree.find_first("Workspace").unwrap().is_a("Instance"));
    }

    #[test]
    fn walk_visits_parents_first() {
        let tree = workspace();
        let mut seen = Vec::new();
        tree.walk(&mut |instance: &Instance, depth: usize| {
            seen.push((instance.name.clone(), depth));
        });
        assert_eq!(seen[0], ("Workspace".to_string(), 0));
        assert_eq!(seen[1], ("Baseplate".to_string(), 1));
    }
}
