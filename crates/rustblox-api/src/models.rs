//! The handful of API objects RustBlox understands, mapped from JSON.

use crate::json::Json;
use rustblox_core::{Error, Result};

/// A Roblox account.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct User {
    /// The user id.
    pub id: u64,
    /// The username (unique, immutable in practice).
    pub name: String,
    /// The display name shown in the app.
    pub display_name: String,
    /// The "About me" text.
    pub description: String,
    /// Creation timestamp, ISO-8601 as Roblox sends it.
    pub created: String,
    /// Whether the account carries the verified badge.
    pub verified: bool,
}

impl User {
    /// Reads a user from a `users.roblox.com` JSON object.
    pub fn from_json(json: &Json) -> Result<User> {
        let id = json.i64_at("id").ok_or_else(|| Error::new("user: response has no id"))?;
        Ok(User {
            id: id.max(0) as u64,
            name: json.string_at("name").unwrap_or_default().to_string(),
            display_name: json.string_at("displayName").unwrap_or_default().to_string(),
            description: json.string_at("description").unwrap_or_default().to_string(),
            created: json.string_at("created").unwrap_or_default().to_string(),
            verified: json.bool_at("hasVerifiedBadge").unwrap_or(false),
        })
    }

    /// `DisplayName (@name)`.
    pub fn label(&self) -> String {
        if self.display_name.is_empty() || self.display_name == self.name {
            format!("@{}", self.name)
        } else {
            format!("{} (@{})", self.display_name, self.name)
        }
    }
}

/// A game (Roblox calls it an *experience*; the API calls it a universe).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Game {
    /// The universe id.
    pub universe_id: u64,
    /// The place id the universe's start place has, when the API reports it.
    pub root_place_id: u64,
    /// The name.
    pub name: String,
    /// The creator's display name (a user or a group).
    pub creator_name: String,
    /// How many players are in the game right now.
    pub playing: i64,
    /// How many times the game has been visited.
    pub visits: i64,
    /// How many players one server holds.
    pub max_players: i64,
    /// Genre/type, as a display string.
    pub genre: String,
    /// Last update timestamp.
    pub updated: String,
}

impl Game {
    /// Reads a game from a `games.roblox.com/v1/games` JSON object.
    pub fn from_json(json: &Json) -> Result<Game> {
        let universe_id =
            json.i64_at("id").ok_or_else(|| Error::new("game: response has no id"))?;
        let creator_name = json
            .get("creator")
            .and_then(|creator| creator.string_at("name"))
            .unwrap_or_default()
            .to_string();
        Ok(Game {
            universe_id: universe_id.max(0) as u64,
            root_place_id: json.i64_at("rootPlaceId").unwrap_or(0).max(0) as u64,
            name: json.string_at("name").unwrap_or_default().to_string(),
            creator_name,
            playing: json.i64_at("playing").unwrap_or(0),
            visits: json.i64_at("visits").unwrap_or(0),
            max_players: json.i64_at("maxPlayers").unwrap_or(0),
            genre: json.string_at("genre").unwrap_or_default().to_string(),
            updated: json.string_at("updated").unwrap_or_default().to_string(),
        })
    }
}

/// One public server of a game.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Server {
    /// The server's job id (the `id` field).
    pub id: String,
    /// Players currently connected.
    pub playing: i64,
    /// Player capacity.
    pub max_players: i64,
    /// Reported server frame rate.
    pub fps: f64,
    /// Reported round-trip time, in milliseconds.
    pub ping: i64,
}

impl Server {
    /// Reads a server from a `games.roblox.com/.../servers/Public` JSON object.
    pub fn from_json(json: &Json) -> Result<Server> {
        Ok(Server {
            id: json.string_at("id").unwrap_or_default().to_string(),
            playing: json.i64_at("playing").unwrap_or(0),
            max_players: json.i64_at("maxPlayers").unwrap_or(0),
            fps: json.f64_at("fps").unwrap_or(0.0),
            ping: json.i64_at("ping").unwrap_or(0),
        })
    }

    /// How many free slots the server has.
    pub fn free_slots(&self) -> i64 {
        (self.max_players - self.playing).max(0)
    }
}

/// A thumbnail image Roblox rendered for an asset or a user.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Thumbnail {
    /// The user/asset the thumbnail belongs to.
    pub target_id: u64,
    /// Roblox's render state, `"Completed"` when the image exists.
    pub state: String,
    /// The `https://` URL of the image.
    pub image_url: String,
}

impl Thumbnail {
    /// Reads a thumbnail from a `thumbnails.roblox.com` JSON object.
    pub fn from_json(json: &Json) -> Result<Thumbnail> {
        Ok(Thumbnail {
            target_id: json.i64_at("targetId").unwrap_or(0).max(0) as u64,
            state: json.string_at("state").unwrap_or_default().to_string(),
            image_url: json.string_at("imageUrl").unwrap_or_default().to_string(),
        })
    }

    /// Whether the image is ready to download.
    pub fn is_completed(&self) -> bool {
        self.state == "Completed" && !self.image_url.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json;

    #[test]
    fn reads_a_user() {
        let json = json::parse(
            r#"{"id": 1, "name": "builderman", "displayName": "Builder Man",
                "description": "hi", "created": "2006-02-27T21:06:40.3Z",
                "hasVerifiedBadge": true}"#,
        )
        .unwrap();
        let user = User::from_json(&json).unwrap();
        assert_eq!(user.id, 1);
        assert_eq!(user.label(), "Builder Man (@builderman)");
        assert!(user.verified);
    }

    #[test]
    fn reads_a_game_and_its_creator() {
        let json = json::parse(
            r#"{"id": 1818, "rootPlaceId": 4483381587, "name": "Natural Disaster Survival",
                "creator": {"id": 1, "name": "Stickmasterluke", "type": "User"},
                "playing": 1234, "visits": 987654321, "maxPlayers": 40,
                "genre": "Adventure", "updated": "2024-01-01T00:00:00Z"}"#,
        )
        .unwrap();
        let game = Game::from_json(&json).unwrap();
        assert_eq!(game.universe_id, 1818);
        assert_eq!(game.root_place_id, 4483381587);
        assert_eq!(game.creator_name, "Stickmasterluke");
        assert_eq!(game.playing, 1234);
    }

    #[test]
    fn reads_a_server_and_counts_free_slots() {
        let json = json::parse(
            r#"{"id": "abc-123", "playing": 32, "maxPlayers": 40, "fps": 59.9, "ping": 42}"#,
        )
        .unwrap();
        let server = Server::from_json(&json).unwrap();
        assert_eq!(server.id, "abc-123");
        assert_eq!(server.free_slots(), 8);
        assert!((server.fps - 59.9).abs() < 1e-6);
    }

    #[test]
    fn a_user_without_an_id_is_an_error() {
        let json = json::parse(r#"{"name": "ghost"}"#).unwrap();
        assert!(User::from_json(&json).is_err());
    }
}
