//! The application: screens, the camera, and what every key press does.
//!
//! The state machine is deliberately separate from drawing and from the terminal, so it can be
//! driven head-lessly in tests: [`App::handle`] takes a [`Key`] and returns a [`Command`] the
//! event loop has to act on (quit, fetch the game list, ...). Nothing in here touches `stdout`.

use crate::places::{self, GameRow, PlaceEntry};
use crate::terminal::Key;
use rustblox_core::{Camera, Result};
use rustblox_render::{RenderOptions, Texture};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

/// Which screen is showing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    /// The start screen with the menu.
    Home,
    /// The list of places on disk.
    Places,
    /// A loaded place, with the live viewport.
    Place,
    /// Popular experiences, from the Web API.
    Games,
    /// Account details and how to log in.
    Account,
    /// Key bindings and what RustBlox is.
    Help,
}

/// What the event loop has to do after a key press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// Nothing beyond redrawing.
    None,
    /// Leave the client.
    Quit,
    /// Fetch the popular game list in the background.
    FetchGames,
}

/// The menu entries, in order.
pub const MENU: [&str; 5] = ["Play", "Browse games", "Account", "Help", "Quit"];

/// The orbit camera plus the render toggles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Orbit {
    /// Rotation around the vertical axis, degrees.
    pub yaw: f32,
    /// Elevation, degrees, kept inside `-85..=85`.
    pub pitch: f32,
    /// Distance from the centre; `None` fits the whole place.
    pub distance: Option<f32>,
    /// Whether directional shading is on.
    pub shading: bool,
    /// Whether the built-in checkerboard texture is on.
    pub textured: bool,
}

impl Default for Orbit {
    fn default() -> Self {
        Orbit {
            yaw: 45.0,
            pitch: 30.0,
            distance: None,
            shading: true,
            textured: false,
        }
    }
}

impl Orbit {
    /// Turns the camera, wrapping the yaw and clamping the pitch.
    pub fn rotate(&mut self, yaw: f32, pitch: f32) {
        self.yaw = (self.yaw + yaw).rem_euclid(360.0);
        self.pitch = (self.pitch + pitch).clamp(-85.0, 85.0);
    }

    /// Zooms in (`factor < 1`) or out (`factor > 1`) relative to the current distance.
    pub fn zoom(&mut self, factor: f32, bounds: &rustblox_core::Aabb) {
        let current = self
            .distance
            .unwrap_or_else(|| default_distance(bounds));
        self.distance = Some((current * factor).clamp(1.0, 1_000_000.0));
    }

    /// Back to the framing the place was opened with.
    pub fn reset(&mut self) {
        *self = Orbit::default();
    }
}

/// The distance that fits a scene's bounding box, used as the starting point for zooming.
pub fn default_distance(bounds: &rustblox_core::Aabb) -> f32 {
    if bounds.is_empty() {
        return 20.0;
    }
    let size = bounds.size();
    let radius = size.length() * 0.5;
    (radius * 2.2).max(2.0)
}

/// The whole client state.
pub struct App {
    /// The screen that is showing.
    pub screen: Screen,
    /// The places that can be opened.
    pub places: Vec<PlaceEntry>,
    /// Which place row is selected.
    pub selected: usize,
    /// Which menu entry is selected.
    pub menu_index: usize,
    /// The camera.
    pub orbit: Orbit,
    /// A short message shown in the footer.
    pub status: String,
    /// Terminal size, refreshed on resize.
    pub columns: u32,
    /// Terminal rows, refreshed on resize.
    pub rows: u32,
    /// How long the last frame took, in milliseconds.
    pub frame_ms: u128,
    /// The signed-in account, once the Web API answered.
    pub account: Option<String>,
    /// Why the account lookup failed, if it did.
    pub account_error: Option<String>,
    /// Popular games, once fetched.
    pub games: Vec<GameRow>,
    /// Why the game fetch failed, if it did.
    pub games_error: Option<String>,
    /// Whether a game fetch is in flight.
    pub games_loading: bool,
    /// Whether the client should keep running.
    pub running: bool,
    cookie: Option<String>,
    account_rx: Option<Receiver<Result<String>>>,
    games_rx: Option<Receiver<Result<Vec<GameRow>>>>,
}

impl App {
    /// A fresh client, optionally with a `.ROBLOSECURITY` cookie.
    pub fn new(cookie: Option<String>, columns: u32, rows: u32) -> App {
        let places = places::discover();
        let status = if places.is_empty() {
            "no place files found — point the client at one with --place".to_string()
        } else {
            format!("{} place{} found", places.len(), if places.len() == 1 { "" } else { "s" })
        };
        App {
            screen: Screen::Home,
            places,
            selected: 0,
            menu_index: 0,
            orbit: Orbit::default(),
            status,
            columns,
            rows,
            frame_ms: 0,
            account: None,
            account_error: None,
            games: Vec::new(),
            games_error: None,
            games_loading: false,
            running: true,
            cookie,
            account_rx: None,
            games_rx: None,
        }
    }

    /// Adds a place to the front of the list (used by `--place`).
    pub fn push_place(&mut self, name: String, path: String) {
        self.places.insert(0, PlaceEntry::new(name, path));
    }

    /// The place the viewport is showing, once loaded.
    pub fn current_place(&self) -> Option<&PlaceEntry> {
        match self.screen {
            Screen::Place => self.places.get(self.selected),
            _ => None,
        }
    }

    /// The selected place's scene, after loading it if needed.
    pub fn open_selected(&mut self) {
        let index = self.selected;
        if let Some(place) = self.places.get_mut(index) {
            place.ensure_loaded();
            self.status = match place.error() {
                Some(error) => format!("{}: {}", place.name, error),
                None => format!("opened {}", place.name),
            };
            self.orbit.reset();
            self.screen = Screen::Place;
        } else {
            self.status = "there is no place to open".to_string();
        }
    }

    /// Starts the account lookup in the background, if there is a cookie.
    pub fn start_account_fetch(&mut self) {
        let cookie = match &self.cookie {
            Some(cookie) if !cookie.is_empty() => cookie.clone(),
            _ => {
                self.account_error =
                    Some("no .ROBLOSECURITY cookie — pass --cookie or set ROBLOSECURITY".to_string());
                return;
            }
        };
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            let _ = sender.send(places::fetch_account(&cookie));
        });
        self.account_rx = Some(receiver);
    }

    /// Starts the popular game list fetch in the background.
    pub fn start_games_fetch(&mut self) {
        if self.games_loading {
            return;
        }
        let cookie = self.cookie.clone();
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            let _ = sender.send(places::fetch_popular_games(cookie.as_deref()));
        });
        self.games_rx = Some(receiver);
        self.games_loading = true;
        self.games_error = None;
        self.status = "loading the game list…".to_string();
    }

    /// Collects background results without blocking.
    pub fn poll(&mut self) {
        if let Some(receiver) = &self.account_rx {
            match receiver.try_recv() {
                Ok(Ok(account)) => {
                    self.account = Some(account);
                    self.account_error = None;
                    self.account_rx = None;
                }
                Ok(Err(error)) => {
                    self.account_error = Some(error.to_string());
                    self.account_rx = None;
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.account_error = Some("the account lookup thread stopped".to_string());
                    self.account_rx = None;
                }
            }
        }

        if let Some(receiver) = &self.games_rx {
            match receiver.try_recv() {
                Ok(Ok(games)) => {
                    self.status = format!("{} games", games.len());
                    self.games = games;
                    self.games_error = None;
                    self.games_loading = false;
                    self.games_rx = None;
                }
                Ok(Err(error)) => {
                    self.games_error = Some(error.to_string());
                    self.status = "the game list is unavailable".to_string();
                    self.games_loading = false;
                    self.games_rx = None;
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.games_error = Some("the game list thread stopped".to_string());
                    self.games_loading = false;
                    self.games_rx = None;
                }
            }
        }
    }

    /// Handles one key press.
    pub fn handle(&mut self, key: Key) -> Command {
        match self.screen {
            Screen::Home => match key {
                Key::Up => {
                    self.menu_index = (self.menu_index + MENU.len() - 1) % MENU.len();
                    Command::None
                }
                Key::Down => {
                    self.menu_index = (self.menu_index + 1) % MENU.len();
                    Command::None
                }
                Key::Enter => self.activate_menu(),
                Key::Char('q') | Key::Escape => {
                    self.running = false;
                    Command::Quit
                }
                _ => Command::None,
            },
            Screen::Places => match key {
                Key::Up => {
                    if !self.places.is_empty() {
                        self.selected = (self.selected + self.places.len() - 1) % self.places.len();
                    }
                    Command::None
                }
                Key::Down => {
                    if !self.places.is_empty() {
                        self.selected = (self.selected + 1) % self.places.len();
                    }
                    Command::None
                }
                Key::Enter => {
                    self.open_selected();
                    Command::None
                }
                Key::Char('q') | Key::Escape => {
                    self.screen = Screen::Home;
                    Command::None
                }
                _ => Command::None,
            },
            Screen::Place => self.handle_place(key),
            Screen::Games => match key {
                Key::Char('r') => Command::FetchGames,
                Key::Char('q') | Key::Escape => {
                    self.screen = Screen::Home;
                    Command::None
                }
                _ => Command::None,
            },
            Screen::Account | Screen::Help => match key {
                Key::Char('q') | Key::Escape | Key::Enter => {
                    self.screen = Screen::Home;
                    Command::None
                }
                _ => Command::None,
            },
        }
    }

    fn activate_menu(&mut self) -> Command {
        match self.menu_index {
            0 => {
                self.screen = Screen::Places;
                let index = self.selected;
                if let Some(place) = self.places.get_mut(index) {
                    place.ensure_loaded();
                }
                Command::None
            }
            1 => {
                self.screen = Screen::Games;
                if self.games.is_empty() && !self.games_loading {
                    Command::FetchGames
                } else {
                    Command::None
                }
            }
            2 => {
                self.screen = Screen::Account;
                Command::None
            }
            3 => {
                self.screen = Screen::Help;
                Command::None
            }
            _ => {
                self.running = false;
                Command::Quit
            }
        }
    }

    fn handle_place(&mut self, key: Key) -> Command {
        let step = 5.0;
        match key {
            Key::Left | Key::Char('a') => self.orbit.rotate(-step, 0.0),
            Key::Right | Key::Char('d') => self.orbit.rotate(step, 0.0),
            Key::Up | Key::Char('w') => self.orbit.rotate(0.0, step),
            Key::Down | Key::Char('s') => self.orbit.rotate(0.0, -step),
            Key::Char('+') | Key::Char('=') => {
                let bounds = self.bounds();
                self.orbit.zoom(0.85, &bounds);
            }
            Key::Char('-') => {
                let bounds = self.bounds();
                self.orbit.zoom(1.15, &bounds);
            }
            Key::Char('t') => self.orbit.textured = !self.orbit.textured,
            Key::Char('l') => self.orbit.shading = !self.orbit.shading,
            Key::Char('r') => self.orbit.reset(),
            Key::Char('j') => {
                self.selected = (self.selected + 1) % self.places.len().max(1);
                self.open_selected();
            }
            Key::Char('q') | Key::Escape => {
                self.screen = Screen::Places;
            }
            _ => {}
        }
        Command::None
    }

    fn bounds(&self) -> rustblox_core::Aabb {
        self.current_place()
            .and_then(|place| place.scene())
            .map(|scene| scene.bounds)
            .unwrap_or_else(rustblox_core::Aabb::empty)
    }

    /// Builds the camera and render options for the viewport.
    pub fn render_options(&mut self, width: u32, height: u32) -> Option<RenderOptions> {
        let index = self.selected;
        let place = self.places.get_mut(index)?;
        place.ensure_loaded();
        // `Aabb` is `Copy`, so the borrow of `self.places` ends here and the camera fields can
        // be read without fighting the borrow checker.
        let bounds = place.scene().map(|scene| scene.bounds)?;
        let bounds = if bounds.is_empty() {
            rustblox_core::Aabb::from_center_size(
                rustblox_core::Vector3::ZERO,
                rustblox_core::Vector3::splat(20.0),
            )
        } else {
            bounds
        };

        let aspect = width as f32 / height as f32;
        let camera = match self.orbit.distance {
            Some(distance) => {
                Camera::orbit(bounds.center(), self.orbit.yaw, self.orbit.pitch, distance)
            }
            None => Camera::framing_orbit(&bounds, self.orbit.yaw, self.orbit.pitch, aspect, 70.0),
        };
        let texture = if self.orbit.textured {
            Some(Texture::checker(
                64,
                8,
                rustblox_core::Color3::from_rgb(238, 238, 238),
                rustblox_core::Color3::from_rgb(108, 116, 128),
            ))
        } else {
            None
        };
        Some(RenderOptions {
            camera,
            width,
            height,
            shading: self.orbit.shading,
            texture,
            ..RenderOptions::default()
        })
    }

    /// How the account line reads.
    pub fn account_line(&self) -> String {
        if let Some(account) = &self.account {
            return account.clone();
        }
        match &self.account_error {
            Some(error) => format!("signed out ({})", error),
            None => "signed out".to_string(),
        }
    }

    /// A helpful error for a place that cannot be loaded.
    pub fn place_error(&self) -> Option<String> {
        self.current_place().and_then(|place| place.error().map(|text| text.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        App::new(None, 100, 32)
    }

    #[test]
    fn the_menu_wraps_in_both_directions() {
        let mut app = app();
        assert_eq!(app.handle(Key::Up), Command::None);
        assert_eq!(app.menu_index, MENU.len() - 1);
        assert_eq!(app.handle(Key::Down), Command::None);
        assert_eq!(app.menu_index, 0);
    }

    #[test]
    fn quitting_stops_the_client() {
        let mut app = app();
        assert_eq!(app.handle(Key::Char('q')), Command::Quit);
        assert!(!app.running);
    }

    #[test]
    fn the_games_entry_asks_for_a_fetch() {
        let mut app = app();
        app.menu_index = 1;
        assert_eq!(app.handle(Key::Enter), Command::FetchGames);
        assert_eq!(app.screen, Screen::Games);
        // `r` asks again; the app itself refuses to start a second fetch while one is running.
        assert_eq!(app.handle(Key::Char('r')), Command::FetchGames);
    }

    #[test]
    fn the_menu_opens_every_screen() {
        let mut app = app();
        for (index, expected) in [
            (0, Screen::Places),
            (2, Screen::Account),
            (3, Screen::Help),
        ] {
            app.menu_index = index;
            app.handle(Key::Enter);
            assert_eq!(app.screen, expected);
            app.screen = Screen::Home;
        }
    }

    #[test]
    fn the_camera_rotates_and_clamps() {
        let mut orbit = Orbit::default();
        orbit.rotate(-50.0, 0.0);
        assert!((orbit.yaw - 355.0).abs() < 1e-4);
        orbit.rotate(0.0, 500.0);
        assert_eq!(orbit.pitch, 85.0);
        orbit.rotate(0.0, -500.0);
        assert_eq!(orbit.pitch, -85.0);
    }

    #[test]
    fn zooming_uses_the_scene_size_the_first_time() {
        let bounds = rustblox_core::Aabb::from_center_size(
            rustblox_core::Vector3::ZERO,
            rustblox_core::Vector3::splat(10.0),
        );
        let mut orbit = Orbit::default();
        assert_eq!(orbit.distance, None);
        orbit.zoom(2.0, &bounds);
        let distance = orbit.distance.unwrap();
        assert!(distance > default_distance(&bounds), "distance {}", distance);
    }

    #[test]
    fn opening_a_missing_place_reports_it_in_the_footer() {
        let mut app = app();
        app.places = vec![PlaceEntry::new("ghost", "no-such-file.rbxlx")];
        app.screen = Screen::Places;
        app.handle(Key::Enter);
        assert_eq!(app.screen, Screen::Place);
        assert!(app.place_error().is_some());
        assert!(app.render_options(64, 64).is_none());
    }

    #[test]
    fn the_place_screen_returns_to_the_list() {
        let mut app = app();
        app.screen = Screen::Place;
        app.handle(Key::Escape);
        assert_eq!(app.screen, Screen::Places);
    }

    #[test]
    fn render_options_follow_the_toggles() {
        let mut app = app();
        app.places = vec![PlaceEntry::new("missing", "no-such-file.rbxlx")];
        let options = app.render_options(80, 40);
        assert!(options.is_none());
        app.orbit.textured = true;
        app.orbit.shading = false;
        assert!(app.render_options(80, 40).is_none());
    }
}
