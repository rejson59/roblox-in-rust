//! Drawing a frame: the header, the screen body, the footer and the viewport.
//!
//! A frame is a `String` of escape sequences, so it can be compared in tests, printed by the
//! event loop or dumped by `--still` in CI. Everything is laid out to fit the terminal exactly:
//! lines are padded or truncated to `app.columns`, and the body is padded to `app.rows - 2`
//! lines so the layout never jumps between screens.

use crate::app::{App, Screen, MENU};
use crate::places::PlaceEntry;
use crate::terminal::Key;
use rustblox_render::{render, to_halfblocks};

/// The accent colour of the client (Roblox red).
const ACCENT: (u8, u8, u8) = (226, 61, 61);
/// Dim text.
const DIM: (u8, u8, u8) = (130, 138, 148);
/// Normal text.
const TEXT: (u8, u8, u8) = (222, 226, 232);

/// Builds a complete frame.
pub fn frame(app: &mut App) -> String {
    let mut output = String::with_capacity(64 * 1024);
    output.push_str("\x1b[H");
    output.push_str(&header(app));
    output.push('\n');
    output.push_str(&body(app));
    output.push_str(&footer(app));
    // Erase anything left over from a larger previous frame.
    output.push_str("\x1b[J");
    output
}

/// The top line: wordmark on the left, account and size on the right.
fn header(app: &App) -> String {
    let left = format!("{}  {}", paint("RustBlox", ACCENT), paint("client", DIM));
    let right = format!(
        "{}  {}",
        paint(&app.account_line(), TEXT),
        paint(&format!("{}×{}", app.columns, app.rows), DIM)
    );
    let width = app.columns as usize;
    let padding = width.saturating_sub(visible_width(&left) + visible_width(&right));
    let text = if padding > 0 {
        format!("{}{}{}", left, " ".repeat(padding), right)
    } else {
        left
    };
    format!("{}{}", text, paint(&format!("\n{}", "─".repeat(width.max(1))), DIM))
}

/// The screen-specific part.
fn body(app: &mut App) -> String {
    let lines = match app.screen {
        Screen::Home => home_lines(app),
        Screen::Places => places_lines(app),
        Screen::Games => games_lines(app),
        Screen::Account => account_lines(app),
        Screen::Help => help_lines(),
        Screen::Place => return place_body(app),
    };
    let rows = app.rows as usize;
    // Two header lines, two footer lines.
    let body_rows = rows.saturating_sub(4).max(1);
    let mut output = String::new();
    for index in 0..body_rows {
        let line = lines.get(index).map(|text| text.as_str()).unwrap_or("");
        output.push_str(&fit(line, app.columns as usize));
        output.push('\n');
    }
    output
}

fn home_lines(app: &App) -> Vec<String> {
    let mut lines = Vec::new();
    lines.push(String::new());
    lines.push(fit_centre(&paint("RustBlox 0.2", ACCENT), app.columns as usize));
    lines.push(fit_centre(
        &paint(
            "the Roblox client, rewritten in Rust — no Electron, no web view, no dependencies",
            DIM,
        ),
        app.columns as usize,
    ));
    lines.push(String::new());
    for (index, entry) in MENU.iter().enumerate() {
        let selected = index == app.menu_index;
        let marker = if selected { paint("▸", ACCENT) } else { " ".to_string() };
        let label = if selected {
            paint(entry, ACCENT)
        } else {
            paint(entry, TEXT)
        };
        lines.push(format!("   {} {}", marker, label));
    }
    lines.push(String::new());
    let place_count = app.places.len();
    lines.push(format!(
        "   {}",
        paint(
            &format!(
                "{} place{} on disk · {} · {} ms/frame",
                place_count,
                if place_count == 1 { "" } else { "s" },
                app.account_line(),
                app.frame_ms
            ),
            DIM
        )
    ));
    lines
}

fn places_lines(app: &App) -> Vec<String> {
    let mut lines = vec![
        String::new(),
        format!("   {}", paint("Places on this machine", ACCENT)),
        String::new(),
    ];
    if app.places.is_empty() {
        lines.push(format!(
            "   {}",
            paint("nothing found — run the client with --place <file>", DIM)
        ));
        return lines;
    }
    for (index, place) in app.places.iter().enumerate() {
        let selected = index == app.selected;
        let marker = if selected { paint("▸", ACCENT) } else { " ".to_string() };
        let color = if selected { ACCENT } else { TEXT };
        let label = format!("{:<22}", place.name);
        lines.push(format!(
            "   {} {} {}",
            marker,
            paint(&label, color),
            paint(&place.summary(), DIM)
        ));
    }
    lines
}

fn place_body(app: &mut App) -> String {
    let columns = app.columns.max(8);
    let body_rows = (app.rows.saturating_sub(4)).max(2) as usize;
    let viewport_rows = body_rows - 1;
    // Two pixels per character column and four per character row, which the half-block
    // renderer turns back into exactly `columns × viewport_rows` characters.
    let width = (columns * 2).clamp(16, 1920);
    let height = ((viewport_rows as u32) * 4).clamp(8, 1080);

    let name = app
        .places
        .get(app.selected)
        .map(|place| place.name.clone())
        .unwrap_or_default();
    let error = app.place_error();
    let counts = app
        .places
        .get(app.selected)
        .and_then(|place| place.scene())
        .map(|scene| (scene.part_count, scene.triangle_count()));

    let mut lines: Vec<String> = Vec::new();
    if let Some(options) = app.render_options(width, height) {
        if let Some(scene) = app.places.get(app.selected).and_then(|place| place.scene()) {
            let image = render(scene, &options);
            lines = to_halfblocks(&image, columns)
                .lines()
                .map(|line| line.to_string())
                .collect();
        }
    }
    lines.resize(viewport_rows, String::new());
    lines.truncate(viewport_rows);

    let caption = match (counts, &error) {
        (Some((parts, triangles)), _) => format!(
            "{} · {} parts · {} triangles · yaw {:.0}° pitch {:.0}° {}{}",
            name,
            parts,
            triangles,
            app.orbit.yaw,
            app.orbit.pitch,
            if app.orbit.shading { "shaded" } else { "flat" },
            if app.orbit.textured { " · textured" } else { "" }
        ),
        (None, Some(error)) => format!("cannot open the place: {}", error),
        (None, None) => "loading…".to_string(),
    };
    lines.push(fit(&format!("  {}", paint(&caption, DIM)), columns as usize));

    let mut output = String::new();
    for line in lines {
        output.push_str(&line);
        output.push('\n');
    }
    output
}

fn games_lines(app: &App) -> Vec<String> {
    let mut lines = vec![
        String::new(),
        format!("   {}", paint("Popular experiences (Web API)", ACCENT)),
        String::new(),
    ];
    if app.games_loading {
        lines.push(format!("   {}", paint("loading…", DIM)));
    } else if let Some(error) = &app.games_error {
        lines.push(format!("   {}", paint(&truncate(error, app.columns.saturating_sub(6) as usize), DIM)));
        lines.push(String::new());
        lines.push(format!(
            "   {}",
            paint(
                "RustBlox reads the same public endpoints the website uses; if they are blocked",
                DIM
            )
        ));
        lines.push(format!(
            "   {}",
            paint("or rate-limited the list stays empty. Local places still work.", DIM)
        ));
    } else if app.games.is_empty() {
        lines.push(format!(
            "   {}",
            paint("press r to load the list (needs network access)", DIM)
        ));
    } else {
        for (index, game) in app.games.iter().enumerate() {
            lines.push(format!(
                "   {:>2}. {:<34} {:<18} {} playing",
                index + 1,
                truncate(&game.name, 34),
                truncate(&game.creator, 18),
                game.playing
            ));
        }
        lines.push(String::new());
        lines.push(format!(
            "   {}",
            paint(
                "pressing Enter on a game would start the engine in Roblox; RustBlox cannot join a",
                DIM
            )
        ));
        lines.push(format!(
            "   {}",
            paint("live server, because that protocol is proprietary and encrypted.", DIM)
        ));
    }
    lines
}

fn account_lines(app: &App) -> Vec<String> {
    vec![
        String::new(),
        format!("   {}", paint("Account", ACCENT)),
        String::new(),
        format!("   {}", paint(&format!("signed in as: {}", app.account_line()), TEXT)),
        String::new(),
        format!(
            "   {}",
            paint("Roblox signs you in with a .ROBLOSECURITY cookie. RustBlox never asks for", DIM)
        ),
        format!(
            "   {}",
            paint("your password: sign in on roblox.com in a browser, copy the cookie and run", DIM)
        ),
        format!(
            "   {}",
            paint("    ROBLOSECURITY=<value> rustblox-client", TEXT)
        ),
        String::new(),
        format!(
            "   {}",
            paint("The client only reads public Web API endpoints: profile, friends, games.", DIM)
        ),
        String::new(),
        format!(
            "   {}",
            paint(
                "Third-party clients are not officially supported by Roblox; use your account",
                DIM
            )
        ),
        format!("   {}", paint("at your own risk.", DIM)),
    ]
}

fn help_lines() -> Vec<String> {
    let bindings: [(Key, &str); 12] = [
        (Key::Up, "move up / raise the camera"),
        (Key::Down, "move down / lower the camera"),
        (Key::Left, "orbit left"),
        (Key::Right, "orbit right"),
        (Key::Enter, "choose"),
        (Key::Escape, "go back"),
        (Key::Char('+'), "zoom in"),
        (Key::Char('-'), "zoom out"),
        (Key::Char('t'), "toggle the texture"),
        (Key::Char('l'), "toggle shading"),
        (Key::Char('r'), "reset the camera"),
        (Key::Char('q'), "back / quit"),
    ];
    let mut lines = vec![
        String::new(),
        format!("   {}", paint("Keys", ACCENT)),
        String::new(),
    ];
    for (key, description) in bindings {
        lines.push(format!("     {:<10} {}", key_name(key), description));
    }
    lines.push(String::new());
    lines.push(format!("   {}", paint("What is real here", ACCENT)));
    lines.push(String::new());
    lines.push(format!(
        "   {}",
        paint("place files (.rbxlx/.rbxl), geometry for every PartType, textures,", TEXT)
    ));
    lines.push(format!(
        "   {}",
        paint("the software renderer, the Web API, this client.", TEXT)
    ));
    lines.push(format!(
        "   {}",
        paint("Not: meshes, terrain, physics, Luau, or joining a live server.", DIM)
    ));
    lines
}

fn key_name(key: Key) -> &'static str {
    match key {
        Key::Up => "↑",
        Key::Down => "↓",
        Key::Left => "←",
        Key::Right => "→",
        Key::Enter => "Enter",
        Key::Escape => "Esc",
        Key::Char('+') => "+",
        Key::Char('-') => "-",
        Key::Char('t') => "t",
        Key::Char('l') => "l",
        Key::Char('r') => "r",
        Key::Char('q') => "q",
        _ => "?",
    }
}

/// The bottom two lines: what the keys do here, and the status message.
fn footer(app: &App) -> String {
    let hints = match app.screen {
        Screen::Home => "↑↓ choose · Enter open · q quit",
        Screen::Places => "↑↓ choose · Enter open · q back",
        Screen::Place => "arrows orbit · +/- zoom · t texture · q back",
        Screen::Games => "r reload · q back",
        Screen::Account | Screen::Help => "q back",
    };
    let width = app.columns as usize;
    format!(
        "{}\n{}",
        fit(&format!("  {}", paint(hints, DIM)), width),
        fit(&format!("  {}", paint(&app.status, TEXT)), width)
    )
}

/// Applies a foreground colour.
pub fn paint(text: &str, color: (u8, u8, u8)) -> String {
    let (r, g, b) = color;
    format!("\x1b[38;2;{};{};{}m{}\x1b[0m", r, g, b, text)
}

/// Pads or truncates a line to `width` visible characters.
pub fn fit(text: &str, width: usize) -> String {
    let visible = visible_width(text);
    if visible > width {
        let mut clipped = String::with_capacity(width);
        let mut count = 0;
        let mut in_escape = false;
        for character in text.chars() {
            if character == '\x1b' {
                in_escape = true;
            }
            if in_escape {
                clipped.push(character);
                if character == 'm' {
                    in_escape = false;
                }
                continue;
            }
            if count == width {
                break;
            }
            clipped.push(character);
            count += 1;
        }
        clipped.push_str("\x1b[0m");
        return clipped;
    }
    format!("{}{}", text, " ".repeat(width - visible))
}

fn fit_centre(text: &str, width: usize) -> String {
    let visible = visible_width(text);
    if visible >= width {
        return fit(text, width);
    }
    let padding = (width - visible) / 2;
    format!("{}{}", " ".repeat(padding), fit(text, width - padding))
}

/// Counts characters, skipping ANSI escape sequences.
pub fn visible_width(text: &str) -> usize {
    let mut count = 0;
    let mut in_escape = false;
    for character in text.chars() {
        if character == '\x1b' {
            in_escape = true;
            continue;
        }
        if in_escape {
            if character == 'm' {
                in_escape = false;
            }
            continue;
        }
        count += 1;
    }
    count
}

fn truncate(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_string();
    }
    let mut clipped: String = text.chars().take(limit.saturating_sub(1)).collect();
    clipped.push('…');
    clipped
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;

    fn app(screen: Screen) -> App {
        let mut app = App::new(None, 80, 24);
        app.places = vec![PlaceEntry::new("ghost", "no-such-file.rbxlx")];
        app.screen = screen;
        app
    }

    #[test]
    fn the_home_screen_shows_the_menu_and_the_wordmark() {
        let app = app(Screen::Home);
        let text = frame(&app);
        assert!(text.contains("RustBlox"));
        for entry in MENU {
            assert!(text.contains(entry), "missing {}", entry);
        }
    }

    #[test]
    fn every_frame_is_exactly_the_terminal_size() {
        for screen in [
            Screen::Home,
            Screen::Places,
            Screen::Games,
            Screen::Account,
            Screen::Help,
        ] {
            let app = app(screen);
            let text = frame(&app);
            let lines: Vec<&str> = text.trim_end_matches('\n').split('\n').collect();
            // Header, then `rows - 2` body lines, then two footer lines.
            assert_eq!(lines.len(), 24, "{:?} had {} lines", screen, lines.len());
            for line in &lines {
                assert!(
                    visible_width(line) <= 80,
                    "{:?} line is {} wide: {:?}",
                    screen,
                    visible_width(line),
                    line
                );
            }
        }
    }

    #[test]
    fn the_place_screen_paints_a_viewport_or_an_explanation() {
        let app = app(Screen::Place);
        let text = frame(&app);
        assert!(text.contains("cannot open the place"), "{}", text);
    }

    #[test]
    fn fitting_keeps_escape_sequences_intact() {
        let painted = paint("abcdef", ACCENT);
        let fitted = fit(&painted, 3);
        assert_eq!(visible_width(&fitted), 3);
        assert!(fitted.contains("\x1b[38;2;226;61;61m"));
        assert!(fitted.ends_with("\x1b[0m"));
        let padded = fit("ab", 5);
        assert_eq!(visible_width(&padded), 5);
    }

    #[test]
    fn escaping_is_not_counted_as_text() {
        assert_eq!(visible_width(&paint("hi", DIM)), 2);
        assert_eq!(visible_width("plain"), 5);
    }

    #[test]
    fn long_names_are_truncated_with_an_ellipsis() {
        assert_eq!(truncate("abcdef", 4), "abc…");
        assert_eq!(truncate("abc", 4), "abc");
    }
}
