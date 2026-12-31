//! Plays without a window and writes frames as PNG files, to look at what a change does:
//! `cargo run --release -p race-master-client -- --track 3 --drive gold --frames 900 --screenshot
//! shot.png`. A frame is a tick. `--do` plays a script first, for pictures of the editor.

use crate::game::{Game, Options, Press};
use crate::gpu::Gpu;
use race_master_sim::TICK;
use render_engine::glam::Vec2;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;
use winit::keyboard::KeyCode;

/// The command line.
#[derive(Default)]
pub struct Args {
    /// Play so many ticks offscreen instead of opening a window.
    pub frames: Option<u32>,
    pub options: Options,
    /// Press the button of this name before the last frame.
    press: Option<String>,
    /// What somebody does before the frames begin: see [`perform`].
    script: Option<String>,
    /// Where the last frame goes, and with `--every N` every N-th one, numbered.
    screenshot: Option<PathBuf>,
    every: Option<u32>,
    size: Option<(u32, u32)>,
}

/// Frames drawn before a picture: the life of what the wheels throw up.
const FLIES: u32 = 110;

const USAGE: &str = "usage: race-master-client [--track N | --seed N | --code LINK_OR_TEXT | --file FILE] \
    [--level 1-5] [--build new] \
    [--drive bronze|silver|gold|pilot] [--view chase|bonnet|beside|over] \
    [--frames N [--do STEPS] [--press BUTTON] [--screenshot FILE [--every N]] [--size WxH]]";

impl Args {
    pub fn parse(mut args: impl Iterator<Item = String>) -> Result<Self, String> {
        let mut parsed = Self::default();
        let mut named = HashMap::new();
        while let Some(name) = args.next() {
            let value = args.next().ok_or(USAGE)?;
            let number = || value.parse::<u32>().map_err(|_| USAGE.to_owned());
            match name.as_str() {
                "--track" | "--seed" | "--level" => {
                    number()?;
                    named.insert(name[2..].to_owned(), value);
                }
                "--code" => {
                    named.insert("sent".to_owned(), value);
                }
                "--file" => {
                    let text = std::fs::read_to_string(&value);
                    let text = text.map_err(|error| format!("{value}: {error}"))?;
                    named.insert("sent".to_owned(), text);
                }
                "--do" => parsed.script = Some(value),
                "--drive" | "--view" | "--build" => {
                    named.insert(name[2..].to_owned(), value);
                }
                "--frames" => parsed.frames = Some(number()?),
                "--every" => parsed.every = Some(number()?.max(1)),
                "--press" => parsed.press = Some(value),
                "--screenshot" => parsed.screenshot = Some(value.into()),
                "--size" => {
                    let (width, height) = value.split_once('x').ok_or(USAGE)?;
                    let side = |side: &str| side.parse::<u32>().map_err(|_| USAGE.to_owned());
                    parsed.size = Some((side(width)?.max(1), side(height)?.max(1)));
                }
                _ => return Err(USAGE.to_owned()),
            }
        }
        parsed.options = Options::read(|name| named.get(name).cloned());
        Ok(parsed)
    }
}

pub fn run(args: &Args) -> Result<(), String> {
    let (width, height) = args.size.unwrap_or((1280, 720));
    let mut gpu = Gpu::offscreen(width, height)?;
    let kit = crate::kit::read()?;
    let mut game = Game::new(&mut gpu, args.options.clone(), None, false, &kit)?;
    game.leave_gamepads();
    let start = std::time::Instant::now();
    while !game.is_ready() {
        game.prepare(&mut gpu, Duration::from_secs(1));
    }
    println!("ready after {} ms", start.elapsed().as_millis());
    gpu.warm_up();
    if let Some(script) = &args.script {
        let shots = args.screenshot.as_deref();
        perform(&mut gpu, &mut game, script, shots)?;
    }
    let frames = args.frames.unwrap_or(1).max(1);
    let mut drawn = (0_u128, Duration::ZERO);
    for frame in 1..=frames {
        // A hair over a tick, so that every frame plays exactly one. Only pictures are drawn, and
        // the camera follows without them: a software GPU takes long for a frame.
        game.play(&mut gpu, TICK * 1.000_01);
        game.follow();
        let last = frame == frames;
        let ahead = args
            .every
            .map_or(u32::MAX, |every| (every - frame % every) % every)
            .min(frames - frame);
        // What flies in a picture came up in the frames before it.
        if (1..=FLIES).contains(&ahead) && args.screenshot.is_some() {
            game.draw(&mut gpu)?;
        }
        if ahead > 0 {
            continue;
        }
        let begin = std::time::Instant::now();
        game.draw(&mut gpu)?;
        if let Some(button) = args.press.as_ref().filter(|_| last) {
            let at = game.button(button).ok_or("there is no such button")?;
            game.press(&mut gpu, at, Press::Left);
            game.point(Vec2::ZERO);
            game.draw(&mut gpu)?;
        }
        if let Some(path) = &args.screenshot {
            if last {
                write(&gpu, path)?;
            } else {
                let stem = path.file_stem().unwrap_or_default().to_string_lossy();
                write(&gpu, &path.with_file_name(format!("{stem}-{frame:05}.png")))?;
            }
        }
        drawn = (drawn.0 + 1, drawn.1 + begin.elapsed());
    }
    println!(
        "{} pictures, {} µs each\n{}",
        drawn.0,
        drawn.1.as_micros() / drawn.0.max(1),
        game.state(gpu.renderer())
    );
    Ok(())
}

/// Does what the script says, step after step, separated by `;`: `key:Space` (as winit names keys),
/// `hold:ArrowUp,300` (for so many ticks),
/// `press:Drive` (a button of the HUD), `move:640,300`, `click`, `drag:80,0` (turns the view),
/// `wheel:3`, `type:Ring`, `wait:100` (ticks) and `shot:laid`, a picture `NAME-laid.png` beside the
/// screenshot.
fn perform(
    gpu: &mut Gpu,
    game: &mut Game,
    script: &str,
    shots: Option<&Path>,
) -> Result<(), String> {
    let mut pointer = Vec2::ZERO;
    for step in script.split(';').map(str::trim).filter(|s| !s.is_empty()) {
        let (what, how) = step.split_once(':').unwrap_or((step, ""));
        let wrong = || format!("{step:?} is no step");
        let pair = || -> Option<Vec2> {
            let (x, y) = how.split_once(',')?;
            Some(Vec2::new(x.parse().ok()?, y.parse().ok()?))
        };
        let mut ticks = 1;
        match what {
            "key" => {
                let code = serde_json::from_value(how.into()).map_err(|_| wrong())?;
                if !game.type_key(code, None) {
                    game.key(code, None, true, false);
                    game.play(gpu, TICK);
                    game.key(code, None, false, false);
                }
            }
            "hold" => {
                let (code, time) = how.split_once(',').ok_or_else(wrong)?;
                let code = serde_json::from_value(code.into()).map_err(|_| wrong())?;
                game.key(code, None, true, false);
                for _ in 0..time.parse().map_err(|_| wrong())? {
                    game.play(gpu, TICK * 1.000_01);
                    game.follow();
                    game.draw(gpu)?;
                }
                game.key(code, None, false, false);
            }
            "type" => {
                game.type_key(KeyCode::KeyA, Some(how));
            }
            "press" => {
                let at = game.button(how).ok_or_else(wrong)?;
                game.press(gpu, at, Press::Left);
            }
            "move" => {
                pointer = pair().ok_or_else(wrong)?;
                game.point(pointer);
            }
            "click" => {
                game.press(gpu, pointer, Press::Left);
                game.release();
            }
            "drag" => {
                game.press(gpu, pointer, Press::Right);
                game.point(pointer + pair().ok_or_else(wrong)?);
                game.release();
                game.point(pointer);
            }
            "wheel" => game.wheel(how.parse().map_err(|_| wrong())?),
            "wait" => ticks = how.parse().map_err(|_| wrong())?,
            "shot" => {}
            _ => return Err(wrong()),
        }
        for _ in 0..ticks {
            game.play(gpu, TICK * 1.000_01);
            game.follow();
            game.draw(gpu)?;
        }
        // The buttons are where the last frame had them.
        game.draw(gpu)?;
        if let Some(path) = shots.filter(|_| what == "shot") {
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            write(gpu, &path.with_file_name(format!("{stem}-{how}.png")))?;
        }
    }
    Ok(())
}

fn write(gpu: &Gpu, path: &Path) -> Result<(), String> {
    let (width, height, pixels) = gpu.read_frame()?;
    let file = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(&pixels))
        .map_err(|error| format!("{}: {error}", path.display()))
}
