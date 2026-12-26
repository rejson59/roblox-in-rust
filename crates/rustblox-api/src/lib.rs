#![forbid(unsafe_code)]

//! # rustblox-api
//!
//! A client for the parts of Roblox that have *public, documented* HTTP APIs:
//!
//! * the Web API (`users.roblox.com`, `games.roblox.com`, `thumbnails.roblox.com`, ...), which
//!   is what the website itself uses and what `.ROBLOSECURITY` cookie authentication unlocks;
//! * Open Cloud (`apis.roblox.com`), authenticated with an API key: DataStores, Messaging
//!   Service, assets.
//!
//! It does **not** speak the game protocol (the encrypted client↔server session used by the
//! Roblox player). That protocol is proprietary, undocumented, actively defended and not
//! something this project reimplements; see `docs/ROADMAP.md`.
//!
//! ```no_run
//! use rustblox_api::Client;
//!
//! let client = Client::new().with_cookie(std::env::var("ROBLOSECURITY")?);
//! let me = client.authenticated_user()?;
//! println!("logged in as {}", me.label());
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

pub mod http;
pub mod json;
pub mod models;

pub use http::{CurlTransport, HttpRequest, HttpResponse, Method, Transport};
pub use json::Json;
pub use models::{Game, Server, Thumbnail, User};

use rustblox_core::{Error, Result};

/// Base URL of the users API.
pub const USERS_API: &str = "https://users.roblox.com";
/// Base URL of the friends API.
pub const FRIENDS_API: &str = "https://friends.roblox.com";
/// Base URL of the games API.
pub const GAMES_API: &str = "https://games.roblox.com";
/// Base URL of the thumbnails API.
pub const THUMBNAILS_API: &str = "https://thumbnails.roblox.com";
/// Base URL of the Open Cloud / newer APIs.
pub const APIS_API: &str = "https://apis.roblox.com";

/// A Roblox API client.
///
/// The client is intentionally thin: it builds a request, hands it to a [`Transport`] and maps
/// the JSON back into the types in [`models`]. Authentication material is only ever put into
/// request headers, never into URLs or error messages.
pub struct Client {
    transport: Box<dyn Transport>,
    cookie: Option<String>,
    api_key: Option<String>,
    user_agent: String,
}

impl Default for Client {
    fn default() -> Self {
        Client::new()
    }
}

impl Client {
    /// A client that talks to the network through `curl`.
    pub fn new() -> Client {
        Client::with_transport(Box::new(CurlTransport::new()))
    }

    /// A client with a custom transport (a mock, a proxy, a different TLS stack).
    pub fn with_transport(transport: Box<dyn Transport>) -> Client {
        Client {
            transport,
            cookie: None,
            api_key: None,
            user_agent: format!("RustBlox/{}", env!("CARGO_PKG_VERSION")),
        }
    }

    /// Authenticates the Web API with a `.ROBLOSECURITY` cookie value.
    pub fn with_cookie(mut self, cookie: impl Into<String>) -> Client {
        self.cookie = Some(cookie.into());
        self
    }

    /// Authenticates Open Cloud with an API key.
    pub fn with_api_key(mut self, api_key: impl Into<String>) -> Client {
        self.api_key = Some(api_key.into());
        self
    }

    /// Overrides the `User-Agent` header.
    pub fn with_user_agent(mut self, user_agent: impl Into<String>) -> Client {
        self.user_agent = user_agent.into();
        self
    }

    /// Whether a cookie is configured.
    pub fn has_cookie(&self) -> bool {
        self.cookie.is_some()
    }

    /// Whether an API key is configured.
    pub fn has_api_key(&self) -> bool {
        self.api_key.is_some()
    }

    fn require_cookie(&self) -> Result<&str> {
        self.cookie
            .as_deref()
            .ok_or_else(|| Error::new("this endpoint needs a .ROBLOSECURITY cookie"))
    }

    fn require_api_key(&self) -> Result<&str> {
        self.api_key
            .as_deref()
            .ok_or_else(|| Error::new("this endpoint needs an Open Cloud API key"))
    }

    /// Prepares a request: adds the user agent and whichever credentials the client holds.
    pub fn prepare(&self, mut request: HttpRequest) -> HttpRequest {
        if !request.has_header("User-Agent") {
            request = request.header("User-Agent", self.user_agent.clone());
        }
        if let Some(cookie) = &self.cookie {
            request = request.header("Cookie", format!(".ROBLOSECURITY={}", cookie));
        }
        if let Some(api_key) = &self.api_key {
            request = request.header("x-api-key", api_key.clone());
        }
        request
    }

    /// Performs a raw request and fails on non-2xx statuses.
    pub fn send(&self, request: HttpRequest) -> Result<HttpResponse> {
        let request = self.prepare(request);
        let response = self.transport.execute(&request)?;
        if !response.is_success() {
            let body = response.body_text();
            let summary: String = body.chars().take(240).collect();
            return Err(Error::new(format!(
                "{} {} -> HTTP {}: {}",
                request.method.as_str(),
                request.url,
                response.status,
                summary.trim()
            )));
        }
        Ok(response)
    }

    /// Performs a request and parses the response body as JSON.
    pub fn send_json(&self, request: HttpRequest) -> Result<Json> {
        let response = self.send(request)?;
        json::parse_bytes(&response.body).map_err(|error| error.context("decoding the response"))
    }

    /// `GET` a URL and parse JSON.
    pub fn get_json(&self, url: impl Into<String>) -> Result<Json> {
        self.send_json(HttpRequest::get(url))
    }

    // -----------------------------------------------------------------------------------
    // Web API
    // -----------------------------------------------------------------------------------

    /// The account the cookie belongs to (`users.roblox.com/v1/users/authenticated`).
    pub fn authenticated_user(&self) -> Result<User> {
        self.require_cookie()?;
        let json = self.get_json(format!("{}/v1/users/authenticated", USERS_API))?;
        User::from_json(&json)
    }

    /// A user by id.
    pub fn user(&self, user_id: u64) -> Result<User> {
        let json = self.get_json(format!("{}/v1/users/{}", USERS_API, user_id))?;
        User::from_json(&json)
    }

    /// A user by username (a `POST`, as the Web API requires for name lookups).
    pub fn user_by_name(&self, username: &str) -> Result<User> {
        let body = Json::from_pairs(vec![
            (
                "usernames",
                Json::Array(vec![Json::String(username.to_string())]),
            ),
            ("excludeBannedUsers", Json::Bool(false)),
        ])
        .render();
        let json = self.send_json(HttpRequest::post(
            format!("{}/v1/usernames/users", USERS_API),
            body,
        ))?;
        let first = json
            .get("data")
            .and_then(|data| data.at(0))
            .ok_or_else(|| Error::new(format!("no user named {:?}", username)))?;
        User::from_json(first)
    }

    /// A user's friends.
    pub fn friends(&self, user_id: u64) -> Result<Vec<User>> {
        let json = self.get_json(format!("{}/v1/users/{}/friends", FRIENDS_API, user_id))?;
        let mut friends = Vec::new();
        if let Some(items) = json.get("data").and_then(Json::as_array) {
            for item in items {
                friends.push(User::from_json(item)?);
            }
        }
        Ok(friends)
    }

    /// The universe id a place belongs to.
    pub fn universe_id_for_place(&self, place_id: u64) -> Result<u64> {
        let json = self.get_json(format!("{}/universes/v1/places/{}/universe", APIS_API, place_id))?;
        let universe = json
            .i64_at("universeId")
            .ok_or_else(|| Error::new("no universeId in the response"))?;
        Ok(universe.max(0) as u64)
    }

    /// Game details for a list of universes.
    pub fn games(&self, universe_ids: &[u64]) -> Result<Vec<Game>> {
        if universe_ids.is_empty() {
            return Ok(Vec::new());
        }
        let list = universe_ids
            .iter()
            .map(|id| id.to_string())
            .collect::<Vec<String>>()
            .join(",");
        let json = self.get_json(format!("{}/v1/games?universeIds={}", GAMES_API, list))?;
        let mut games = Vec::new();
        if let Some(items) = json.get("data").and_then(Json::as_array) {
            for item in items {
                games.push(Game::from_json(item)?);
            }
        }
        Ok(games)
    }

    /// The public servers of a game (up to 100).
    pub fn public_servers(&self, universe_id: u64) -> Result<Vec<Server>> {
        let json = self.get_json(format!(
            "{}/v1/games/{}/servers/Public?limit=100",
            GAMES_API, universe_id
        ))?;
        let mut servers = Vec::new();
        if let Some(items) = json.get("data").and_then(Json::as_array) {
            for item in items {
                servers.push(Server::from_json(item)?);
            }
        }
        Ok(servers)
    }

    /// The headshot thumbnail of a user. `size` is e.g. `"150x150"` or `"420x420"`.
    pub fn avatar_headshot_url(&self, user_id: u64, size: &str) -> Result<String> {
        let json = self.get_json(format!(
            "{}/v1/users/avatar-headshot?userIds={}&size={}&format=Png&isCircular=false",
            THUMBNAILS_API, user_id, size
        ))?;
        let entry = json
            .get("data")
            .and_then(|data| data.at(0))
            .ok_or_else(|| Error::new("no thumbnail in the response"))?;
        let thumbnail = Thumbnail::from_json(entry)?;
        if thumbnail.is_completed() {
            Ok(thumbnail.image_url)
        } else {
            Err(Error::new(format!("thumbnail state is {:?}", thumbnail.state)))
        }
    }

    // -----------------------------------------------------------------------------------
    // Open Cloud
    // -----------------------------------------------------------------------------------

    /// Reads one key from an Open Cloud DataStore.
    pub fn datastore_entry(
        &self,
        universe_id: u64,
        datastore: &str,
        key: &str,
    ) -> Result<Json> {
        self.require_api_key()?;
        let url = format!(
            "{}/datastores/v1/universes/{}/standard-datastores/datastore/entries/entry?datastoreName={}&entryKey={}",
            APIS_API,
            universe_id,
            url_encode(datastore),
            url_encode(key)
        );
        self.get_json(url)
    }

    /// Publishes a message on a Messaging Service topic.
    pub fn publish_message(
        &self,
        universe_id: u64,
        topic: &str,
        message: &str,
    ) -> Result<()> {
        self.require_api_key()?;
        let body = Json::from_pairs(vec![("message", Json::String(message.to_string()))]).render();
        let url = format!(
            "{}/messaging-service/v1/universes/{}/topics/{}",
            APIS_API,
            universe_id,
            url_encode(topic)
        );
        self.send(HttpRequest::post(url, body))?;
        Ok(())
    }
}

/// Percent-encodes a query component (RFC 3986 unreserved characters plus a few safe ones).
pub fn url_encode(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        let safe = byte.is_ascii_alphanumeric()
            || matches!(byte, b'-' | b'_' | b'.' | b'~' | b'='/');
        if safe {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{:02X}", byte));
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A transport that replays canned responses and remembers what it was asked.
    struct MockTransport {
        responses: RefCell<Vec<(u16, String)>>,
        requests: RefCell<Vec<HttpRequest>>,
    }

    impl MockTransport {
        fn new(responses: Vec<(u16, String)>) -> MockTransport {
            MockTransport { responses: RefCell::new(responses), requests: RefCell::new(Vec::new()) }
        }
    }

    impl Transport for MockTransport {
        fn execute(&self, request: &HttpRequest) -> Result<HttpResponse> {
            self.requests.borrow_mut().push(request.clone());
            let (status, body) = self.responses.borrow_mut().remove(0);
            Ok(HttpResponse { status, headers: Vec::new(), body: body.into_bytes() })
        }
    }

    fn client_with(responses: Vec<(u16, String)>) -> (Client, std::rc::Rc<MockTransport>) {
        let transport = std::rc::Rc::new(MockTransport::new(responses));
        struct Shared(std::rc::Rc<MockTransport>);
        impl Transport for Shared {
            fn execute(&self, request: &HttpRequest) -> Result<HttpResponse> {
                self.0.execute(request)
            }
        }
        (Client::with_transport(Box::new(Shared(transport.clone()))), transport)
    }

    #[test]
    fn authenticated_user_uses_the_cookie_header() {
        let (client, transport) = client_with(vec![(
            200,
            r#"{"id": 7, "name": "tester", "displayName": "Tester"}"#.to_string(),
        )]);
        let client = client.with_cookie("cookie-value");
        let user = client.authenticated_user().unwrap();
        assert_eq!(user.id, 7);
        let requests = transport.requests.borrow();
        assert_eq!(requests.len(), 1);
        assert_eq!(
            requests[0].url,
            "https://users.roblox.com/v1/users/authenticated"
        );
        assert!(requests[0]
            .headers
            .iter()
            .any(|(name, value)| name == "Cookie" && value.contains("cookie-value")));
        assert!(requests[0]
            .headers
            .iter()
            .any(|(name, value)| name == "User-Agent" && value.starts_with("RustBlox/")));
    }

    #[test]
    fn endpoints_that_need_a_cookie_say_so() {
        let (client, _) = client_with(Vec::new());
        let error = client.authenticated_user().unwrap_err();
        assert!(error.to_string().contains(".ROBLOSECURITY"));
    }

    #[test]
    fn user_by_name_posts_a_json_body() {
        let (client, transport) = client_with(vec![(
            200,
            r#"{"data": [{"id": 3, "name": "builderman", "displayName": "Builder Man"}]}"#
                .to_string(),
        )]);
        let user = client.user_by_name("builderman").unwrap();
        assert_eq!(user.name, "builderman");
        let requests = transport.requests.borrow();
        assert_eq!(requests[0].method, Method::Post);
        let body = requests[0].body.as_deref().unwrap_or("");
        assert!(body.contains("\"usernames\":[\"builderman\"]"), "body was {}", body);
    }

    #[test]
    fn games_and_servers_are_collected() {
        let (client, transport) = client_with(vec![
            (
                200,
                r#"{"data": [{"id": 1, "name": "Game", "creator": {"name": "me"}, "playing": 5, "visits": 10, "maxPlayers": 20, "genre": "All", "updated": "now"}]}"#.to_string(),
            ),
            (
                200,
                r#"{"data": [{"id": "s1", "playing": 19, "maxPlayers": 20, "fps": 60, "ping": 30}]}"#.to_string(),
            ),
        ]);
        let games = client.games(&[1]).unwrap();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].creator_name, "me");
        let servers = client.public_servers(1).unwrap();
        assert_eq!(servers.len(), 1);
        assert_eq!(servers[0].free_slots(), 1);
        let requests = transport.requests.borrow();
        assert_eq!(requests[0].url, "https://games.roblox.com/v1/games?universeIds=1");
        assert!(requests[1].url.contains("/v1/games/1/servers/Public"));
    }

    #[test]
    fn thumbnail_urls_are_extracted() {
        let (client, _) = client_with(vec![(
            200,
            r#"{"data": [{"targetId": 9, "state": "Completed", "imageUrl": "https://tr.rbxcdn.com/x.png"}]}"#
                .to_string(),
        )]);
        let url = client.avatar_headshot_url(9, "150x150").unwrap();
        assert_eq!(url, "https://tr.rbxcdn.com/x.png");
    }

    #[test]
    fn open_cloud_needs_an_api_key() {
        let (client, _) = client_with(Vec::new());
        let error = client.datastore_entry(1, "Store", "Key").unwrap_err();
        assert!(error.to_string().contains("API key"));
    }

    #[test]
    fn open_cloud_datastore_urls_are_escaped() {
        let (client, transport) = client_with(vec![(200, "{\"value\":1}".to_string())]);
        let client = client.with_api_key("key");
        let json = client.datastore_entry(42, "My Store", "player/1").unwrap();
        assert_eq!(json.i64_at("value"), Some(1));
        let requests = transport.requests.borrow();
        assert!(requests[0].url.contains("universes/42/"));
        assert!(requests[0].url.contains("datastoreName=My%20Store"));
        assert!(requests[0].url.contains("entryKey=player/1"));
        assert!(requests[0]
            .headers
            .iter()
            .any(|(name, value)| name == "x-api-key" && value == "key"));
    }

    #[test]
    fn error_statuses_become_errors() {
        let (client, _) = client_with(vec![(403, "{\"errors\":[{\"message\":\"nope\"}]}".to_string())]);
        let error = client.user(1).unwrap_err();
        assert!(error.to_string().contains("403"));
    }

    #[test]
    fn urls_are_encoded() {
        assert_eq!(url_encode("a b"), "a%20b");
        assert_eq!(url_encode("x/y"), "x/y");
        assert_eq!(url_encode("ę"), "%C4%99");
    }
}
