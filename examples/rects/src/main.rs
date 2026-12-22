use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use aratu_render::Viewport;
use aratu_scene::Scene;
use aratu_shell::{Backend, Config};
use aratu_wgpu::{Gpu, OFFSCREEN_FORMAT, Offscreen, QuadRenderer};
use rects::{BACKGROUND, Board, Options, Rects};

const USAGE: &str = "\
usage: rects [options]

  --count N           quads on the board (default 100000)
  --auto              animate without input: pan the board and orbit one quad
  --churn N           with --auto, also move N quads every frame
  --burst N           with --churn, stop moving quads after N frames
  --frames N          stop after N frames and print a report
  --json              print the report as one line of JSON
  --screenshot PATH   render one frame offscreen to a PNG and exit
  --scale S           device scale of the screenshot (default 2)
  --size WxH          window size in logical pixels (default 1200x800)
  --backend NAME      wgpu, metal, surface, layers or adaptive (the default on macOS)";

struct Args {
    options: Options,
    frames: Option<u64>,
    json: bool,
    screenshot: Option<PathBuf>,
    scale: f32,
    size: (f32, f32),
    backend: Backend,
}

impl Args {
    fn parse(mut args: impl Iterator<Item = String>) -> Result<Self, String> {
        let mut parsed = Self {
            options: Options::default(),
            frames: None,
            json: false,
            screenshot: None,
            scale: 2.0,
            size: Config::default().size,
            backend: Backend::Auto,
        };
        while let Some(flag) = args.next() {
            let mut value = || args.next().ok_or_else(|| format!("{flag} needs a value"));
            match flag.as_str() {
                "--count" => parsed.options.count = number(&flag, &value()?)?,
                "--churn" => parsed.options.churn = number(&flag, &value()?)?,
                "--burst" => parsed.options.burst = Some(number(&flag, &value()?)?),
                "--frames" => parsed.frames = Some(number(&flag, &value()?)?),
                "--scale" => parsed.scale = number(&flag, &value()?)?,
                "--size" => parsed.size = size(&flag, &value()?)?,
                "--backend" => parsed.backend = backend(&value()?)?,
                "--screenshot" => parsed.screenshot = Some(value()?.into()),
                "--auto" => parsed.options.auto = true,
                "--json" => parsed.json = true,
                "--help" | "-h" => return Err(String::new()),
                _ => return Err(format!("unknown option {flag}")),
            }
        }
        Ok(parsed)
    }
}

fn number<T: std::str::FromStr>(flag: &str, text: &str) -> Result<T, String> {
    text.parse()
        .map_err(|_| format!("{flag} expects a number, got {text:?}"))
}

fn size(flag: &str, text: &str) -> Result<(f32, f32), String> {
    let (width, height) = text
        .split_once('x')
        .ok_or_else(|| format!("{flag} expects WIDTHxHEIGHT, got {text:?}"))?;
    Ok((number(flag, width)?, number(flag, height)?))
}

fn backend(name: &str) -> Result<Backend, String> {
    match name {
        "wgpu" => Ok(Backend::Wgpu),
        "metal" => Ok(Backend::Metal),
        "surface" => Ok(Backend::Surface),
        "layers" => Ok(Backend::Layers),
        "adaptive" => Ok(Backend::Adaptive),
        _ => Err(format!(
            "--backend expects wgpu, metal, surface, layers or adaptive, got {name:?}"
        )),
    }
}

fn screenshot(args: &Args, path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let (width, height) = args.size;
    let viewport = Viewport {
        width: (width * args.scale) as u32,
        height: (height * args.scale) as u32,
        scale: args.scale,
    };

    let mut scene = Scene::new();
    Board::new(&mut scene, args.options.count);

    let gpu = Gpu::headless()?;
    let target = Offscreen::new(&gpu, viewport.width, viewport.height);
    let mut renderer = QuadRenderer::new(&gpu, OFFSCREEN_FORMAT);
    renderer.sync(&gpu, &mut scene, viewport);
    renderer.render(&gpu, target.view(), BACKGROUND);

    let mut encoder = png::Encoder::new(
        BufWriter::new(File::create(path)?),
        viewport.width,
        viewport.height,
    );
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()?
        .write_image_data(&target.read(&gpu))?;
    Ok(())
}

fn announce_first_frame() {
    println!("first-frame");
    let _ = std::io::stdout().flush();
}

fn main() -> ExitCode {
    let args = match Args::parse(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(problem) => {
            if !problem.is_empty() {
                eprintln!("rects: {problem}\n");
            }
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };

    if let Some(path) = &args.screenshot {
        return match screenshot(&args, path) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("rects: {error}");
                ExitCode::FAILURE
            }
        };
    }

    let config = Config {
        title: format!("Aratu: {} quads", args.options.count),
        background: BACKGROUND,
        dark_background: None,
        largest_text: 2.0,
        size: args.size,
        backend: args.backend,
        max_frames: args.frames,
        on_first_frame: args.frames.map(|_| announce_first_frame as fn()),
    };
    match aratu_shell::run(config, Rects::new(args.options)) {
        Ok(report) => {
            if args.frames.is_some() {
                if args.json {
                    println!("{}", report.to_json())
                } else {
                    println!("{report}")
                }
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("rects: {error}");
            ExitCode::FAILURE
        }
    }
}
