#![forbid(unsafe_code)]

//! `rustblox` — the command line front end.
//!
//! ```text
//! rustblox info    examples/baseplate.rbxlx
//! rustblox tree    examples/baseplate.rbxlx --depth 2
//! rustblox props   examples/baseplate.rbxlx Workspace/Baseplate
//! rustblox render  examples/baseplate.rbxlx --out baseplate.png --width 1600 --height 900
//! rustblox render  examples/showcase.rbxlx --ansi --columns 100
//! rustblox obj     examples/baseplate.rbxlx --out baseplate.obj
//! rustblox convert examples/baseplate.rbxlx --out baseplate.rbxl
//! rustblox api     whoami --cookie "$ROBLOSECURITY"
//! ```

mod args;

use args::Args;
use rustblox_api::{Client, Json};
use rustblox_core::{Aabb, Camera, Color3, Error, Instance, Result, Vector3};
use rustblox_rbx::Format;
use rustblox_render::{
    export_obj, render, render_to_png, to_halfblocks, RenderOptions, Scene, Texture,
};
use std::collections::BTreeMap;

const HELP: &str = "\
RustBlox — place files and Roblox APIs from the command line

Usage: rustblox <command> [arguments] [flags]

Place files
  info <file>                    summarise a .rbxlx/.rbxmx/.rbxl/.rbxm file
  tree <file> [--depth N]        print the instance tree
  props <file> <path>            print one instance's properties
  render <file> --out <png>      render the place to an image
  render <file> --ansi           render the place straight into the terminal
  obj <file> --out <obj>         export the geometry as Wavefront OBJ
  convert <file> --out <file>    rewrite a place as XML or binary
  colors                         list the BrickColor palette RustBlox knows

Render flags
  --width 1280 --height 720      image size in pixels
  --fov 70                       vertical field of view, degrees
  --yaw 45 --pitch 30            camera angle around the place
  --distance 200                 orbit distance (default: fit the whole place)
  --camera x,y,z --look x,y,z    explicit camera position and target
  --no-shading                   flat colours, no directional light
  --texture <png>                multiply a texture into every part
  --checker                      built-in checkerboard texture, no file needed
  --studs-per-tile 1             how many studs one texture tile spans
  --columns 100                  width of --ansi output, in characters

Roblox APIs
  api whoami --cookie <value>    the account a .ROBLOSECURITY cookie belongs to
  api user <id>                  profile of a user
  api name <username>            profile of a user, by username
  api game <universeId>          game details
  api servers <universeId>       public servers of a game
  api thumbnail <userId>         avatar headshot URL
  api datastore --universe N --store S --key K   read an Open Cloud DataStore entry
  api message --universe N --topic T --message M publish a Messaging Service message

Global flags
  --cookie <value>               or the ROBLOSECURITY environment variable
  --api-key <value>              or the ROBLOX_API_KEY environment variable
  --help, --version

Examples
  cargo run -p rustblox-cli -- render examples/baseplate.rbxlx --out shot.png
  cargo run -p rustblox-cli -- render examples/showcase.rbxlx --ansi --columns 100
  cargo run -p rustblox-cli -- api whoami --cookie \"$ROBLOSECURITY\"
";

/// Flags that never take a value.
const SWITCHES: &[&str] = &["no-shading", "help", "version", "json", "ansi", "checker"];

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match run(&arguments) {
        Ok(()) => {}
        Err(error) => {
            eprintln!("error: {}", error);
            std::process::exit(1);
        }
    }
}

fn run(arguments: &[String]) -> Result<()> {
    let args = Args::parse(arguments, SWITCHES)?;
    let command = match args.at(0) {
        Some(command) => command,
        None => {
            println!("{}", HELP);
            return Ok(());
        }
    };

    match command {
        "help" | "--help" => println!("{}", HELP),
        "version" | "--version" => println!("RustBlox {}", env!("CARGO_PKG_VERSION")),
        "info" => command_info(&args)?,
        "tree" => command_tree(&args)?,
        "props" => command_props(&args)?,
        "render" => command_render(&args)?,
        "obj" => command_obj(&args)?,
        "convert" => command_convert(&args)?,
        "colors" => command_colors(),
        "api" => command_api(&args)?,
        other => {
            return Err(Error::new(format!("unknown command {:?}; try `rustblox help`", other)))
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------
// Place file commands
// ---------------------------------------------------------------------------------------

fn load_place(path: &str) -> Result<Instance> {
    rustblox_rbx::load(path)
}

fn format_label(format: Option<Format>) -> &'static str {
    match format {
        Some(Format::PlaceXml) => "XML place (.rbxlx)",
        Some(Format::ModelXml) => "XML model (.rbxmx)",
        Some(Format::PlaceBinary) => "binary place (.rbxl)",
        Some(Format::ModelBinary) => "binary model (.rbxm)",
        None => "unknown",
    }
}

fn class_histogram(tree: &Instance) -> Vec<(String, usize)> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    tree.walk(&mut |instance: &Instance, _depth: usize| {
        *counts.entry(instance.class_name.clone()).or_insert(0) += 1;
    });
    let mut list: Vec<(String, usize)> = counts.into_iter().collect();
    list.sort_by(|left, right| right.1.cmp(&left.1).then(left.0.cmp(&right.0)));
    list
}

fn command_info(args: &Args) -> Result<()> {
    let path = args.require_at(1, "a place file (.rbxlx, .rbxmx, .rbxl or .rbxm)")?;
    let bytes = std::fs::read(path)?;
    let format = Format::from_path(path).or_else(|| Format::from_bytes(&bytes));
    let tree = load_place(path)?;
    let scene = Scene::from_instance(&tree);

    println!("{:<11}{}", "file", path);
    println!("{:<11}{}", "format", format_label(format));
    println!("{:<11}{} bytes", "size", bytes.len());
    println!("{:<11}{} instances, depth {}", "tree", tree.count(), tree.depth());
    if !tree.children.is_empty() {
        let services: Vec<&str> =
            tree.children.iter().map(|child| child.name.as_str()).collect();
        println!("{:<11}{}", "services", services.join(", "));
    }
    println!(
        "{:<11}{} parts ({} drawn, {} invisible, {} skipped), {} triangles",
        "geometry",
        scene.part_count + scene.hidden_count + scene.skipped_count,
        scene.part_count,
        scene.hidden_count,
        scene.skipped_count,
        scene.triangle_count()
    );
    if !scene.shape_counts.is_empty() {
        let shapes: Vec<String> = scene
            .shape_counts
            .iter()
            .map(|(shape, count)| format!("{} {}", shape, count))
            .collect();
        println!("{:<11}{}", "shapes", shapes.join(", "));
    }
    if !scene.bounds.is_empty() {
        println!(
            "{:<11}({}) .. ({})",
            "bounds", scene.bounds.min, scene.bounds.max
        );
    }
    println!("{:<11}", "classes");
    for (class_name, count) in class_histogram(&tree) {
        println!("              {:<20} {}", class_name, count);
    }
    Ok(())
}

fn command_tree(args: &Args) -> Result<()> {
    let path = args.require_at(1, "a place file")?;
    let tree = load_place(path)?;
    let max_depth = match args.integer("depth")? {
        Some(depth) => depth as usize,
        None => usize::MAX,
    };
    tree.walk(&mut |instance: &Instance, depth: usize| {
        if depth > max_depth {
            return;
        }
        let marker = if instance.children.is_empty() { "-" } else { "+" };
        println!(
            "{}{} {} [{}]",
            "  ".repeat(depth),
            marker,
            instance.name,
            instance.class_name
        );
    });
    Ok(())
}

/// Resolves `Workspace/Baseplate` style paths; a segment may match a name or a class name.
fn find_by_path<'a>(tree: &'a Instance, path: &str) -> Option<&'a Instance> {
    let mut current = tree;
    for segment in path.split('/').filter(|segment| !segment.is_empty()) {
        if segment == current.name || segment == current.class_name {
            continue;
        }
        current = current
            .children
            .iter()
            .find(|child| child.name == segment || child.class_name == segment)?;
    }
    Some(current)
}

fn command_props(args: &Args) -> Result<()> {
    let path = args.require_at(1, "a place file")?;
    let instance_path = args.require_at(2, "an instance path, e.g. Workspace/Baseplate")?;
    let tree = load_place(path)?;
    let instance = find_by_path(&tree, instance_path)
        .ok_or_else(|| Error::new(format!("no instance at {:?}", instance_path)))?;

    println!("{} \"{}\"", instance.class_name, instance.name);
    println!("{:<28}{}", "Name", instance.name);
    println!("{:<28}{}", "ClassName", instance.class_name);
    for (key, value) in &instance.properties {
        println!("{:<28}{}  ({})", key, value.render(), value.type_name());
    }
    println!();
    println!("{} children", instance.children.len());
    Ok(())
}

fn command_render(args: &Args) -> Result<()> {
    let path = args.require_at(1, "a place file")?;
    let terminal = args.has("ansi");
    if !terminal && args.flag("out").is_none() {
        return Err(Error::new(
            "render needs --out <file.png>, or --ansi to draw into the terminal",
        ));
    }
    let default_width = if terminal { 480 } else { 1280 };
    let default_height = if terminal { 240 } else { 720 };
    let width = args.integer("width")?.unwrap_or(default_width).clamp(16, 8192);
    let height = args.integer("height")?.unwrap_or(default_height).clamp(16, 8192);
    let fov = args.number("fov")?.unwrap_or(70.0).clamp(5.0, 170.0);
    let yaw = args.number("yaw")?.unwrap_or(45.0);
    let pitch = args.number("pitch")?.unwrap_or(30.0);

    let studs_per_tile = args
        .number("studs-per-tile")?
        .unwrap_or(rustblox_render::scene::DEFAULT_STUDS_PER_TILE)
        .clamp(0.01, 4096.0);
    let tree = load_place(path)?;
    let scene = Scene::from_instance_with(&tree, studs_per_tile);
    if scene.is_empty() {
        eprintln!("warning: the place has no drawable parts; writing the sky gradient");
    }

    let texture = match (args.flag("texture"), args.has("checker")) {
        (Some(texture_path), _) => {
            let bytes = std::fs::read(texture_path)?;
            Some(Texture::decode_png(&bytes)?)
        }
        (None, true) => Some(Texture::checker(
            64,
            8,
            Color3::from_rgb(235, 235, 235),
            Color3::from_rgb(120, 124, 130),
        )),
        (None, false) => None,
    };

    let aspect = width as f32 / height as f32;
    let camera = match (args.flag("camera"), args.flag("look")) {
        (Some(position), Some(target)) => {
            Camera::new(Vector3::parse(position)?, Vector3::parse(target)?, fov)
        }
        (Some(position), None) => {
            Camera::new(Vector3::parse(position)?, scene.bounds.center(), fov)
        }
        _ => {
            let bounds = if scene.bounds.is_empty() {
                Aabb::from_center_size(Vector3::ZERO, Vector3::splat(20.0))
            } else {
                scene.bounds
            };
            match args.number("distance")? {
                Some(distance) => {
                    let mut camera = Camera::orbit(bounds.center(), yaw, pitch, distance);
                    camera.fov_y_degrees = fov;
                    camera
                }
                None => Camera::framing_orbit(&bounds, yaw, pitch, aspect, fov),
            }
        }
    };

    let options = RenderOptions {
        camera,
        width,
        height,
        shading: !args.has("no-shading"),
        texture,
        ..RenderOptions::default()
    };

    let started = std::time::Instant::now();
    if terminal {
        let columns = args.integer("columns")?.unwrap_or(100).clamp(8, 400);
        let image = render(&scene, &options);
        print!("{}", to_halfblocks(&image, columns));
        println!(
            "{}x{}, {} triangles from {} parts, {} ms",
            width,
            height,
            scene.triangle_count(),
            scene.part_count,
            started.elapsed().as_millis()
        );
        return Ok(());
    }

    let output = args.require("out")?;
    let png = render_to_png(&scene, &options)?;
    std::fs::write(output, &png)?;
    println!(
        "wrote {} ({}x{}, {} triangles from {} parts, camera at {}) in {} ms",
        output,
        width,
        height,
        scene.triangle_count(),
        scene.part_count,
        camera.position,
        started.elapsed().as_millis()
    );
    Ok(())
}

fn command_obj(args: &Args) -> Result<()> {
    let path = args.require_at(1, "a place file")?;
    let output = args.require("out")?;
    let tree = load_place(path)?;
    let scene = Scene::from_instance(&tree);
    std::fs::write(output, export_obj(&scene))?;
    println!(
        "wrote {} ({} triangles, {} parts)",
        output,
        scene.triangle_count(),
        scene.part_count
    );
    Ok(())
}

fn command_convert(args: &Args) -> Result<()> {
    let path = args.require_at(1, "a place file")?;
    let output = args.require("out")?;
    let tree = load_place(path)?;
    let wants_xml = Format::from_path(output).map(|format| format.is_xml()).unwrap_or(true);
    if wants_xml {
        std::fs::write(output, rustblox_rbx::save_xml(&tree))?;
    } else {
        std::fs::write(output, rustblox_rbx::save_binary(&tree)?)?;
    }
    println!("wrote {} ({} instances)", output, tree.count());
    Ok(())
}

fn command_colors() {
    println!("{:<8}{:<24}{}", "number", "name", "colour");
    for (number, name) in rustblox_core::BrickColor::all() {
        let colour = rustblox_core::BrickColor::new(number).color3();
        println!("{:<8}{:<24}#{}", number, name, colour.to_hex());
    }
    println!();
    println!("{} palette entries; unknown numbers fall back to medium stone grey.", rustblox_core::BrickColor::known_count());
}

// ---------------------------------------------------------------------------------------
// API commands
// ---------------------------------------------------------------------------------------

fn build_client(args: &Args) -> Client {
    let mut client = Client::new();
    let cookie = args
        .flag("cookie")
        .map(|value| value.to_string())
        .or_else(|| std::env::var("ROBLOSECURITY").ok());
    if let Some(cookie) = cookie {
        if !cookie.is_empty() {
            client = client.with_cookie(cookie);
        }
    }
    let api_key = args
        .flag("api-key")
        .map(|value| value.to_string())
        .or_else(|| std::env::var("ROBLOX_API_KEY").ok());
    if let Some(api_key) = api_key {
        if !api_key.is_empty() {
            client = client.with_api_key(api_key);
        }
    }
    client
}

fn id_argument(args: &Args, index: usize, flag: &str, what: &str) -> Result<u64> {
    if let Some(id) = args.id(flag)? {
        return Ok(id);
    }
    let text = args.require_at(index, what)?;
    text.trim()
        .parse::<u64>()
        .map_err(|_| Error::new(format!("expected a numeric {} , got {:?}", what, text)))
}

fn command_api(args: &Args) -> Result<()> {
    let subcommand = args.require_at(
        1,
        "an API command: whoami, user, name, game, servers, thumbnail, datastore or message",
    )?;
    let client = build_client(args);

    match subcommand {
        "whoami" => {
            let user = client.authenticated_user()?;
            println!("{}", user.label());
            println!("{:<14}{}", "id", user.id);
            println!("{:<14}{}", "created", user.created);
            if !user.description.is_empty() {
                println!("{:<14}{}", "about", user.description);
            }
        }
        "user" => {
            let id = id_argument(args, 2, "id", "user id")?;
            let user = client.user(id)?;
            println!("{}", user.label());
            println!("{:<14}{}", "id", user.id);
            println!("{:<14}{}", "created", user.created);
            println!("{:<14}{}", "verified", user.verified);
            if !user.description.is_empty() {
                println!("{:<14}{}", "about", user.description);
            }
        }
        "name" => {
            let username = args.require_at(2, "a username")?;
            let user = client.user_by_name(username)?;
            println!("{}", user.label());
            println!("{:<14}{}", "id", user.id);
        }
        "game" => {
            let universe = id_argument(args, 2, "universe", "universe id")?;
            let games = client.games(&[universe])?;
            let game = games
                .first()
                .ok_or_else(|| Error::new(format!("no game with universe id {}", universe)))?;
            println!("{}", game.name);
            println!("{:<14}{}", "universe", game.universe_id);
            println!("{:<14}{}", "root place", game.root_place_id);
            println!("{:<14}{}", "creator", game.creator_name);
            println!("{:<14}{}", "playing", game.playing);
            println!("{:<14}{}", "visits", game.visits);
            println!("{:<14}{}", "max players", game.max_players);
            println!("{:<14}{}", "genre", game.genre);
            println!("{:<14}{}", "updated", game.updated);
        }
        "servers" => {
            let universe = id_argument(args, 2, "universe", "universe id")?;
            let servers = client.public_servers(universe)?;
            println!(
                "{:<38}{:>8}{:>8}{:>8}{:>8}",
                "server", "players", "max", "fps", "ping"
            );
            for server in &servers {
                println!(
                    "{:<38}{:>8}{:>8}{:>8.1}{:>8}",
                    server.id, server.playing, server.max_players, server.fps, server.ping
                );
            }
            println!();
            println!("{} public servers", servers.len());
        }
        "thumbnail" => {
            let id = id_argument(args, 2, "id", "user id")?;
            let size = args.flag_or("size", "420x420");
            let url = client.avatar_headshot_url(id, &size)?;
            println!("{}", url);
        }
        "datastore" => {
            let universe = args.id("universe")?.ok_or_else(|| Error::new("missing --universe"))?;
            let store = args.require("store")?;
            let key = args.require("key")?;
            let value = client.datastore_entry(universe, store, key)?;
            println!("{}", pretty_json(&value, 0));
        }
        "message" => {
            let universe = args.id("universe")?.ok_or_else(|| Error::new("missing --universe"))?;
            let topic = args.require("topic")?;
            let message = args.require("message")?;
            client.publish_message(universe, topic, message)?;
            println!("published {} bytes to topic {:?}", message.len(), topic);
        }
        other => {
            return Err(Error::new(format!(
                "unknown API command {:?}; try `rustblox help`",
                other
            )))
        }
    }
    Ok(())
}

/// Indented JSON output for `api datastore`.
fn pretty_json(value: &Json, indent: usize) -> String {
    let pad = "  ".repeat(indent);
    match value {
        Json::Object(fields) if !fields.is_empty() => {
            let mut output = String::from("{\n");
            for (index, (key, item)) in fields.iter().enumerate() {
                output.push_str(&format!(
                    "{}\"{}\": {}",
                    "  ".repeat(indent + 1),
                    Json::escape(key),
                    pretty_json(item, indent + 1)
                ));
                if index + 1 < fields.len() {
                    output.push(',');
                }
                output.push('\n');
            }
            output.push_str(&format!("{}}}", pad));
            output
        }
        Json::Array(items) if !items.is_empty() => {
            let mut output = String::from("[\n");
            for (index, item) in items.iter().enumerate() {
                output.push_str(&format!(
                    "{}{}",
                    "  ".repeat(indent + 1),
                    pretty_json(item, indent + 1)
                ));
                if index + 1 < items.len() {
                    output.push(',');
                }
                output.push('\n');
            }
            output.push_str(&format!("{}]", pad));
            output
        }
        other => other.render(),
    }
}
