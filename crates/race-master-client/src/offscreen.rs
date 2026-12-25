//! Plays without a window and writes frames as PNG files, to look at what a change does:
//! `cargo run --release -p race-master-client -- --track 3 --drive gold --frames 900 --screenshot
//! shot.png`. A frame is a tick.

use crate::game::{Game, Options};
use crate::gpu::Gpu;
use race_master_sim::TICK;
use render_engine::glam::Vec2;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The command line.
#[derive(Default)]
pub struct Args {
    /// Play so many ticks offscreen instead of opening a window.
    pub frames: Option<u32>,
    pub options: Options,
    /// Press the button of this name before the last frame.
    press: Option<String>,
    /// Where the last frame goes, and with `--every N` every N-th one, numbered.
    screenshot: Option<PathBuf>,
    every: Option<u32>,
    size: Option<(u32, u32)>,
}

const USAGE: &str = "usage: race-master-client [--track N | --seed N | --code TEXT] [--level 1-5] \
    [--drive bronze|silver|gold] [--view chase|bonnet|beside|over] \
    [--frames N [--press BUTTON] [--screenshot FILE [--every N]] [--size WxH]]";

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
                "--code" | "--drive" | "--view" => {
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
    let start = std::time::Instant::now();
    while !game.is_ready() {
        game.prepare(&mut gpu, Duration::from_secs(1));
    }
    println!("ready after {} ms", start.elapsed().as_millis());
    gpu.warm_up();
    let frames = args.frames.unwrap_or(1).max(1);
    let mut drawn = (0, Duration::ZERO);
    for frame in 1..=frames {
        // A hair over a tick, so that every frame plays exactly one. Only pictures are drawn, and
        // the camera follows without them: a software GPU takes long for a frame.
        game.play(&mut gpu, TICK * 1.000_01);
        game.follow();
        let last = frame == frames;
        if !last && args.every.is_none_or(|every| frame % every != 0) {
            continue;
        }
        let begin = std::time::Instant::now();
        game.draw(&mut gpu)?;
        if let Some(button) = args.press.as_ref().filter(|_| last) {
            let at = game.button(button).ok_or("there is no such button")?;
            game.press(at);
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
        "{} pictures, {} ms each\n{}",
        drawn.0,
        drawn.1.as_millis() / drawn.0.max(1),
        game.state(gpu.renderer())
    );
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
