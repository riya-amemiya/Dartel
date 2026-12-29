use std::env;
use std::fmt::Write as _;
use std::hint::black_box;
use std::time::{Duration, Instant};

use dartel_render::{Chrome, Library, Overlay, Scene};
use dartel_term::Term;
use dartel_vt::Parser;

const HISTORY: usize = 10_000;
const FONT_SIZE: f32 = 13.0;
const PADDING: i32 = 4;
const CASES: [&str; 5] = ["full", "scroll", "idle", "echo", "glide"];
const WORDS: [&str; 8] = [
    "alpha", "beta", "gamma", "delta", "epsilon", "zeta", "eta", "theta",
];

struct Setup {
    lines: usize,
    cols: usize,
    frames: usize,
    runs: usize,
    only: String,
}

struct Load {
    name: &'static str,
    line: fn(usize, usize, &mut String),
}

fn setup() -> Setup {
    let mut setup = Setup {
        lines: 24,
        cols: 80,
        frames: 1000,
        runs: 7,
        only: String::new(),
    };
    for argument in env::args().skip(1) {
        let Some((key, value)) = argument.split_once('=') else {
            continue;
        };
        match (key, value.parse::<usize>()) {
            ("lines", Ok(number)) => setup.lines = number.max(3),
            ("cols", Ok(number)) => setup.cols = number.max(2),
            ("frames", Ok(number)) => setup.frames = number.max(1),
            ("runs", Ok(number)) => setup.runs = number.max(1),
            ("only", _) => value.clone_into(&mut setup.only),
            _ => {}
        }
    }
    setup
}

fn loads() -> [Load; 6] {
    [
        Load {
            name: "seq",
            line: |index, _, out| {
                let _ = write!(out, "{}", 100_000 + index);
            },
        },
        Load {
            name: "ascii",
            line: |index, _, out| {
                let _ = write!(
                    out,
                    "{index:08} the quick brown fox jumps over the lazy dog, again and again"
                );
            },
        },
        Load {
            name: "dense",
            line: |index, cols, out| {
                out.extend(
                    (0..cols).map(|offset| char::from(b'!' + ((index * 7 + offset) % 94) as u8)),
                );
            },
        },
        Load {
            name: "sgr",
            line: |index, _, out| {
                for (slot, word) in WORDS.iter().enumerate() {
                    let _ = write!(
                        out,
                        "\x1b[{};{}m{word}\x1b[0m ",
                        slot % 2,
                        31 + (index + slot) % 7
                    );
                }
            },
        },
        Load {
            name: "paint",
            line: |index, _, out| {
                let _ = write!(out, "\x1b[4{}m{index:>6} \x1b[K\x1b[0m", index % 8);
            },
        },
        Load {
            name: "cjk",
            line: |_, _, out| {
                out.push_str(
                    "\u{65E5}\u{672C}\u{8A9E}\u{306E}\u{30C6}\u{30AD}\u{30B9}\u{30C8}\u{3092}\u{8868}\u{793A}\u{3059}\u{308B}\u{884C}\u{3067}\u{3059}",
                );
            },
        },
    ]
}

fn feed(parser: &mut Parser, term: &mut Term, load: &Load, index: usize, text: &mut String) {
    text.clear();
    text.push_str("\r\n");
    (load.line)(index, term.cols(), text);
    parser.advance(term, text.as_bytes());
}

fn frame(scene: &mut Scene, term: &mut Term) -> (Duration, usize) {
    let start = Instant::now();
    scene.compose(
        0,
        term,
        &Overlay {
            focused: true,
            caret: true,
            preedit: None,
            selection: None,
            matches: &[],
            current: None,
            link: None,
            banner: None,
            sticky: None,
            grasped: false,
            chrome: Some(Chrome {
                picker: None,
                tabs: &[],
                states: &[],
                progress: &[],
                typed: &[],
                active: 0,
                hover: None,
                popup: None,
            }),
        },
    );
    let batches = scene.batches();
    let elapsed = start.elapsed();
    black_box(batches[0].bytes);
    term.reset_damage();
    (
        elapsed,
        batches[0].writes.iter().map(ExactSizeIterator::len).sum(),
    )
}

fn total(frames: impl Iterator<Item = (Duration, usize)>, count: usize) -> [f64; 2] {
    let (time, bytes) = frames.fold((Duration::ZERO, 0), |(time, bytes), frame| {
        (time + frame.0, bytes + frame.1)
    });
    [
        time.as_secs_f64() * 1e6 / count as f64,
        bytes as f64 / 1024.0 / count as f64,
    ]
}

fn measure(scene: &mut Scene, load: &Load, setup: &Setup) -> [[f64; 2]; 5] {
    let metrics = scene.metrics();
    let mut term = Term::new(setup.lines, setup.cols, HISTORY);
    term.set_cell_size(metrics.width as u16, metrics.height as u16);
    let mut parser = Parser::new();
    let mut text = String::new();
    for index in 0..setup.lines {
        feed(&mut parser, &mut term, load, index, &mut text);
    }
    scene.invalidate();
    frame(scene, &mut term);
    let full = total(
        (0..setup.frames).map(|_| {
            scene.invalidate();
            frame(scene, &mut term)
        }),
        setup.frames,
    );
    let scroll = total(
        (0..setup.frames).map(|index| {
            feed(&mut parser, &mut term, load, setup.lines + index, &mut text);
            frame(scene, &mut term)
        }),
        setup.frames,
    );
    let idle = total(
        (0..setup.frames).map(|_| frame(scene, &mut term)),
        setup.frames,
    );
    let echo = total(
        (0..setup.frames).map(|_| {
            let key: &[u8] = if term.cursor().column + 1 < term.cols() {
                b"x"
            } else {
                b"\r\x1b[K"
            };
            parser.advance(&mut term, key);
            frame(scene, &mut term)
        }),
        setup.frames,
    );
    let glide = total(
        (0..setup.frames).map(|_| {
            term.scroll_pixels((metrics.height / 4) as isize);
            frame(scene, &mut term)
        }),
        setup.frames,
    );
    [full, scroll, idle, echo, glide]
}

fn main() {
    let setup = setup();
    let fonts = dartel_render::Setup {
        family: "",
        fallback: &[],
        features: &[],
        ligatures: true,
    };
    let Some(mut scene) = Scene::new(Library::load(), fonts, FONT_SIZE, PADDING, [0, 0]) else {
        eprintln!("no monospace font is installed");
        return;
    };
    scene.arrange(scene.window_size(setup.cols, setup.lines), &[], &[]);
    println!(
        "{} lines, {} columns, {} frames, {} runs, microseconds and KiB written for one frame",
        setup.lines, setup.cols, setup.frames, setup.runs
    );
    for load in loads()
        .iter()
        .filter(|load| load.name.contains(setup.only.as_str()))
    {
        let mut times: Vec<[[f64; 2]; 5]> = (0..setup.runs)
            .map(|_| measure(&mut scene, load, &setup))
            .collect();
        for (slot, case) in CASES.into_iter().enumerate() {
            times.sort_by(|a, b| a[slot][0].total_cmp(&b[slot][0]));
            println!(
                "{:<8} {case:<6} best {:9.2}  median {:9.2}  written {:8.2}",
                load.name,
                times[0][slot][0],
                times[times.len() / 2][slot][0],
                times[0][slot][1]
            );
        }
    }
}
