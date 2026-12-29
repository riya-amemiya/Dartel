use std::fs;
use std::path::Path;
use std::rc::Rc;
use std::sync::{Mutex, MutexGuard, PoisonError};

use dartel_image::Image;
use dartel_render::{
    Banner, Choice, Chrome, Graphics, Hardware, Library, Marks, Overlay, Painter, Part, Picker,
    Popup, Preedit, Scene, Setup, TabState,
};
use dartel_term::{Point, Progress, ProgressState, Rgb, Selection, Span, Term};
use dartel_vt::Parser;
use hc_internal::base64;

const FONT_SIZE: f32 = 16.0;
const PADDING: i32 = 4;
const HISTORY: usize = 100;
const TOLERANCE: u8 = 2;
const PLAIN: Overlay<'static> = Overlay {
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
    chrome: None,
};
const BARE: Chrome<'static> = Chrome {
    picker: None,
    tabs: &[],
    states: &[],
    progress: &[],
    typed: &[],
    active: 0,
    hover: None,
    popup: None,
};

static TURN: Mutex<()> = Mutex::new(());

struct Stage {
    scene: Scene,
    graphics: Rc<Graphics>,
    _turn: MutexGuard<'static, ()>,
}

impl Stage {
    fn new() -> Stage {
        let turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        let graphics = Rc::new(Graphics::from(Hardware::open().unwrap()));
        let mut scene = Scene::new(
            Library::open(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fonts")),
            Setup {
                family: "JetBrains Mono",
                fallback: &["Noto Sans CJK JP", "Noto Color Emoji"].map(String::from),
                features: &[],
                ligatures: true,
            },
            FONT_SIZE,
            PADDING,
            [0, 0],
        )
        .unwrap();
        scene.set_atlas(graphics.atlas());
        Stage {
            scene,
            graphics,
            _turn: turn,
        }
    }

    fn term(&self, lines: usize, cols: usize, text: &str) -> Term {
        let mut term = Term::new(lines, cols, HISTORY);
        let metrics = self.scene.metrics();
        term.set_cell_size(metrics.width as u16, metrics.height as u16);
        Parser::new().advance(&mut term, text.as_bytes());
        term
    }

    fn check(mut self, name: &str, term: &Term, overlay: &Overlay<'_>) {
        let size = self.scene.window_size(term.cols(), term.lines());
        self.scene.arrange(size, &[], &[]);
        self.scene.compose(0, term, overlay);
        self.compare(name, size, term.palette().background);
    }

    fn compare(mut self, name: &str, size: [u32; 2], background: Rgb) {
        self.scene.flush(&self.graphics);
        let drawn = Painter::new(self.graphics)
            .shoot(
                &self.scene.batches(),
                size,
                [background.r, background.g, background.b]
                    .map(|channel| f64::from(channel) / 255.0),
            )
            .and_then(|shot| shot.read())
            .unwrap();
        let file = format!("{name}.png");
        let kept = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/images")
            .join(&file);
        let fault = fs::read(&kept)
            .ok()
            .and_then(|bytes| dartel_png::decode(&bytes))
            .map_or_else(
                || Some("there is no picture to compare with".to_owned()),
                |expected| difference(&expected, &drawn),
            );
        if let Some(fault) = fault {
            let saved = Path::new(env!("CARGO_TARGET_TMPDIR")).join(&file);
            fs::write(&saved, dartel_png::encode(&drawn)).unwrap();
            panic!(
                "{fault}\nexpected {}\n   drawn {}",
                kept.display(),
                saved.display()
            );
        }
    }
}

fn difference(expected: &Image, drawn: &Image) -> Option<String> {
    let [before, after] = [expected, drawn].map(|image| [image.width, image.height]);
    if before != after {
        return Some(format!(
            "the picture is {} by {} pixels instead of {} by {}",
            after[0], after[1], before[0], before[1]
        ));
    }
    let width = drawn.width as usize;
    let wrong: Vec<usize> = expected
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .zip(drawn.pixels.as_chunks::<4>().0)
        .enumerate()
        .filter(|(_, (one, other))| {
            one.iter()
                .zip(*other)
                .any(|(one, other)| one.abs_diff(*other) > TOLERANCE)
        })
        .map(|(index, _)| index)
        .collect();
    let columns = || wrong.iter().map(|index| index % width);
    Some(format!(
        "{} pixels differ, in the columns {} to {} and the rows {} to {}",
        wrong.len(),
        columns().min()?,
        columns().max()?,
        wrong.first()? / width,
        wrong.last()? / width
    ))
}

fn span(start: [usize; 2], end: [usize; 2]) -> Span {
    let [start, end] = [start, end].map(|[line, column]| Point { line, column });
    Span { start, end }
}

fn choice(text: &str, hint: &str) -> Choice {
    Choice {
        text: text.to_owned(),
        hint: hint.to_owned(),
    }
}

fn picture(id: u32, [width, height]: [u32; 2], depth: i32, tone: u8) -> String {
    let pixels: Vec<u8> = (0..height)
        .flat_map(|y| (0..width).map(move |x| [x, y]))
        .flat_map(|[x, y]| {
            [
                tone,
                (x * 255 / (width - 1)) as u8,
                (y * 255 / (height - 1)) as u8,
            ]
        })
        .collect();
    format!(
        "\x1b_Gf=24,s={width},v={height},a=T,i={id},q=2,C=1,z={depth};{}\x1b\\",
        String::from_utf8(base64::encode(&pixels)).unwrap()
    )
}

#[test]
fn styles_and_colors_of_text_match_the_picture() {
    let stage = Stage::new();
    let ramp = |first: usize| {
        (first..first + 8)
            .map(|color| format!("\x1b[38;5;{color}mAg\x1b[39;48;5;{color}m  \x1b[m"))
            .collect::<Vec<_>>()
            .concat()
    };
    let term = stage.term(
        8,
        40,
        &[
            "The quick brown fox jumps over the dog.",
            "\x1b[1mbold\x1b[m \x1b[3mitalic\x1b[m \x1b[1;3mbold italic\x1b[m \x1b[2mfaint\x1b[m",
            "\x1b[7mreverse\x1b[m \x1b[9mstruck\x1b[m \x1b[8mhidden\x1b[m caf\u{E9}",
            &ramp(0),
            &ramp(8),
            &ramp(160),
            "\x1b[38;2;255;128;0morange\x1b[m \x1b[48;2;0;64;128mon blue\x1b[m",
            "0123456789 {}[]() <> !? @#$%^&* ~`'\"",
        ]
        .join("\r\n"),
    );
    stage.check("text", &term, &PLAIN);
}

#[test]
fn underlines_match_the_picture() {
    let stage = Stage::new();
    let term = stage.term(
        3,
        24,
        concat!(
            "\x1b[4msingle\x1b[m \x1b[4:2mdouble\x1b[m \x1b[4:3mcurly\x1b[m\r\n",
            "\x1b[4:4mdotted\x1b[m \x1b[4:5mdashed\x1b[m\r\n",
            "\x1b[4:3;58:2::255:0:0mred\x1b[m \x1b[4;58:5:4mblue\x1b[m",
        ),
    );
    stage.check("underlines", &term, &PLAIN);
}

#[test]
fn drawn_characters_match_the_picture() {
    let stage = Stage::new();
    let run = |range: std::ops::RangeInclusive<char>| range.collect::<String>();
    let term = stage.term(
        12,
        34,
        &[
            run('\u{2500}'..='\u{251F}'),
            run('\u{2520}'..='\u{253F}'),
            run('\u{2540}'..='\u{255F}'),
            run('\u{2560}'..='\u{257F}'),
            run('\u{2580}'..='\u{259F}'),
            "\u{E0B0} \u{E0B1} \u{E0B2} \u{E0B3}".to_owned(),
            "\u{256D}\u{2500}\u{2500}\u{252C}\u{2500}\u{2500}\u{256E} \u{2554}\u{2550}\u{2550}\u{2566}\u{2550}\u{2550}\u{2557} \u{250F}\u{2501}\u{2501}\u{2533}\u{2501}\u{2501}\u{2513}".to_owned(),
            "\u{2502}ab\u{2502}cd\u{2502} \u{2551}ab\u{2551}cd\u{2551} \u{2503}ab\u{2503}cd\u{2503}".to_owned(),
            "\u{251C}\u{2500}\u{2500}\u{253C}\u{2500}\u{2500}\u{2524} \u{2560}\u{2550}\u{2550}\u{256C}\u{2550}\u{2550}\u{2563} \u{2523}\u{2501}\u{2501}\u{254B}\u{2501}\u{2501}\u{252B}".to_owned(),
            "\u{2502}ef\u{2502}gh\u{2502} \u{2551}ef\u{2551}gh\u{2551} \u{2503}ef\u{2503}gh\u{2503}".to_owned(),
            "\u{2570}\u{2500}\u{2500}\u{2534}\u{2500}\u{2500}\u{256F} \u{255A}\u{2550}\u{2550}\u{2569}\u{2550}\u{2550}\u{255D} \u{2517}\u{2501}\u{2501}\u{253B}\u{2501}\u{2501}\u{251B}".to_owned(),
            "\u{2588}\u{2593}\u{2592}\u{2591} \u{2581}\u{2582}\u{2583}\u{2584}\u{2585}\u{2586}\u{2587}\u{2588}".to_owned(),
        ]
        .join("\r\n"),
    );
    stage.check("drawn", &term, &PLAIN);
}

#[test]
fn wide_characters_match_the_picture() {
    let stage = Stage::new();
    let term = stage.term(
        4,
        30,
        concat!(
            "\u{65E5}\u{672C}\u{8A9E}\u{306E}\u{8868}\u{793A}\u{3092}\u{30C6}\u{30B9}\u{30C8}\u{3059}\u{308B}\u{7AEF}\u{672B}\r\n",
            "a\u{65E5}b\u{672C}c\u{8A9E}d \u{300C}\u{30AC}\u{30D1}\u{300D}\u{3001}\u{3002}\r\n",
            "\x1b[31m\u{6F22}\u{5B57}\x1b[m\x1b[44m\u{3072}\u{3089}\u{304C}\u{306A}\x1b[m\x1b[4m\u{30AB}\u{30BF}\x1b[m\r\n",
            "\u{D55C}\u{AE00} \u{4E2D}\u{6587}",
        ),
    );
    stage.check("wide", &term, &PLAIN);
}

#[test]
fn emoji_sequences_match_the_picture() {
    let stage = Stage::new();
    let term = stage.term(
        2,
        20,
        concat!(
            "\x1b[?2027h",
            "\u{1F600} \u{1F44D} \u{1F44D}\u{1F3FD} \u{2764}\u{FE0F}\r\n",
            "\u{1F1EF}\u{1F1F5} \u{1F469}\u{200D}\u{1F4BB} ok",
        ),
    );
    stage.check("emoji", &term, &PLAIN);
}

#[test]
fn ligatures_match_the_picture() {
    let stage = Stage::new();
    let term = stage.term(
        3,
        24,
        "a -> b => c != d === e\r\n|> <= >= :: && || <!-- \r\n\x1b[31m-\x1b[32m>\x1b[m www fi",
    );
    stage.check("ligatures", &term, &PLAIN);
}

#[test]
fn block_cursor_matches_the_picture() {
    let stage = Stage::new();
    let term = stage.term(1, 8, "\x1b[2 qcursor\x1b[3G");
    stage.check("cursor-block", &term, &PLAIN);
}

#[test]
fn block_cursor_on_a_wide_character_matches_the_picture() {
    let stage = Stage::new();
    let term = stage.term(1, 8, "\x1b[2 q\u{65E5}\u{672C}\u{8A9E}\x1b[3G");
    stage.check("cursor-wide", &term, &PLAIN);
}

#[test]
fn underline_cursor_matches_the_picture() {
    let stage = Stage::new();
    let term = stage.term(1, 8, "\x1b[4 qcursor\x1b[3G");
    stage.check("cursor-underline", &term, &PLAIN);
}

#[test]
fn bar_cursor_matches_the_picture() {
    let stage = Stage::new();
    let term = stage.term(1, 8, "\x1b[6 qcursor\x1b[3G");
    stage.check("cursor-bar", &term, &PLAIN);
}

#[test]
fn cursor_without_focus_matches_the_picture() {
    let stage = Stage::new();
    let term = stage.term(1, 8, "\x1b[2 qcursor\x1b[3G");
    stage.check(
        "cursor-unfocused",
        &term,
        &Overlay {
            focused: false,
            ..PLAIN
        },
    );
}

#[test]
fn selection_over_lines_matches_the_picture() {
    let stage = Stage::new();
    let term = stage.term(
        3,
        16,
        "first line\r\nsecond \u{65E5}\u{672C}\r\n\x1b[42mthird\x1b[m line",
    );
    stage.check(
        "selection",
        &term,
        &Overlay {
            selection: Some(Selection::Stream(span([0, 6], [2, 6]))),
            ..PLAIN
        },
    );
}

#[test]
fn block_selection_matches_the_picture() {
    let stage = Stage::new();
    let term = stage.term(
        3,
        16,
        "first line\r\nsecond \u{65E5}\u{672C}\r\n\x1b[42mthird\x1b[m line",
    );
    stage.check(
        "selection-block",
        &term,
        &Overlay {
            selection: Some(Selection::Block(span([0, 2], [2, 7]))),
            ..PLAIN
        },
    );
}

#[test]
fn scrolled_rows_with_the_sticky_line_match_the_picture() {
    let stage = Stage::new();
    let mut term = stage.term(
        5,
        20,
        &(0..20)
            .map(|line| format!("line {line}"))
            .collect::<Vec<_>>()
            .join("\r\n"),
    );
    term.scroll_display(6);
    stage.check(
        "scrolled",
        &term,
        &Overlay {
            sticky: Some("$ seq 20"),
            ..PLAIN
        },
    );
}

#[test]
fn pictures_below_and_above_the_text_match_the_picture() {
    let stage = Stage::new();
    let term = stage.term(
        4,
        20,
        &[
            "\x1b[2;2H".to_owned(),
            picture(1, [36, 40], -1, 160),
            "\x1b[2;10H".to_owned(),
            picture(2, [45, 33], 1, 40),
            "\x1b[H".to_owned(),
            "below     above\r\n".to_owned(),
            "abcdefghijklmnopqrs\r\n\x1b[45mabcdefghijklmnopqrs\x1b[m".to_owned(),
        ]
        .concat(),
    );
    stage.check("pictures", &term, &PLAIN);
}

#[test]
fn tab_bar_matches_the_picture() {
    let mut stage = Stage::new();
    stage.scene.show_tabs(true);
    let term = stage.term(2, 60, "$ make");
    let progress = |state, value| Some(Progress { state, value });
    stage.check(
        "tabs",
        &term,
        &Overlay {
            chrome: Some(Chrome {
                tabs: &[
                    "shell",
                    "make",
                    "\u{65E5}\u{672C}\u{8A9E}",
                    "exited",
                    "failed",
                ]
                .map(String::from),
                states: &[
                    TabState::Idle,
                    TabState::Running,
                    TabState::Attention,
                    TabState::Exited,
                    TabState::Failed,
                ],
                progress: &[
                    None,
                    progress(ProgressState::Normal, 60),
                    progress(ProgressState::Error, 30),
                    progress(ProgressState::Paused, 80),
                    None,
                ],
                typed: &[false, false, false, false, true],
                active: 1,
                hover: Some(Part::Close(2)),
                ..BARE
            }),
            ..PLAIN
        },
    );
}

#[test]
fn command_palette_matches_the_picture() {
    let stage = Stage::new();
    let term = stage.term(8, 48, &["a row of the terminal"; 8].join("\r\n"));
    stage.check(
        "palette",
        &term,
        &Overlay {
            caret: false,
            chrome: Some(Chrome {
                picker: Some(Picker {
                    query: "tab",
                    marks: Marks::default(),
                    choices: &[
                        choice("New Tab", "Ctrl+Shift+T"),
                        choice("Close Tab", "Ctrl+Shift+W"),
                        choice("Next Tab", ""),
                    ],
                    selected: 1,
                }),
                ..BARE
            }),
            ..PLAIN
        },
    );
}

#[test]
fn context_menu_matches_the_picture() {
    let stage = Stage::new();
    let term = stage.term(8, 40, &["a row of the terminal"; 8].join("\r\n"));
    stage.check(
        "menu",
        &term,
        &Overlay {
            chrome: Some(Chrome {
                popup: Some(Popup {
                    at: [60, 20],
                    choices: &[
                        Some(choice("Copy", "Ctrl+Shift+C")),
                        Some(choice("Paste", "Ctrl+Shift+V")),
                        None,
                        Some(choice("Select All", "")),
                    ],
                    selected: Some(1),
                }),
                ..BARE
            }),
            ..PLAIN
        },
    );
}

#[test]
fn split_panes_match_the_picture() {
    let mut stage = Stage::new();
    let metrics = stage.scene.metrics();
    let (border, [width, height]) = (
        2 * metrics.stroke as i32,
        stage.scene.window_size(16, 5).map(|side| side as i32),
    );
    let tall = 2 * height + border;
    let size = [(2 * width + border) as u32, tall as u32];
    stage.scene.arrange(
        size,
        &[
            [0, 0, width, tall],
            [width + border, 0, width, height],
            [width + border, height + border, width, height],
        ],
        &[
            [width, 0, border, tall],
            [width + border, height, width, border],
        ],
    );
    let (lines, cols) = stage.scene.pane_size(width, tall);
    let terms = [
        stage.term(lines, cols, &["left"; 10].join("\r\n")),
        stage.term(5, 16, "\x1b[41mtop right\x1b[m\r\n$ "),
        stage.term(5, 16, "bottom right\r\n$ "),
    ];
    for (index, term) in terms.iter().enumerate() {
        stage.scene.compose(
            index,
            term,
            &Overlay {
                focused: index == 1,
                ..PLAIN
            },
        );
    }
    let palette = terms[0].palette();
    stage.scene.compose_frame(palette, &BARE, 1);
    let background = palette.background;
    stage.compare("panes", size, background);
}

#[test]
fn preedit_matches_the_picture() {
    let stage = Stage::new();
    let term = stage.term(2, 20, "$ echo ");
    stage.check(
        "preedit",
        &term,
        &Overlay {
            preedit: Some(&Preedit::new(
                "\u{3072}\u{3089}\u{304C}\u{306A}".to_owned(),
                None,
            )),
            ..PLAIN
        },
    );
}

#[test]
fn preedit_wrapped_below_the_last_row_matches_the_picture() {
    let stage = Stage::new();
    let term = stage.term(3, 12, "a row\r\na row\r\n$ echo ");
    stage.check(
        "preedit-wrapped",
        &term,
        &Overlay {
            preedit: Some(&Preedit::new(
                "\u{3072}\u{3089}\u{304C}\u{306A}".repeat(2),
                Some((3, 12)),
            )),
            ..PLAIN
        },
    );
}

#[test]
fn search_matches_with_the_search_line_match_the_picture() {
    let stage = Stage::new();
    let term = stage.term(4, 24, "error one\r\nno match\r\nan error, error\r\n");
    stage.check(
        "search",
        &term,
        &Overlay {
            matches: &[
                span([0, 0], [0, 4]),
                span([2, 3], [2, 7]),
                span([2, 10], [2, 14]),
            ],
            current: Some(span([2, 10], [2, 14])),
            banner: Some(Banner {
                text: "Search error 3/3",
                marks: Marks::default(),
                wrap: false,
            }),
            ..PLAIN
        },
    );
}

#[test]
fn wrapped_notice_matches_the_picture() {
    let stage = Stage::new();
    let term = stage.term(5, 24, &["a row"; 5].join("\r\n"));
    stage.check(
        "notice",
        &term,
        &Overlay {
            banner: Some(Banner {
                text: "The settings file has an error in line 3, so the old settings stay.",
                marks: Marks::default(),
                wrap: true,
            }),
            ..PLAIN
        },
    );
}

#[test]
fn link_under_the_pointer_matches_the_picture() {
    let stage = Stage::new();
    let term = stage.term(2, 32, "see https://example.com/ now");
    stage.check(
        "link",
        &term,
        &Overlay {
            link: Some(span([0, 4], [0, 23])),
            ..PLAIN
        },
    );
}
