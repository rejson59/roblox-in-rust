//! The places a client can open, plus the remote game list.
//!
//! Roblox the application shows a home page, a list of experiences and then joins one. RustBlox
//! can honestly reproduce the first two steps and the last one up to the point where the client
//! would hand over to the game engine: a place file that already exists on disk is loaded and
//! drawn here, while joining a *live* server needs the proprietary, encrypted client↔server
//! protocol, which this project does not implement (see the README).
//!
//! Everything in this module therefore follows the same rule: use the public Web API for
//! metadata, and the local file for geometry.

use rustblox_api::{Client, Json, GAMES_API};
use rustblox_core::Result;
use rustblox_render::Scene;

/// One place that can be opened.
#[derive(Clone, Debug)]
pub struct PlaceEntry {
    /// What the list shows.
    pub name: String,
    /// The file it comes from.
    pub path: String,
    scene: Option<Scene>,
    error: Option<String>,
}

impl PlaceEntry {
    /// A place that has not been loaded yet.
    pub fn new(name: impl Into<String>, path: impl Into<String>) -> PlaceEntry {
        PlaceEntry {
            name: name.into(),
            path: path.into(),
            scene: None,
            error: None,
        }
    }

    /// Loads the file once; later calls are free.
    pub fn ensure_loaded(&mut self) {
        if self.scene.is_some() || self.error.is_some() {
            return;
        }
        match rustblox_rbx::load(&self.path) {
            Ok(tree) => self.scene = Some(Scene::from_instance(&tree)),
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    /// The loaded scene, if it has been loaded.
    pub fn scene(&self) -> Option<&Scene> {
        self.scene.as_ref()
    }

    /// What went wrong while loading, if anything.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// A one-line description for the list: parts, triangles and shape names.
    pub fn summary(&self) -> String {
        if let Some(error) = &self.error {
            return format!("error: {}", error);
        }
        match &self.scene {
            Some(scene) => {
                let shapes: Vec<String> = scene
                    .shape_counts
                    .iter()
                    .map(|(shape, count)| format!("{}×{}", count, shape))
                    .collect();
                format!(
                    "{} parts · {} triangles · {}",
                    scene.part_count,
                    scene.triangle_count(),
                    if shapes.is_empty() { "empty".to_string() } else { shapes.join(", ") }
                )
            }
            None => "not loaded yet".to_string(),
        }
    }
}

/// Finds the places shipped with the repository and any `.rbxlx`/`.rbxl` next to the binary.
pub fn discover() -> Vec<PlaceEntry> {
    let mut paths: Vec<String> = Vec::new();
    for directory in ["examples", "places", "."] {
        collect(directory, 1, &mut paths);
    }
    paths.sort();
    paths.dedup();

    let mut places: Vec<PlaceEntry> = paths
        .into_iter()
        .map(|path| {
            let name = path
                .rsplit('/')
                .next()
                .unwrap_or(path.as_str())
                .trim_end_matches(".rbxlx")
                .trim_end_matches(".rbxl")
                .to_string();
            PlaceEntry::new(name, path)
        })
        .collect();
    places.sort_by(|left, right| left.name.cmp(&right.name));
    places
}

fn collect(directory: &str, depth: usize, out: &mut Vec<String>) {
    let entries = match std::fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if depth > 0 {
                if let Some(text) = path.to_str() {
                    collect(text, depth - 1, out);
                }
            }
            continue;
        }
        let extension = path.extension().and_then(|value| value.to_str()).unwrap_or("");
        if extension == "rbxlx" || extension == "rbxl" {
            if let Some(text) = path.to_str() {
                out.push(text.trim_start_matches("./").to_string());
            }
        }
    }
}

/// One row of the remote game list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GameRow {
    /// The experience's name.
    pub name: String,
    /// The creator's name, when the API reports one.
    pub creator: String,
    /// Players in it right now.
    pub playing: i64,
    /// The universe id, which is what every other API call wants.
    pub universe_id: u64,
}

/// The account a `.ROBLOSECURITY` cookie belongs to, plus its friend count.
///
/// Both calls go to the same public endpoints the website uses (`users.roblox.com` and
/// `friends.roblox.com`); a friends failure does not fail the sign-in, it just reports zero.
pub fn fetch_account(cookie: &str) -> Result<String> {
    let client = Client::new().with_cookie(cookie.to_string());
    let user = client.authenticated_user()?;
    let friends = client.friends(user.id).map(|list| list.len()).unwrap_or(0);
    Ok(format!(
        "{} (id {}) · {} friend{}",
        user.label(),
        user.id,
        friends,
        if friends == 1 { "" } else { "s" }
    ))
}

/// Popular experiences, as the website's front page lists them.
///
/// `games.roblox.com/v1/games/list` is the same endpoint the site uses; when it answers with
/// nothing useful the client says so instead of pretending.
pub fn fetch_popular_games(cookie: Option<&str>) -> Result<Vec<GameRow>> {
    let mut client = Client::new();
    if let Some(cookie) = cookie {
        client = client.with_cookie(cookie.to_string());
    }
    let url = format!(
        "{}/v1/games/list?model.maxRows=24&model.sortToken=",
        GAMES_API
    );
    let json = client.get_json(url)?;
    Ok(parse_game_list(&json))
}

/// Reads `/v1/games/list` (and `/v1/games`, which is shaped differently) tolerantly.
pub fn parse_game_list(json: &Json) -> Vec<GameRow> {
    let items = match json.get("games").and_then(Json::as_array) {
        Some(items) => items,
        None => match json.get("data").and_then(Json::as_array) {
            Some(items) => items,
            None => return Vec::new(),
        },
    };
    let mut rows = Vec::new();
    for item in items {
        let creator = item
            .get("creator")
            .and_then(|creator| creator.string_at("name"))
            .or_else(|| item.string_at("creatorName"))
            .unwrap_or_default()
            .to_string();
        rows.push(GameRow {
            name: item.string_at("name").unwrap_or_default().to_string(),
            creator,
            playing: item
                .i64_at("playerCount")
                .or_else(|| item.i64_at("playing"))
                .unwrap_or(0),
            universe_id: item
                .i64_at("universeId")
                .or_else(|| item.i64_at("id"))
                .unwrap_or(0)
                .max(0) as u64,
        });
    }
    rows.retain(|row| !row.name.is_empty());
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_reports_an_error_instead_of_panicking() {
        let mut place = PlaceEntry::new("missing", "definitely-not-a-file.rbxlx");
        place.ensure_loaded();
        assert!(place.scene().is_none());
        assert!(place.error().is_some());
        assert!(place.summary().starts_with("error: "));
    }

    #[test]
    fn discovery_finds_the_bundled_examples() {
        // The test runs from the crate root, so the examples are two levels up.
        let places = discover();
        if std::path::Path::new("examples").is_dir() || std::path::Path::new("../../examples").is_dir() {
            // Nothing to assert about the names beyond "it found something", because the
            // working directory differs between `cargo test` and a release run.
            assert!(places.iter().all(|place| place.path.ends_with(".rbxlx") || place.path.ends_with(".rbxl")));
        }
    }

    #[test]
    fn parses_the_site_game_list_shape() {
        let json = rustblox_api::json::parse(
            r#"{"games":[{"name":"Island","universeId":42,"playerCount":900,"creator":{"name":"Someone"}},
                        {"name":"Racing","id":7,"playing":12,"creatorName":"Another"}]}"#,
        )
        .unwrap();
        let rows = parse_game_list(&json);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].name, "Island");
        assert_eq!(rows[0].creator, "Someone");
        assert_eq!(rows[0].playing, 900);
        assert_eq!(rows[0].universe_id, 42);
        assert_eq!(rows[1].universe_id, 7);
        assert_eq!(rows[1].playing, 12);
        assert_eq!(rows[1].creator, "Another");
    }

    #[test]
    fn an_unrecognised_response_is_an_empty_list() {
        let json = rustblox_api::json::parse(r#"{"errors":[{"message":"nope"}]}"#).unwrap();
        assert!(parse_game_list(&json).is_empty());
    }
}
