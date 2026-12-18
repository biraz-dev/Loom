//! `loom-reel` — make a reel's videos.
//!
//! ```text
//! loom-reel FILE.reel            the videos the reel lists, beside it (with ffmpeg)
//! loom-reel --frames FILE.reel   numbered PNG frames instead (no ffmpeg needed)
//! ```
//!
//! Progress goes to stderr; the path of each video made goes to stdout.
//! Videos are made on the desktop: built for a browser, it does nothing.

#![cfg_attr(target_arch = "wasm32", allow(unused))]

use loom_core::reel::Reel;
#[cfg(not(target_arch = "wasm32"))]
use loom_reel::render::{self, Output};
use std::path::Path;
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;

const USAGE: &str = "usage:
  loom-reel FILE.reel            make the videos the reel lists, beside it (with ffmpeg)
  loom-reel --frames FILE.reel   numbered PNG frames instead (no ffmpeg needed)";

#[cfg(not(target_arch = "wasm32"))]
fn run(args: &[String]) -> Result<(), String> {
    let (frames, file) = match args {
        [flag, file] if flag == "--frames" => (true, file),
        [file] if !file.starts_with('-') => (false, file),
        _ => return Err(USAGE.into()),
    };
    let path = Path::new(file);
    let text = std::fs::read_to_string(path).map_err(|e| format!("{file}: {e}"))?;
    let reel = Reel::parse(&text).map_err(|e| format!("{file}: {e}"))?;
    if reel.videos.is_empty() {
        return Err(format!("{file}: it lists no videos (videos: 4:5, 9:16)"));
    }
    let output = if frames {
        Output::Frames
    } else if render::ffmpeg_available() {
        Output::Movie
    } else {
        return Err(
            "ffmpeg isn't installed, so no movie can be made. Install it (on a Mac: \
                    brew install ffmpeg), or use --frames for PNG frames."
                .into(),
        );
    };
    let stop = AtomicBool::new(false);
    for &video in &reel.videos {
        let mut shown = usize::MAX;
        let made = render::make(
            &reel,
            path,
            video,
            output,
            &mut |done, total| {
                let percent = done * 100 / total.max(1);
                if percent != shown {
                    shown = percent;
                    eprint!("\r{} {percent:>3}%", video.name());
                }
            },
            &stop,
        );
        eprintln!();
        println!("{}", made?.display());
    }
    Ok(())
}

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
