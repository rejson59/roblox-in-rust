#![forbid(unsafe_code)]

//! `rustblox-client` — the RustBlox application.
//!
//! ```text
//! rustblox-client                                  # the client, with the places it can find
//! rustblox-client --place examples/showcase.rbxlx  # open a place straight away
//! rustblox-client --still --place a.rbxlx          # one frame as text, then exit
//! ROBLOSECURITY=<cookie> rustblox-client           # sign in
//! ```
//!
//! What this is: the Roblox client rewritten in Rust — the same job the official client does,
//! implemented against the public side of Roblox. It reads the real place file formats, draws
//! every shape the engine draws, and talks to the same Web API the website does.
//!
//! What it cannot be: a drop-in replacement for the *live game session*. Joining a server means
//! speaking the client↔server protocol, which is proprietary, encrypted, actively obfuscated and
//! against the terms of service to reverse-engineer. That is stated plainly here and in the
//! README instead of being pretended away with a stub.

mod app;
mod places;
mod terminal;
mod view;

use std::io::Write;

use app::{App, Command, Screen};
use terminal::Terminal;

const HELP: &str = "\
RustBlox client — the Roblox client, rewritten in Rust

Usage: rustblox-client [flags]

Flags
  --place <file>          open a .rbxlx/.rbxl straight away
  --cookie <value>        .ROBLOSECURITY cookie (default: $ROBLOSECURITY)
  --still                 print one frame and exit (used by CI and screenshots)
  --columns <n>           width for --still (default: 100)
  --rows <n>              height for --still (default: 32)
  --screen <name>         which screen --still draws: home, places, games, account, help
  --help                  this text
  --version               the version

Keys
  ↑ ↓ ← →                 move, orbit the camera
  Enter                   choose
  + / -                   zoom
  t / l                   toggle texture / shading
  r                       reset the camera
  q                       back, or quit from the home screen
";

/// The parsed command line.
struct Options {
    place: Option<String>,
    cookie: Option<String>,
    still: bool,
    columns: u32,
    rows: u32,
    screen: String,
}

fn main() {
    if let Err(error) = run() {
        eprintln!("error: {}", error);
        std::process::exit(1);
    }
}

fn run() -> rustblox_core::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let options = match parse(&args) {
        Ok(Some(options)) => options,
        Ok(None) => {
            println!("{}", HELP);
            return Ok(());
        }
        Err(error) => {
            eprintln!("error: {}", error);
            eprintln!();
            println!("{}", HELP);
            std::process::exit(2);
        }
    };

    if options.still {
        return run_still(&options);
    }
    run_interactive(&options)
}

fn parse(args: &[String]) -> Result<Option<Options>, String> {
    let mut options = Options {
        place: None,
        cookie: std::env::var("ROBLOSECURITY").ok(),
        still: false,
        columns: 100,
        rows: 32,
        screen: "home".to_string(),
    };
    let mut index = 0;
    while index < args.len() {
        let argument = args[index].as_str();
        let (name, inline) = match argument.split_once('=') {
            Some((name, value)) => (name, Some(value.to_string())),
            None => (argument, None),
        };
        let mut value = |name: &str| -> Result<String, String> {
            if let Some(value) = inline.clone() {
                return Ok(value);
            }
            index += 1;
            args.get(index)
                .cloned()
                .ok_or_else(|| format!("{} needs a value", name))
        };
        match name {
            "--help" | "-h" => return Ok(None),
            "--version" | "-V" => {
                println!("RustBlox client {}", env!("CARGO_PKG_VERSION"));
                std::process::exit(0);
            }
            "--still" => options.still = true,
            "--place" => options.place = Some(value("--place")?),
            "--cookie" => options.cookie = Some(value("--cookie")?),
            "--columns" => {
                options.columns = value("--columns")?
                    .parse()
                    .map_err(|_| "--columns needs a number".to_string())?
            }
            "--rows" => {
                options.rows = value("--rows")?
                    .parse()
                    .map_err(|_| "--rows needs a number".to_string())?
            }
            "--screen" => options.screen = value("--screen")?,
            other => return Err(format!("unknown flag {:?}", other)),
        }
        index += 1;
    }
    Ok(Some(options))
}

/// Builds the app for either mode, loading `--place` if one was given.
fn build(options: &Options, columns: u32, rows: u32) -> App {
    let mut app = App::new(options.cookie.clone(), columns, rows);
    if let Some(path) = &options.place {
        let name = path
            .rsplit('/')
            .next()
            .unwrap_or(path.as_str())
            .trim_end_matches(".rbxlx")
            .trim_end_matches(".rbxl")
            .to_string();
        app.push_place(name, path.clone());
        app.selected = 0;
        app.screen = Screen::Place;
        app.open_selected();
    }
    app
}

/// `--still`: one frame as text, no raw mode, no event loop.
fn run_still(options: &Options) -> rustblox_core::Result<()> {
    let mut app = build(options, options.columns.max(40), options.rows.max(12));
    app.screen = match options.screen.as_str() {
        "places" => Screen::Places,
        "games" => Screen::Games,
        "account" => Screen::Account,
        "help" => Screen::Help,
        "home" => Screen::Home,
        _ => {
            if options.place.is_some() {
                Screen::Place
            } else {
                Screen::Home
            }
        }
    };
    if app.screen == Screen::Places {
        // Load the selected place so the list shows real numbers.
        let index = app.selected;
        if let Some(place) = app.places.get_mut(index) {
            place.ensure_loaded();
        }
    }
    let text = view::frame(&mut app);
    print!("{}", text);
    println!("\x1b[0m");
    Ok(())
}

/// The interactive client.
fn run_interactive(options: &Options) -> rustblox_core::Result<()> {
    let (columns, rows) = terminal::size();
    let mut app = build(options, columns, rows);
    app.start_account_fetch();

    let mut terminal = Terminal::attach()?;
    if !terminal.is_raw() {
        app.status = "raw mode unavailable (no stty) — press Enter after each key".to_string();
    }
    let mut previous_size = (columns, rows);

    loop {
        let (columns, rows) = terminal::size();
        if (columns, rows) != previous_size {
            app.columns = columns;
            app.rows = rows;
            previous_size = (columns, rows);
        }

        app.poll();
        let started = std::time::Instant::now();
        let text = view::frame(&mut app);
        app.frame_ms = started.elapsed().as_millis();

        let mut stdout = std::io::stdout();
        stdout.write_all(text.as_bytes())?;
        stdout.write_all(b"\x1b[0m")?;
        stdout.flush()?;

        let keys = terminal::read_keys()?;
        for key in keys {
            match app.handle(key) {
                Command::Quit => return finish(&mut terminal, &app),
                Command::FetchGames => app.start_games_fetch(),
                Command::None => {}
            }
        }

        if !app.running {
            return finish(&mut terminal, &app);
        }
    }
}

fn finish(terminal: &mut Terminal, app: &App) -> rustblox_core::Result<()> {
    // Leave the alternate screen first, or the parting line would be erased with it.
    terminal.restore();
    println!(
        "RustBlox client {} — {} places, {}.",
        env!("CARGO_PKG_VERSION"),
        app.places.len(),
        app.account_line()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    #[test]
    fn parses_every_flag() {
        let args = strings(&[
            "--place",
            "a.rbxlx",
            "--cookie=abc",
            "--still",
            "--columns",
            "120",
            "--rows=40",
            "--screen",
            "help",
        ]);
        let options = parse(&args).unwrap().unwrap();
        assert_eq!(options.place.as_deref(), Some("a.rbxlx"));
        assert_eq!(options.cookie.as_deref(), Some("abc"));
        assert!(options.still);
        assert_eq!(options.columns, 120);
        assert_eq!(options.rows, 40);
        assert_eq!(options.screen, "help");
    }

    #[test]
    fn help_and_bad_input_are_reported() {
        assert!(parse(&strings(&["--help"])).unwrap().is_none());
        assert!(parse(&strings(&["--nope"])).is_err());
        assert!(parse(&strings(&["--columns"])).is_err());
        assert!(parse(&strings(&["--columns", "wide"])).is_err());
    }

    #[test]
    fn the_cookie_defaults_to_the_environment() {
        std::env::set_var("ROBLOSECURITY", "from-env");
        let options = parse(&[]).unwrap().unwrap();
        assert_eq!(options.cookie.as_deref(), Some("from-env"));
        std::env::remove_var("ROBLOSECURITY");
    }

    #[test]
    fn a_still_frame_has_the_requested_size() {
        let options = Options {
            place: None,
            cookie: None,
            still: true,
            columns: 60,
            rows: 20,
            screen: "home".to_string(),
        };
        let mut app = build(&options, 60, 20);
        let text = view::frame(&mut app);
        assert_eq!(text.trim_end_matches('\n').lines().count(), 20);
        assert!(text.contains("RustBlox"));
    }
}
