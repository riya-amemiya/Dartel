use std::env;
use std::fs;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::PathBuf;

use dartel_color::Rgb;
use dartel_config::{
    Action, Ambiguous, Change, Config, CursorShape, FontFeature, Hold, Host, Key, Keys, Language,
    Ligatures, Meta, Modifiers, Mouse, Named, Paste, Remote, Scope, Shortcut, active, keep,
};

const HEADER: &[u8; 7] = b"DARTEL\x01";
const LANGUAGE: u16 = 1;
const CONTROL: u16 = 2;
const CLIPBOARD_READ: u16 = 3;
const FONT_FAMILY: u16 = 4;
const FONT_FALLBACK: u16 = 5;
const FONT_SIZE: u16 = 6;
const COLUMNS: u16 = 7;
const LINES: u16 = 8;
const PADDING: u16 = 9;
const SCROLLBACK: u16 = 10;
const FOREGROUND: u16 = 11;
const ANSI: u16 = 14;
const SHORTCUT: u16 = 15;
const HOLD: u16 = 16;
const PROGRAM: u16 = 17;
const ARGUMENTS: u16 = 18;
const DIRECTORY: u16 = 19;
const PASTE_CONFIRM: u16 = 20;
const CURSOR_SHAPE: u16 = 21;
const CURSOR_BLINK: u16 = 22;
const SELECTION_BACKGROUND: u16 = 23;
const SELECTION_FOREGROUND: u16 = 24;
const CELL_HEIGHT: u16 = 25;
const CELL_WIDTH: u16 = 26;
const LIGATURES: u16 = 27;
const AMBIGUOUS: u16 = 28;
const OPTION_AS_META: u16 = 29;
const HIDE_WHILE_TYPING: u16 = 30;
const REMOTE_PORT: u16 = 31;
const REMOTE_BIND: u16 = 32;
const REMOTE_HOSTS: u16 = 33;
const FONT_FEATURES: u16 = 34;
const CONTROL_SCOPE: u16 = 35;
const CHANGE: u16 = 64;
const TAILNET: [u8; 16] = [
    0xFD, 0x7A, 0x11, 0x5C, 0xA1, 0xE0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1,
];
const MODIFIER_BITS: [(Modifiers, u8); 4] = [
    (Modifiers::CMD, 1),
    (Modifiers::CTRL, 2),
    (Modifiers::SHIFT, 4),
    (Modifiers::ALT, 8),
];
const NAMED: [Named; 27] = [
    Named::Up,
    Named::Down,
    Named::Left,
    Named::Right,
    Named::PageUp,
    Named::PageDown,
    Named::Home,
    Named::End,
    Named::Enter,
    Named::Tab,
    Named::Escape,
    Named::Space,
    Named::Backspace,
    Named::Delete,
    Named::Insert,
    Named::F1,
    Named::F2,
    Named::F3,
    Named::F4,
    Named::F5,
    Named::F6,
    Named::F7,
    Named::F8,
    Named::F9,
    Named::F10,
    Named::F11,
    Named::F12,
];
const RELEASED_ACTIONS: [&str; 33] = [
    "paste",
    "copy",
    "copy-output",
    "search",
    "previous-prompt",
    "next-prompt",
    "new-tab",
    "close-tab",
    "new-window",
    "previous-tab",
    "next-tab",
    "tab-1",
    "tab-2",
    "tab-3",
    "tab-4",
    "tab-5",
    "tab-6",
    "tab-7",
    "tab-8",
    "tab-9",
    "zoom-in",
    "zoom-out",
    "zoom-reset",
    "save-settings",
    "load-settings",
    "page-up",
    "page-down",
    "mouse-reporting",
    "settings",
    "command-palette",
    "filter-output",
    "rerun-command",
    "copy-mode",
];
const FIRST_ACTIONS: [&str; 25] = [
    "paste",
    "copy",
    "copy-output",
    "search",
    "previous-prompt",
    "next-prompt",
    "new-tab",
    "close-tab",
    "new-window",
    "tab-1",
    "tab-2",
    "tab-3",
    "tab-4",
    "tab-5",
    "tab-6",
    "tab-7",
    "tab-8",
    "tab-9",
    "zoom-in",
    "zoom-out",
    "zoom-reset",
    "save-settings",
    "load-settings",
    "page-up",
    "page-down",
];

type Records = Vec<(u16, Vec<u8>)>;

fn action(name: &str) -> Action {
    Action::ALL
        .into_iter()
        .find(|action| action.name() == name)
        .unwrap()
}

fn alternative() -> Keys {
    let mut keys = Keys::default();
    for (action, character) in Action::ALL
        .into_iter()
        .zip("abcdefghijklmnopqrstuvwxyz0123456789,./;'[]=-`\\!@#$%^&*(".chars())
    {
        keys.set(
            action,
            Some(Shortcut {
                modifiers: Modifiers::ALT,
                key: Key::Character(character),
            }),
        );
    }
    keys.set(
        Action::Copy,
        Some(Shortcut {
            modifiers: Modifiers::CTRL | Modifiers::ALT,
            key: Key::Named(Named::F5),
        }),
    );
    keys.set(Action::Search, None);
    keys
}

fn host(name: &str, address: &str) -> Host {
    Host {
        name: name.to_owned(),
        address: address.to_owned(),
    }
}

fn hosts_record(hosts: &[(&[u8], &[u8])]) -> Vec<u8> {
    let mut value = vec![hosts.len() as u8];
    for (name, address) in hosts {
        value.push(name.len() as u8);
        value.extend_from_slice(name);
        value.push(address.len() as u8);
        value.extend_from_slice(address);
    }
    value
}

fn feature(tag: [u8; 4], value: u16) -> FontFeature {
    FontFeature { tag, value }
}

fn custom() -> Config {
    Config {
        language: Language::Japanese,
        control: true,
        control_scope: Scope::Read,
        clipboard_read: true,
        paste: Paste { confirm: false },
        option_as_meta: Meta::Right,
        font_family: "\u{30e1}\u{30a4}\u{30ea}\u{30aa}".to_owned(),
        font_fallback: vec!["IPAGothic".to_owned(), "\u{6587}\u{6cc9}".to_owned()],
        font_size: 15.5,
        cell_height: -3,
        cell_width: 2,
        ligatures: Ligatures::Off,
        font_features: vec![feature(*b"zero", 1), feature(*b"cv01", 258)],
        ambiguous: Ambiguous::Wide,
        columns: 132,
        lines: 43,
        padding: 2.5,
        scrollback: 250_000,
        program: String::new(),
        arguments: Vec::new(),
        directory: String::new(),
        hold: Hold::Never,
        foreground: Rgb::new(1, 2, 3),
        background: Rgb::new(4, 5, 6),
        cursor: Rgb::new(7, 8, 9),
        ansi: std::array::from_fn(|index| Rgb::new(index as u8, 100, 200)),
        cursor_shape: CursorShape::Bar,
        cursor_blink: true,
        selection_background: Rgb::new(10, 11, 12),
        selection_foreground: Some(Rgb::new(13, 14, 15)),
        mouse: Mouse {
            hide_while_typing: true,
        },
        remote: Remote {
            port: 2222,
            bind: IpAddr::from(TAILNET),
            hosts: vec![
                host("\u{4ed5}\u{4e8b}", "box.local:2200"),
                host("v6", "[fd7a:115c:a1e0::1]"),
            ],
        },
        keys: alternative(),
        changes: Vec::new(),
    }
}

fn steady(config: Config) -> Config {
    let base = Config::upgraded();
    Config {
        cursor_shape: base.cursor_shape,
        cursor_blink: base.cursor_blink,
        ..config
    }
}

fn unselected(config: Config) -> Config {
    let base = Config::upgraded();
    Config {
        selection_background: base.selection_background,
        selection_foreground: base.selection_foreground,
        ..config
    }
}

fn natural(config: Config) -> Config {
    let base = Config::upgraded();
    Config {
        cell_height: base.cell_height,
        cell_width: base.cell_width,
        ligatures: base.ligatures,
        ..config
    }
}

fn shown(config: Config) -> Config {
    Config {
        mouse: Config::upgraded().mouse,
        ..config
    }
}

fn released(config: Config) -> Config {
    let mut keys = config.keys;
    keys.set(
        Action::Fullscreen,
        Config::upgraded().keys.get(Action::Fullscreen),
    );
    keys.set(
        Action::SecureInput,
        Config::upgraded().keys.get(Action::SecureInput),
    );
    keys.set(
        Action::StartHost,
        Config::upgraded().keys.get(Action::StartHost),
    );
    keys.set(
        Action::StopHost,
        Config::upgraded().keys.get(Action::StopHost),
    );
    for action in [
        Action::SplitRight,
        Action::SplitBelow,
        Action::FocusLeft,
        Action::FocusRight,
        Action::FocusUp,
        Action::FocusDown,
        Action::EnlargePane,
        Action::EqualizePanes,
        Action::BorderLeft,
        Action::BorderRight,
        Action::BorderUp,
        Action::BorderDown,
        Action::SwapLeft,
        Action::SwapRight,
        Action::SwapUp,
        Action::SwapDown,
        Action::PaneToNewTab,
        Action::PaneToPreviousTab,
        Action::PaneToNextTab,
    ] {
        keys.set(action, Config::upgraded().keys.get(action));
    }
    Config {
        control_scope: Config::upgraded().control_scope,
        option_as_meta: Config::upgraded().option_as_meta,
        ambiguous: Config::upgraded().ambiguous,
        remote: Config::upgraded().remote,
        font_features: Config::upgraded().font_features,
        keys,
        ..steady(unselected(natural(shown(config))))
    }
}

fn holding() -> Config {
    Config {
        hold: Hold::Always,
        ..custom()
    }
}

fn shelled() -> Config {
    Config {
        program: "/usr/bin/\u{30b7}\u{30a7}\u{30eb}".to_owned(),
        arguments: vec!["-l".to_owned(), String::new(), "x".repeat(255)],
        directory: "~/\u{4f5c}\u{696d}".to_owned(),
        ..custom()
    }
}

fn confirming() -> Config {
    Config {
        paste: Paste { confirm: true },
        ..custom()
    }
}

fn change(key: &str, before: &str) -> Change {
    Change {
        key: key.to_owned(),
        before: before.to_owned(),
    }
}

fn tracking() -> Config {
    Config {
        changes: vec![
            change("font.size", "13"),
            change("font.family", "\u{30e1}\u{30a4}\u{30ea}\u{30aa}"),
        ],
        ..custom()
    }
}

fn change_record(key: &str, before: &str) -> (u16, Vec<u8>) {
    let mut value = vec![key.len() as u8];
    value.extend_from_slice(key.as_bytes());
    value.extend_from_slice(before.as_bytes());
    (CHANGE, value)
}

fn portable() -> Keys {
    let mut keys = Keys::default();
    for action in Action::ALL {
        let shortcut = keys.get(action).map(|shortcut| Shortcut {
            modifiers: if shortcut.modifiers == Modifiers::SHIFT {
                Modifiers::SHIFT
            } else if shortcut
                .modifiers
                .contains(Modifiers::CMD | Modifiers::SHIFT | Modifiers::ALT)
            {
                Modifiers::CMD | Modifiers::CTRL | Modifiers::SHIFT | Modifiers::ALT
            } else if shortcut.modifiers.contains(Modifiers::ALT) {
                Modifiers::CTRL | Modifiers::SHIFT | Modifiers::ALT
            } else if shortcut
                .modifiers
                .contains(Modifiers::CMD | Modifiers::CTRL)
            {
                Modifiers::CMD | Modifiers::CTRL | Modifiers::SHIFT
            } else {
                Modifiers::CTRL | Modifiers::SHIFT
            },
            ..shortcut
        });
        keys.set(action, shortcut);
    }
    keys.set(
        Action::Fullscreen,
        Some(Shortcut {
            modifiers: Modifiers::CTRL | Modifiers::SHIFT,
            key: Key::Named(Named::F11),
        }),
    );
    keys.set(
        Action::SplitBelow,
        Some(Shortcut {
            modifiers: Modifiers::CTRL | Modifiers::SHIFT,
            key: Key::Character('e'),
        }),
    );
    keys
}

fn sample() -> Config {
    Config {
        font_family: "Test Mono".to_owned(),
        keys: portable(),
        ..Config::default()
    }
}

fn pair(shortcut: Option<Shortcut>) -> [u8; 2] {
    shortcut.map_or([0, 0], |shortcut| {
        [
            MODIFIER_BITS
                .into_iter()
                .filter(|(modifier, _)| shortcut.modifiers.contains(*modifier))
                .map(|(_, bit)| bit)
                .sum(),
            match shortcut.key {
                Key::Character(character) => character as u8,
                Key::Named(named) => {
                    0x80 + NAMED.iter().position(|other| *other == named).unwrap() as u8
                }
            },
        ]
    })
}

fn layout(number: u8, names: &[&str], switches: usize, config: &Config) -> Vec<u8> {
    let mut bytes = b"DARTEL\x00".to_vec();
    bytes.push(number);
    bytes.extend_from_slice(&config.font_size.to_le_bytes());
    bytes.extend_from_slice(&config.padding.to_le_bytes());
    bytes.extend_from_slice(&config.columns.to_le_bytes());
    bytes.extend_from_slice(&config.lines.to_le_bytes());
    bytes.extend_from_slice(&config.scrollback.to_le_bytes());
    for rgb in [config.foreground, config.background, config.cursor]
        .iter()
        .chain(&config.ansi)
    {
        bytes.extend_from_slice(&[rgb.r, rgb.g, rgb.b]);
    }
    for name in names {
        bytes.extend_from_slice(&pair(config.keys.get(action(name))));
    }
    bytes.extend_from_slice(
        &[
            config.language as u8,
            u8::from(config.control),
            u8::from(config.clipboard_read),
        ][..switches],
    );
    bytes.push(config.font_fallback.len() as u8);
    for name in &config.font_fallback {
        bytes.push(name.len() as u8);
        bytes.extend_from_slice(name.as_bytes());
    }
    bytes.extend_from_slice(config.font_family.as_bytes());
    bytes
}

fn layout_of_0_7_2(config: &Config) -> Vec<u8> {
    layout(0x0d, &RELEASED_ACTIONS, 3, config)
}

fn layout_of_0_5_0(config: &Config) -> Vec<u8> {
    layout(0x0b, &RELEASED_ACTIONS[..32], 2, config)
}

fn layout_of_0_2_1(config: &Config) -> Vec<u8> {
    layout(0x04, &FIRST_ACTIONS, 0, config)
}

fn patched(offset: usize, bytes: &[u8]) -> Vec<u8> {
    let mut encoded = layout_of_0_7_2(&sample());
    encoded[offset..offset + bytes.len()].copy_from_slice(bytes);
    encoded
}

fn records(bytes: &[u8]) -> Records {
    let mut rest = bytes.strip_prefix(HEADER).unwrap();
    let mut records = Vec::new();
    while let Some((id, tail)) = rest.split_first_chunk::<2>() {
        let (length, tail) = tail.split_first_chunk::<4>().unwrap();
        let (value, tail) = tail.split_at(u32::from_le_bytes(*length) as usize);
        records.push((u16::from_le_bytes(*id), value.to_vec()));
        rest = tail;
    }
    records
}

fn assembled(records: &[(u16, Vec<u8>)]) -> Vec<u8> {
    let mut bytes = HEADER.to_vec();
    for (id, value) in records {
        bytes.extend_from_slice(&id.to_le_bytes());
        bytes.extend_from_slice(&(value.len() as u32).to_le_bytes());
        bytes.extend_from_slice(value);
    }
    bytes
}

fn edited(edit: impl FnOnce(&mut Records)) -> Config {
    edited_from(&custom(), edit)
}

fn edited_from(config: &Config, edit: impl FnOnce(&mut Records)) -> Config {
    let mut records = records(&config.encode());
    edit(&mut records);
    Config::decode(&assembled(&records)).unwrap()
}

fn reshelled(id: u16, value: &[u8]) -> Config {
    edited_from(&shelled(), |records| {
        for record in records.iter_mut().filter(|record| record.0 == id) {
            record.1 = value.to_vec();
        }
    })
}

fn replaced(id: u16, value: &[u8]) -> Config {
    edited(|records| {
        for record in records.iter_mut().filter(|record| record.0 == id) {
            record.1 = value.to_vec();
        }
    })
}

fn rebound(name: &str, code: [u8; 2]) -> Config {
    edited(|records| {
        for record in records
            .iter_mut()
            .filter(|record| record.0 == SHORTCUT && record.1[2..] == *name.as_bytes())
        {
            record.1[..2].copy_from_slice(&code);
        }
    })
}

fn unbound(name: &str) -> Records {
    let mut records = records(&custom().encode());
    records.retain(|record| record.0 != SHORTCUT || record.1[2..] != *name.as_bytes());
    records
}

fn shortcut_record(name: &str) -> Option<Vec<u8>> {
    records(&custom().encode())
        .into_iter()
        .find(|(id, value)| *id == SHORTCUT && value[2..] == *name.as_bytes())
        .map(|(_, value)| value)
}

fn scratch(name: &str) -> PathBuf {
    let path = env::temp_dir().join(format!("dartel-state-{}-{name}", std::process::id()));
    fs::create_dir_all(&path).unwrap();
    path
}

#[test]
fn encode_starts_with_dartel_and_the_byte_one() {
    assert_eq!(&custom().encode()[..7], b"DARTEL\x01");
}

#[test]
fn encode_writes_a_record_as_its_id_its_length_and_its_value() {
    assert_eq!(&custom().encode()[7..14], &[1, 0, 1, 0, 0, 0, 1]);
}

#[test]
fn encode_writes_the_settings_under_their_ids_and_then_one_record_for_each_action() {
    let ids: Vec<u16> = records(&custom().encode())
        .into_iter()
        .map(|record| record.0)
        .collect();
    assert_eq!(
        ids[..20],
        [
            1,
            2,
            3,
            4,
            5,
            6,
            7,
            8,
            9,
            10,
            11,
            12,
            13,
            14,
            OPTION_AS_META,
            CURSOR_SHAPE,
            CURSOR_BLINK,
            SELECTION_BACKGROUND,
            SELECTION_FOREGROUND,
            HIDE_WHILE_TYPING
        ]
    );
    assert_eq!(
        ids[20..20 + Action::ALL.len()],
        [SHORTCUT; Action::ALL.len()]
    );
}

#[test]
fn encode_writes_the_cursor_shape_and_blinking_as_one_byte_each() {
    let records = records(&custom().encode());
    assert_eq!(records[15], (CURSOR_SHAPE, vec![1]));
    assert_eq!(records[16], (CURSOR_BLINK, vec![1]));
}

#[test]
fn encode_writes_the_selection_colors_as_three_bytes_each() {
    let records = records(&custom().encode());
    assert_eq!(records[17], (SELECTION_BACKGROUND, vec![10, 11, 12]));
    assert_eq!(records[18], (SELECTION_FOREGROUND, vec![13, 14, 15]));
}

#[test]
fn encode_writes_an_empty_selection_foreground_for_the_color_of_the_text() {
    let config = Config {
        selection_foreground: None,
        ..custom()
    };
    assert_eq!(
        records(&config.encode())[18],
        (SELECTION_FOREGROUND, Vec::new())
    );
}

#[test]
fn encode_writes_the_hold_after_the_shortcuts() {
    let records = records(&holding().encode());
    assert_eq!(records[20 + Action::ALL.len()], (HOLD, vec![2]));
}

#[test]
fn encoded_hold_decodes_to_the_same_hold() {
    for hold in Hold::ALL {
        let config = Config { hold, ..custom() };
        assert_eq!(Config::decode(&config.encode()), Some(config));
    }
}

#[test]
fn decode_takes_the_upgrade_hold_for_a_byte_that_names_no_hold() {
    for value in [&[3][..], &[], &[1, 1]] {
        assert_eq!(
            edited_from(&holding(), |records| {
                for record in records.iter_mut().filter(|record| record.0 == HOLD) {
                    record.1 = value.to_vec();
                }
            })
            .hold,
            Config::upgraded().hold
        );
    }
}

#[test]
fn decode_takes_the_upgrade_hold_without_its_record() {
    assert_eq!(
        edited_from(&holding(), |records| records
            .retain(|record| record.0 != HOLD)),
        custom()
    );
}

#[test]
fn encode_writes_the_program_the_arguments_and_the_directory_after_the_hold() {
    let records = records(&shelled().encode());
    let mut arguments = vec![3, 2, b'-', b'l', 0, 255];
    arguments.extend_from_slice(&[b'x'; 255]);
    assert_eq!(
        records[21 + Action::ALL.len()..24 + Action::ALL.len()],
        [
            (PROGRAM, shelled().program.into_bytes()),
            (ARGUMENTS, arguments),
            (DIRECTORY, shelled().directory.into_bytes()),
        ]
    );
}

#[test]
fn encode_writes_the_paste_confirmation_after_the_ligatures() {
    let records = records(&confirming().encode());
    assert_eq!(
        records[26 + Action::ALL.len()..28 + Action::ALL.len()],
        [(LIGATURES, vec![0]), (PASTE_CONFIRM, vec![1])]
    );
}

#[test]
fn encoded_program_arguments_and_directory_decode_to_the_same_values() {
    assert_eq!(Config::decode(&shelled().encode()), Some(shelled()));
}

#[test]
fn upgrade_values_of_the_program_the_arguments_and_the_directory_are_empty() {
    let base = Config::upgraded();
    assert_eq!(
        (base.program, base.arguments, base.directory),
        (String::new(), Vec::new(), String::new())
    );
}

#[test]
fn decode_takes_the_upgrade_program_arguments_and_directory_without_their_records() {
    assert_eq!(
        edited_from(&shelled(), |records| records
            .retain(
                |record| ![PROGRAM, ARGUMENTS, DIRECTORY].contains(&record.0)
            )),
        custom()
    );
}

#[test]
fn decode_takes_the_upgrade_program_for_bytes_that_are_not_utf8() {
    assert_eq!(
        reshelled(PROGRAM, &[b'/', 0xFF]),
        Config {
            program: Config::upgraded().program,
            ..shelled()
        }
    );
}

#[test]
fn decode_takes_the_upgrade_directory_for_bytes_that_are_not_utf8() {
    assert_eq!(
        reshelled(DIRECTORY, &[b'~', 0xC3]),
        Config {
            directory: Config::upgraded().directory,
            ..shelled()
        }
    );
}

#[test]
fn decode_takes_the_upgrade_arguments_for_a_list_it_cannot_read() {
    let mut most = vec![33];
    for _ in 0..33 {
        most.extend_from_slice(&[1, b'a']);
    }
    for value in [
        &[][..],
        &most,
        &[1, 9, b'x'],
        &[1, 2, 0xFF, 0xFE],
        &[0, 5],
        &[1, 1, b'a', 1],
    ] {
        assert_eq!(
            reshelled(ARGUMENTS, value),
            Config {
                arguments: Config::upgraded().arguments,
                ..shelled()
            }
        );
    }
}

#[test]
fn decode_reads_thirty_two_arguments() {
    let mut value = vec![32];
    for _ in 0..32 {
        value.extend_from_slice(&[1, b'a']);
    }
    assert_eq!(reshelled(ARGUMENTS, &value).arguments, vec!["a"; 32]);
}

#[test]
fn encode_writes_the_cell_adjustments_and_ligatures_after_the_directory() {
    let records = records(&custom().encode());
    assert_eq!(
        records[24 + Action::ALL.len()..27 + Action::ALL.len()],
        [
            (CELL_HEIGHT, vec![0xFD]),
            (CELL_WIDTH, vec![2]),
            (LIGATURES, vec![0])
        ]
    );
}

#[test]
fn encoded_cell_settings_at_the_ends_of_their_range_decode_to_the_same_config() {
    for (cell_height, cell_width, ligatures) in [(-8, 32, Ligatures::On), (32, -8, Ligatures::Off)]
    {
        let config = Config {
            cell_height,
            cell_width,
            ligatures,
            ..custom()
        };
        assert_eq!(Config::decode(&config.encode()), Some(config));
    }
}

#[test]
fn decode_takes_the_upgrade_cell_settings_of_a_file_without_their_records() {
    assert_eq!(
        edited(|records| records
            .retain(|record| ![CELL_HEIGHT, CELL_WIDTH, LIGATURES].contains(&record.0))),
        natural(custom())
    );
}

#[test]
fn upgrade_cell_is_the_size_of_the_font_with_ligatures() {
    let base = Config::upgraded();
    assert_eq!(
        (base.cell_height, base.cell_width, base.ligatures),
        (0, 0, Ligatures::On)
    );
}

#[test]
fn decode_takes_the_upgrade_value_of_a_cell_adjustment_outside_its_range() {
    for (id, byte) in [
        (CELL_HEIGHT, 0xF7),
        (CELL_HEIGHT, 33),
        (CELL_WIDTH, 0xF7),
        (CELL_WIDTH, 33),
    ] {
        let decoded = replaced(id, &[byte]);
        assert_eq!(
            (decoded.cell_height, decoded.cell_width),
            if id == CELL_HEIGHT {
                (Config::upgraded().cell_height, custom().cell_width)
            } else {
                (custom().cell_height, Config::upgraded().cell_width)
            }
        );
    }
}

#[test]
fn decode_takes_the_upgrade_value_of_a_ligatures_byte_other_than_zero_or_one() {
    assert_eq!(
        replaced(LIGATURES, &[2]).ligatures,
        Config::upgraded().ligatures
    );
}

#[test]
fn decode_takes_the_upgrade_cell_settings_of_records_of_another_length() {
    for value in [&[][..], &[1, 1]] {
        let decoded = edited(|records| {
            for record in records
                .iter_mut()
                .filter(|record| [CELL_HEIGHT, CELL_WIDTH, LIGATURES].contains(&record.0))
            {
                record.1 = value.to_vec();
            }
        });
        assert_eq!(decoded, natural(custom()));
    }
}

#[test]
fn encode_writes_hiding_the_pointer_while_typing_as_one_byte() {
    assert_eq!(
        records(&custom().encode())[19],
        (HIDE_WHILE_TYPING, vec![1])
    );
    let config = Config {
        mouse: Mouse {
            hide_while_typing: false,
        },
        ..custom()
    };
    assert_eq!(records(&config.encode())[19], (HIDE_WHILE_TYPING, vec![0]));
}

#[test]
fn encoded_paste_confirmation_decodes_to_the_same_setting() {
    for confirm in [false, true] {
        let config = Config {
            paste: Paste { confirm },
            ..custom()
        };
        assert_eq!(Config::decode(&config.encode()), Some(config));
    }
}

#[test]
fn decode_takes_the_upgrade_paste_confirmation_for_a_byte_other_than_zero_or_one() {
    for value in [&[2][..], &[], &[1, 1]] {
        assert_eq!(
            edited_from(&confirming(), |records| {
                for record in records
                    .iter_mut()
                    .filter(|record| record.0 == PASTE_CONFIRM)
                {
                    record.1 = value.to_vec();
                }
            })
            .paste,
            Config::upgraded().paste
        );
    }
}

#[test]
fn decode_takes_the_upgrade_paste_confirmation_without_its_record() {
    assert_eq!(
        edited_from(&confirming(), |records| records
            .retain(|record| record.0 != PASTE_CONFIRM)),
        custom()
    );
}

#[test]
fn decode_takes_the_upgrade_paste_confirmation_from_a_released_layout() {
    assert_eq!(
        Config::decode(&layout_of_0_7_2(&confirming())),
        Some(released(custom()))
    );
}

#[test]
fn encode_writes_the_ambiguous_width_after_the_paste_confirmation_as_one_byte() {
    assert_eq!(
        records(&custom().encode())[28 + Action::ALL.len()],
        (AMBIGUOUS, vec![1])
    );
    let config = Config {
        ambiguous: Ambiguous::Narrow,
        ..custom()
    };
    assert_eq!(
        records(&config.encode())[28 + Action::ALL.len()],
        (AMBIGUOUS, vec![0])
    );
}

#[test]
fn encoded_ambiguous_width_decodes_to_the_same_setting() {
    for ambiguous in Ambiguous::ALL {
        let config = Config {
            ambiguous,
            ..custom()
        };
        assert_eq!(Config::decode(&config.encode()), Some(config));
    }
}

#[test]
fn upgrade_value_counts_ambiguous_characters_as_one_cell() {
    assert_eq!(Config::upgraded().ambiguous, Ambiguous::Narrow);
}

#[test]
fn decode_takes_the_upgrade_ambiguous_width_without_its_record() {
    assert_eq!(
        edited(|records| records.retain(|record| record.0 != AMBIGUOUS)),
        Config {
            ambiguous: Config::upgraded().ambiguous,
            ..custom()
        }
    );
}

#[test]
fn decode_takes_the_upgrade_ambiguous_width_for_a_byte_other_than_zero_or_one() {
    assert_eq!(
        replaced(AMBIGUOUS, &[2]).ambiguous,
        Config::upgraded().ambiguous
    );
}

#[test]
fn decode_takes_the_upgrade_ambiguous_width_for_a_record_of_another_length() {
    for value in [&[][..], &[1, 1]] {
        assert_eq!(
            replaced(AMBIGUOUS, value).ambiguous,
            Config::upgraded().ambiguous
        );
    }
}

#[test]
fn decode_takes_the_upgrade_ambiguous_width_from_a_released_layout() {
    assert_eq!(
        Config::decode(&layout_of_0_7_2(&custom())).map(|config| config.ambiguous),
        Some(Config::upgraded().ambiguous)
    );
}

#[test]
fn encode_writes_the_remote_port_and_an_ipv6_bind_after_the_ambiguous_width() {
    assert_eq!(
        records(&custom().encode())[29 + Action::ALL.len()..31 + Action::ALL.len()],
        [
            (REMOTE_PORT, vec![0xAE, 0x08]),
            (REMOTE_BIND, TAILNET.to_vec())
        ]
    );
}

#[test]
fn encode_writes_an_ipv4_bind_as_four_bytes() {
    let config = Config {
        remote: Remote {
            port: 7422,
            bind: IpAddr::V4(Ipv4Addr::new(100, 64, 0, 1)),
            hosts: Vec::new(),
        },
        ..custom()
    };
    assert_eq!(
        records(&config.encode())[30 + Action::ALL.len()],
        (REMOTE_BIND, vec![100, 64, 0, 1])
    );
}

#[test]
fn encoded_remote_settings_decode_to_the_same_setting() {
    for remote in [
        Remote {
            port: 1,
            bind: IpAddr::V4(Ipv4Addr::UNSPECIFIED),
            hosts: Vec::new(),
        },
        Remote {
            port: 65_535,
            bind: IpAddr::V6(Ipv6Addr::UNSPECIFIED),
            hosts: Vec::new(),
        },
    ] {
        let config = Config { remote, ..custom() };
        assert_eq!(Config::decode(&config.encode()), Some(config));
    }
}

#[test]
fn upgrade_value_listens_on_port_7422_of_every_ipv4_address() {
    assert_eq!(
        Config::upgraded().remote,
        Remote {
            port: 7422,
            bind: IpAddr::V4(Ipv4Addr::UNSPECIFIED),
            hosts: Vec::new(),
        }
    );
}

#[test]
fn decode_takes_the_upgrade_remote_settings_without_their_records() {
    assert_eq!(
        edited(|records| records.retain(|record| ![REMOTE_PORT, REMOTE_BIND].contains(&record.0))),
        Config {
            remote: Remote {
                hosts: custom().remote.hosts,
                ..Config::upgraded().remote
            },
            ..custom()
        }
    );
}

#[test]
fn decode_takes_the_upgrade_remote_port_for_port_zero() {
    assert_eq!(
        replaced(REMOTE_PORT, &[0, 0]).remote,
        Remote {
            port: Config::upgraded().remote.port,
            ..custom().remote
        }
    );
}

#[test]
fn decode_takes_the_upgrade_remote_port_for_a_record_of_another_length() {
    for value in [&[][..], &[0xAE], &[0xAE, 0x08, 0]] {
        assert_eq!(
            replaced(REMOTE_PORT, value).remote,
            Remote {
                port: Config::upgraded().remote.port,
                ..custom().remote
            }
        );
    }
}

#[test]
fn decode_takes_the_upgrade_remote_bind_for_a_record_of_another_length() {
    for value in [
        &[][..],
        &[127, 0, 0],
        &[127, 0, 0, 1, 0],
        &[0; 15],
        &[0; 17],
    ] {
        assert_eq!(
            replaced(REMOTE_BIND, value).remote,
            Remote {
                bind: Config::upgraded().remote.bind,
                ..custom().remote
            }
        );
    }
}

#[test]
fn decode_takes_the_upgrade_remote_settings_from_a_released_layout() {
    assert_eq!(
        Config::decode(&layout_of_0_7_2(&custom())).map(|config| config.remote),
        Some(Config::upgraded().remote)
    );
}

#[test]
fn encode_writes_the_remote_hosts_after_the_bind() {
    assert_eq!(
        records(&custom().encode())[31 + Action::ALL.len()],
        (
            REMOTE_HOSTS,
            hosts_record(&[
                ("\u{4ed5}\u{4e8b}".as_bytes(), b"box.local:2200"),
                (b"v6", b"[fd7a:115c:a1e0::1]"),
            ])
        )
    );
}

#[test]
fn encode_writes_the_font_features_after_the_remote_hosts() {
    assert_eq!(
        records(&custom().encode())[32 + Action::ALL.len()],
        (FONT_FEATURES, b"zero\x01\x00cv01\x02\x01".to_vec())
    );
}

#[test]
fn encode_writes_no_font_features_as_an_empty_record() {
    let config = Config {
        font_features: Vec::new(),
        ..custom()
    };
    assert_eq!(
        records(&config.encode())[32 + Action::ALL.len()],
        (FONT_FEATURES, Vec::new())
    );
}

#[test]
fn upgrade_value_has_no_font_features() {
    assert_eq!(Config::upgraded().font_features, []);
}

#[test]
fn decode_takes_the_upgrade_font_features_from_a_file_of_the_previous_records() {
    assert_eq!(
        edited(|records| records.retain(|record| record.0 != FONT_FEATURES)),
        Config {
            font_features: Config::upgraded().font_features,
            ..custom()
        }
    );
}

#[test]
fn decode_takes_the_upgrade_font_features_for_a_list_it_cannot_read() {
    let most: Vec<u8> = (10..43u8)
        .flat_map(|index| [b'c', b'v', b'0' + index / 10, b'0' + index % 10, 1, 0])
        .collect();
    for value in [&most[..], b"zero\x01", b"zero\x01\x00c", b"ze o\x01\x00"] {
        assert_eq!(
            replaced(FONT_FEATURES, value).font_features,
            Config::upgraded().font_features
        );
    }
}

#[test]
fn decode_keeps_the_first_of_two_font_features_with_one_name() {
    assert_eq!(
        replaced(FONT_FEATURES, b"cv01\x02\x00zero\x01\x00cv01\x03\x00").font_features,
        [feature(*b"cv01", 2), feature(*b"zero", 1)]
    );
}

#[test]
fn encode_writes_the_control_scope_after_the_font_features_as_the_index_of_its_value() {
    for (index, scope) in Scope::ALL.into_iter().enumerate() {
        let config = Config {
            control_scope: scope,
            ..custom()
        };
        assert_eq!(
            records(&config.encode())[33 + Action::ALL.len()..],
            [(CONTROL_SCOPE, vec![index as u8])]
        );
    }
}

#[test]
fn encoded_control_scope_decodes_to_the_same_scope() {
    for scope in Scope::ALL {
        let config = Config {
            control_scope: scope,
            ..custom()
        };
        assert_eq!(Config::decode(&config.encode()), Some(config));
    }
}

#[test]
fn upgrade_value_lets_the_control_socket_reach_every_tab() {
    assert_eq!(Config::upgraded().control_scope, Scope::Every);
}

#[test]
fn decode_takes_the_upgrade_control_scope_from_a_file_of_the_previous_records() {
    assert_eq!(
        edited(|records| records.retain(|record| record.0 != CONTROL_SCOPE)),
        Config {
            control_scope: Config::upgraded().control_scope,
            ..custom()
        }
    );
}

#[test]
fn decode_takes_the_upgrade_control_scope_for_a_value_it_cannot_read() {
    for value in [&[][..], &[3], &[255], &[0, 0]] {
        assert_eq!(
            replaced(CONTROL_SCOPE, value).control_scope,
            Config::upgraded().control_scope
        );
    }
}

#[test]
fn decode_takes_the_upgrade_control_scope_from_a_released_layout() {
    assert_eq!(
        Config::decode(&layout_of_0_7_2(&custom())).map(|config| config.control_scope),
        Some(Config::upgraded().control_scope)
    );
}

#[test]
fn encode_writes_no_hosts_as_a_zero_count() {
    let mut config = custom();
    config.remote.hosts.clear();
    assert_eq!(
        records(&config.encode())[31 + Action::ALL.len()],
        (REMOTE_HOSTS, vec![0])
    );
}

#[test]
fn encoded_remote_hosts_decode_to_the_same_hosts() {
    assert_eq!(
        Config::decode(&custom().encode()).map(|config| config.remote.hosts),
        Some(custom().remote.hosts)
    );
}

#[test]
fn upgrade_value_has_no_hosts() {
    assert_eq!(Config::upgraded().remote.hosts, []);
}

#[test]
fn decode_takes_the_upgrade_hosts_from_a_file_of_the_previous_records() {
    assert_eq!(
        edited(|records| records.retain(|record| record.0 != REMOTE_HOSTS)),
        Config {
            remote: Remote {
                hosts: Config::upgraded().remote.hosts,
                ..custom().remote
            },
            ..custom()
        }
    );
}

#[test]
fn decode_takes_the_upgrade_hosts_from_a_released_layout() {
    assert_eq!(
        Config::decode(&layout_of_0_7_2(&custom())).map(|config| config.remote.hosts),
        Some(Config::upgraded().remote.hosts)
    );
}

#[test]
fn decode_takes_the_upgrade_hosts_for_a_list_it_cannot_read() {
    let mut most = vec![65];
    for _ in 0..65 {
        most.extend_from_slice(&[1, b'a', 1, b'b']);
    }
    let mut trailing = hosts_record(&[(b"work", b"box")]);
    trailing.push(0);
    for value in [
        Vec::new(),
        most,
        trailing,
        vec![1, 4, b'w'],
        vec![1, 4, b'w', b'o', b'r', b'k'],
        vec![1, 4, b'w', b'o', b'r', b'k', 9, b'b'],
        hosts_record(&[(b"", b"box")]),
        hosts_record(&[(b"work", b"")]),
        hosts_record(&[(&[0xFF, 0xFE], b"box")]),
        hosts_record(&[(b"work", &[b'b', 0xC3])]),
        hosts_record(&[(b"work", b"box:0")]),
        hosts_record(&[(b"work", b"#box")]),
    ] {
        assert_eq!(
            replaced(REMOTE_HOSTS, &value).remote.hosts,
            Config::upgraded().remote.hosts
        );
    }
}

#[test]
fn decode_reads_sixty_four_hosts() {
    let mut value = vec![64];
    for index in 0..64u8 {
        value.extend_from_slice(&[1, index, 1, b'b']);
    }
    assert_eq!(replaced(REMOTE_HOSTS, &value).remote.hosts.len(), 64);
}

#[test]
fn decode_keeps_the_first_of_two_hosts_with_one_name() {
    assert_eq!(
        replaced(
            REMOTE_HOSTS,
            &hosts_record(&[(b"work", b"a"), (b"home", b"b"), (b"work", b"c")])
        )
        .remote
        .hosts,
        [host("work", "a"), host("home", "b")]
    );
}

#[test]
fn encode_writes_the_two_bytes_of_a_shortcut_before_the_name_of_its_action() {
    let records = records(&custom().encode());
    assert_eq!(records[20], (SHORTCUT, b"\x08apaste".to_vec()));
    assert_eq!(records[21], (SHORTCUT, b"\x0a\x93copy".to_vec()));
}

#[test]
fn encode_writes_two_zero_bytes_for_an_action_without_a_shortcut() {
    assert_eq!(records(&custom().encode())[23].1, b"\x00\x00search");
}

#[test]
fn encode_writes_option_as_meta_as_the_index_of_its_value() {
    for (index, meta) in Meta::ALL.into_iter().enumerate() {
        let config = Config {
            option_as_meta: meta,
            ..custom()
        };
        assert_eq!(
            records(&config.encode())[14],
            (OPTION_AS_META, vec![index as u8])
        );
    }
}

#[test]
fn encoded_config_decodes_to_the_same_config() {
    assert_eq!(Config::decode(&custom().encode()), Some(custom()));
}

#[test]
fn decode_skips_a_record_with_an_unknown_id() {
    assert_eq!(
        edited(|records| records.insert(3, (999, vec![1, 2, 3]))),
        custom()
    );
}

#[test]
fn decode_skips_the_shortcut_of_an_unknown_action() {
    assert_eq!(
        edited(|records| records.push((SHORTCUT, b"\x08zno-such-action".to_vec()))),
        custom()
    );
}

#[test]
fn decode_reads_the_shortcuts_in_any_order() {
    assert_eq!(edited(|records| records[20..].reverse()), custom());
}

#[test]
fn decode_takes_the_upgrade_value_of_a_setting_without_a_record() {
    assert_eq!(
        edited(|records| records.retain(|record| record.0 != FONT_SIZE)),
        Config {
            font_size: Config::upgraded().font_size,
            ..custom()
        }
    );
}

#[test]
fn decode_takes_the_upgrade_shortcut_of_an_action_without_a_record() {
    assert_eq!(
        Config::decode(&assembled(&unbound("paste")))
            .unwrap()
            .keys
            .get(Action::Paste),
        Config::upgraded().keys.get(Action::Paste)
    );
}

#[test]
fn decode_of_a_header_without_records_is_the_upgrade_base() {
    assert_eq!(Config::decode(HEADER), Some(Config::upgraded()));
}

#[test]
fn decode_takes_the_upgrade_value_of_an_unknown_language() {
    assert_eq!(
        replaced(LANGUAGE, &[2]).language,
        Config::upgraded().language
    );
}

#[test]
fn decode_takes_the_upgrade_value_of_option_as_meta_without_its_record() {
    assert_eq!(
        edited(|records| records.retain(|record| record.0 != OPTION_AS_META)),
        Config {
            option_as_meta: Config::upgraded().option_as_meta,
            ..custom()
        }
    );
}

#[test]
fn upgrade_value_of_option_as_meta_is_the_left_option_key() {
    assert_eq!(Config::upgraded().option_as_meta, Meta::Left);
}

#[test]
fn decode_takes_the_upgrade_value_of_option_as_meta_past_the_four_values() {
    for byte in [4, 0xFF] {
        assert_eq!(
            replaced(OPTION_AS_META, &[byte]),
            Config {
                option_as_meta: Config::upgraded().option_as_meta,
                ..custom()
            }
        );
    }
}

#[test]
fn decode_takes_the_upgrade_value_of_option_as_meta_of_another_length() {
    for value in [&[][..], &[1, 1]] {
        assert_eq!(
            replaced(OPTION_AS_META, value).option_as_meta,
            Config::upgraded().option_as_meta
        );
    }
}

#[test]
fn decode_takes_the_upgrade_value_of_a_switch_other_than_zero_or_one() {
    assert_eq!(replaced(CONTROL, &[2]).control, Config::upgraded().control);
    assert_eq!(
        replaced(CLIPBOARD_READ, &[2]).clipboard_read,
        Config::upgraded().clipboard_read
    );
}

#[test]
fn decode_takes_the_upgrade_cursor_of_a_file_without_its_records() {
    assert_eq!(
        edited(|records| records.retain(|record| ![CURSOR_SHAPE, CURSOR_BLINK].contains(&record.0))),
        steady(custom())
    );
}

#[test]
fn upgrade_cursor_is_a_steady_block() {
    let base = Config::upgraded();
    assert_eq!(
        (base.cursor_shape, base.cursor_blink),
        (CursorShape::Block, false)
    );
}

#[test]
fn decode_takes_the_upgrade_value_of_a_cursor_shape_past_the_three() {
    assert_eq!(
        replaced(CURSOR_SHAPE, &[3]).cursor_shape,
        Config::upgraded().cursor_shape
    );
}

#[test]
fn decode_takes_the_upgrade_value_of_a_cursor_blink_byte_other_than_zero_or_one() {
    assert_eq!(
        replaced(CURSOR_BLINK, &[2]).cursor_blink,
        Config::upgraded().cursor_blink
    );
}

#[test]
fn decode_takes_the_upgrade_cursor_of_records_of_another_length() {
    let decoded = edited(|records| {
        for record in records
            .iter_mut()
            .filter(|record| [CURSOR_SHAPE, CURSOR_BLINK].contains(&record.0))
        {
            record.1.push(0);
        }
    });
    assert_eq!(decoded, steady(custom()));
}

#[test]
fn upgrade_value_keeps_the_pointer_while_typing() {
    assert!(!Config::upgraded().mouse.hide_while_typing);
}

#[test]
fn decode_reads_hiding_the_pointer_while_typing_from_its_record() {
    for hide_while_typing in [false, true] {
        let config = Config {
            mouse: Mouse { hide_while_typing },
            ..custom()
        };
        assert_eq!(Config::decode(&config.encode()), Some(config));
    }
}

#[test]
fn decode_keeps_the_pointer_while_typing_for_a_file_without_its_record() {
    assert_eq!(
        edited(|records| records.retain(|record| record.0 != HIDE_WHILE_TYPING)),
        shown(custom())
    );
}

#[test]
fn decode_keeps_the_pointer_while_typing_for_a_byte_other_than_zero_or_one() {
    assert_eq!(replaced(HIDE_WHILE_TYPING, &[2]), shown(custom()));
}

#[test]
fn decode_keeps_the_pointer_while_typing_for_a_record_of_another_length() {
    assert_eq!(replaced(HIDE_WHILE_TYPING, &[1, 0]), shown(custom()));
    assert_eq!(replaced(HIDE_WHILE_TYPING, &[]), shown(custom()));
}

#[test]
fn decode_reads_an_empty_selection_foreground_as_the_color_of_the_text() {
    assert_eq!(
        replaced(SELECTION_FOREGROUND, &[]),
        Config {
            selection_foreground: None,
            ..custom()
        }
    );
}

#[test]
fn decode_takes_the_upgrade_selection_colors_of_a_file_without_their_records() {
    assert_eq!(
        edited(|records| records.retain(|record| {
            ![SELECTION_BACKGROUND, SELECTION_FOREGROUND].contains(&record.0)
        })),
        unselected(custom())
    );
}

#[test]
fn upgrade_selection_colors_are_the_earlier_blue_behind_the_color_of_the_text() {
    let base = Config::upgraded();
    assert_eq!(
        (base.selection_background, base.selection_foreground),
        (Rgb::new(0x26, 0x4F, 0x78), None)
    );
}

#[test]
fn decode_takes_the_upgrade_selection_colors_of_records_of_another_length() {
    let decoded = edited(|records| {
        for record in records
            .iter_mut()
            .filter(|record| [SELECTION_BACKGROUND, SELECTION_FOREGROUND].contains(&record.0))
        {
            record.1.push(0);
        }
    });
    assert_eq!(decoded, unselected(custom()));
}

#[test]
fn decode_takes_the_upgrade_selection_foreground_of_a_record_shorter_than_a_color() {
    assert_eq!(
        replaced(SELECTION_FOREGROUND, &[1, 2]).selection_foreground,
        Config::upgraded().selection_foreground
    );
}

#[test]
fn decode_takes_the_upgrade_value_of_a_size_outside_its_range() {
    let base = Config::upgraded();
    assert_eq!(
        replaced(FONT_SIZE, &200.0_f64.to_le_bytes()).font_size,
        base.font_size
    );
    assert_eq!(
        replaced(PADDING, &f64::NAN.to_le_bytes()).padding,
        base.padding
    );
    assert_eq!(
        replaced(COLUMNS, &1_u16.to_le_bytes()).columns,
        base.columns
    );
    assert_eq!(replaced(LINES, &0_u16.to_le_bytes()).lines, base.lines);
    assert_eq!(
        replaced(SCROLLBACK, &2_000_000_u32.to_le_bytes()).scrollback,
        base.scrollback
    );
}

#[test]
fn decode_keeps_the_other_settings_beside_a_value_it_cannot_take() {
    assert_eq!(
        replaced(COLUMNS, &1_u16.to_le_bytes()),
        Config {
            columns: Config::upgraded().columns,
            ..custom()
        }
    );
}

#[test]
fn decode_takes_the_upgrade_value_of_a_record_of_another_length() {
    let base = Config::upgraded();
    assert_eq!(replaced(LANGUAGE, &[]).language, base.language);
    assert_eq!(
        replaced(FONT_SIZE, &[0, 0, 0x30, 0x40]).font_size,
        base.font_size
    );
    assert_eq!(replaced(FOREGROUND, &[1, 2]).foreground, base.foreground);
    assert_eq!(replaced(ANSI, &[7; 47]).ansi, base.ansi);
}

#[test]
fn decode_takes_the_upgrade_font_family_for_bytes_that_are_not_utf8() {
    assert_eq!(
        replaced(FONT_FAMILY, &[0xFF]).font_family,
        Config::upgraded().font_family
    );
}

#[test]
fn decode_takes_the_upgrade_font_family_for_an_empty_name() {
    assert_eq!(
        replaced(FONT_FAMILY, &[]).font_family,
        Config::upgraded().font_family
    );
}

#[test]
fn decode_keeps_the_first_of_repeated_fallback_fonts() {
    assert_eq!(
        replaced(FONT_FALLBACK, &[3, 1, b'a', 1, b'b', 1, b'a']).font_fallback,
        ["a", "b"]
    );
}

#[test]
fn decode_keeps_a_shortcut_without_a_modifier() {
    assert_eq!(
        rebound("paste", [0, b'v']).keys.get(Action::Paste),
        Some(Shortcut {
            modifiers: Modifiers::NONE,
            key: Key::Character('v'),
        })
    );
}

#[test]
fn decode_takes_the_upgrade_fallback_fonts_for_a_list_it_cannot_read() {
    for value in [
        &[17][..],
        &[1, 0],
        &[1, 9, b'x'],
        &[1, 2, 0xFF, 0xFE],
        &[0, 5],
    ] {
        assert_eq!(
            replaced(FONT_FALLBACK, value).font_fallback,
            Config::upgraded().font_fallback
        );
    }
}

#[test]
fn decode_takes_the_upgrade_shortcut_for_two_bytes_that_name_no_shortcut() {
    for code in [
        [16, b'v'],
        [6, b'V'],
        [6, 0],
        [6, 0x20],
        [6, 0x7F],
        [6, 0x80 + 27],
    ] {
        assert_eq!(
            rebound("paste", code).keys.get(Action::Paste),
            Config::upgraded().keys.get(Action::Paste)
        );
    }
}

#[test]
fn decode_reads_two_zero_bytes_as_no_shortcut() {
    assert_eq!(rebound("paste", [0, 0]).keys.get(Action::Paste), None);
}

#[test]
fn decode_keeps_the_records_before_the_cut_of_a_truncated_file() {
    let encoded = custom().encode();
    let cut = 7
        + records(&encoded)[..5]
            .iter()
            .map(|record| 6 + record.1.len())
            .sum::<usize>()
        + 9;
    let base = Config::upgraded();
    assert_eq!(
        Config::decode(&encoded[..cut]),
        Some(Config {
            language: Language::Japanese,
            control: true,
            clipboard_read: true,
            font_family: custom().font_family,
            font_fallback: custom().font_fallback,
            ..base
        })
    );
}

#[test]
fn decode_rejects_a_file_cut_inside_the_header() {
    assert_eq!(Config::decode(b"DARTEL"), None);
}

#[test]
fn decode_drops_the_shortcut_of_the_later_of_two_actions_with_one_shortcut() {
    let keys = rebound("copy", *b"\x08a").keys;
    assert_eq!(keys.get(Action::Paste), alternative().get(Action::Paste));
    assert_eq!(keys.get(Action::Copy), None);
}

#[test]
fn decode_leaves_an_action_without_a_record_unbound_when_another_holds_its_upgrade_shortcut() {
    let mut records = unbound("copy-mode");
    let taken = pair(Config::upgraded().keys.get(Action::CopyMode));
    records[20].1[..2].copy_from_slice(&taken);
    let keys = Config::decode(&assembled(&records)).unwrap().keys;
    assert_eq!(
        keys.get(Action::Paste),
        Config::upgraded().keys.get(Action::CopyMode)
    );
    assert_eq!(keys.get(Action::CopyMode), None);
}

#[test]
fn encode_writes_the_fullscreen_shortcut_in_a_shortcut_record() {
    assert_eq!(
        shortcut_record("fullscreen"),
        Some(b"\x087fullscreen".to_vec())
    );
}

#[test]
fn decode_reads_the_fullscreen_shortcut_from_its_record() {
    assert_eq!(
        Config::decode(&custom().encode())
            .unwrap()
            .keys
            .get(Action::Fullscreen),
        custom().keys.get(Action::Fullscreen)
    );
}

#[test]
fn decode_gives_fullscreen_its_upgrade_shortcut_without_its_record() {
    let keys = Config::decode(&assembled(&unbound("fullscreen")))
        .unwrap()
        .keys;
    assert_eq!(
        keys.get(Action::Fullscreen),
        Config::upgraded().keys.get(Action::Fullscreen)
    );
}

#[test]
fn decode_gives_fullscreen_its_upgrade_shortcut_for_a_record_with_a_key_that_is_not_one() {
    assert_eq!(
        rebound("fullscreen", [8, 0x80 + 27])
            .keys
            .get(Action::Fullscreen),
        Config::upgraded().keys.get(Action::Fullscreen)
    );
}

#[test]
fn encode_writes_the_secure_input_shortcut_in_a_shortcut_record() {
    assert_eq!(
        shortcut_record("secure-input"),
        Some(b"\x088secure-input".to_vec())
    );
}

#[test]
fn decode_reads_the_secure_input_shortcut_from_its_record() {
    assert_eq!(
        Config::decode(&custom().encode())
            .unwrap()
            .keys
            .get(Action::SecureInput),
        custom().keys.get(Action::SecureInput)
    );
}

#[test]
fn decode_leaves_secure_input_unbound_without_its_record() {
    let keys = Config::decode(&assembled(&unbound("secure-input")))
        .unwrap()
        .keys;
    assert_eq!(keys.get(Action::SecureInput), None);
}

#[test]
fn decode_leaves_secure_input_unbound_for_a_record_with_a_key_that_is_not_one() {
    assert_eq!(
        rebound("secure-input", [8, 0x80 + 27])
            .keys
            .get(Action::SecureInput),
        None
    );
}

#[test]
fn encode_writes_the_start_host_shortcut_in_a_shortcut_record() {
    assert_eq!(
        shortcut_record("start-host"),
        Some(b"\x089start-host".to_vec())
    );
}

#[test]
fn decode_reads_the_start_host_shortcut_from_its_record() {
    assert_eq!(
        Config::decode(&custom().encode())
            .unwrap()
            .keys
            .get(Action::StartHost),
        custom().keys.get(Action::StartHost)
    );
}

#[test]
fn decode_leaves_start_host_unbound_without_its_record() {
    let keys = Config::decode(&assembled(&unbound("start-host")))
        .unwrap()
        .keys;
    assert_eq!(keys.get(Action::StartHost), None);
}

#[test]
fn decode_leaves_start_host_unbound_for_a_record_with_a_key_that_is_not_one() {
    assert_eq!(
        rebound("start-host", [8, 0x80 + 27])
            .keys
            .get(Action::StartHost),
        None
    );
}

#[test]
fn encode_writes_the_stop_host_shortcut_in_a_shortcut_record() {
    assert_eq!(
        shortcut_record("stop-host"),
        Some(b"\x08,stop-host".to_vec())
    );
}

#[test]
fn decode_reads_the_stop_host_shortcut_from_its_record() {
    assert_eq!(
        Config::decode(&custom().encode())
            .unwrap()
            .keys
            .get(Action::StopHost),
        custom().keys.get(Action::StopHost)
    );
}

#[test]
fn decode_leaves_stop_host_unbound_without_its_record() {
    let keys = Config::decode(&assembled(&unbound("stop-host")))
        .unwrap()
        .keys;
    assert_eq!(keys.get(Action::StopHost), None);
}

#[test]
fn decode_leaves_stop_host_unbound_for_a_record_with_a_key_that_is_not_one() {
    assert_eq!(
        rebound("stop-host", [8, 0x80 + 27])
            .keys
            .get(Action::StopHost),
        None
    );
}

#[test]
fn encode_writes_the_enlarge_pane_shortcut_in_a_shortcut_record() {
    assert_eq!(
        shortcut_record("enlarge-pane"),
        Some(b"\x08=enlarge-pane".to_vec())
    );
}

#[test]
fn decode_reads_the_enlarge_pane_shortcut_from_its_record() {
    assert_eq!(
        Config::decode(&custom().encode())
            .unwrap()
            .keys
            .get(Action::EnlargePane),
        custom().keys.get(Action::EnlargePane)
    );
}

#[test]
fn encode_writes_the_shortcut_of_a_pane_move_in_a_shortcut_record() {
    assert_eq!(
        shortcut_record("pane-to-next-tab"),
        Some(b"\x08(pane-to-next-tab".to_vec())
    );
}

#[test]
fn decode_reads_the_shortcuts_of_the_pane_actions_from_their_records() {
    let decoded = Config::decode(&custom().encode()).unwrap().keys;
    for action in [
        Action::EqualizePanes,
        Action::BorderLeft,
        Action::BorderRight,
        Action::BorderUp,
        Action::BorderDown,
        Action::SwapLeft,
        Action::SwapRight,
        Action::SwapUp,
        Action::SwapDown,
        Action::PaneToNewTab,
        Action::PaneToPreviousTab,
        Action::PaneToNextTab,
    ] {
        assert_eq!(decoded.get(action), custom().keys.get(action));
    }
}

#[test]
fn decode_gives_a_border_move_its_upgrade_shortcut_without_its_record() {
    let keys = Config::decode(&assembled(&unbound("border-left")))
        .unwrap()
        .keys;
    assert_eq!(
        keys.get(Action::BorderLeft),
        Config::upgraded().keys.get(Action::BorderLeft)
    );
}

#[test]
fn decode_leaves_a_pane_move_unbound_without_its_record() {
    let keys = Config::decode(&assembled(&unbound("pane-to-new-tab")))
        .unwrap()
        .keys;
    assert_eq!(keys.get(Action::PaneToNewTab), None);
}

#[test]
fn decode_gives_a_split_its_upgrade_shortcut_without_its_record() {
    let keys = Config::decode(&assembled(&unbound("split-below")))
        .unwrap()
        .keys;
    assert_eq!(
        keys.get(Action::SplitBelow),
        Config::upgraded().keys.get(Action::SplitBelow)
    );
}

#[test]
fn decode_reads_the_layout_of_0_6_0_to_0_7_2() {
    assert_eq!(
        Config::decode(&layout_of_0_7_2(&custom())),
        Some(released(custom()))
    );
}

#[test]
fn decode_reads_the_layout_of_0_3_0_to_0_5_0() {
    let base = Config::upgraded();
    let mut keys = released(custom()).keys;
    keys.set(Action::CopyMode, base.keys.get(Action::CopyMode));
    assert_eq!(
        Config::decode(&layout_of_0_5_0(&custom())),
        Some(Config {
            clipboard_read: base.clipboard_read,
            keys,
            ..released(custom())
        })
    );
}

#[test]
fn decode_reads_the_layout_of_0_2_0_and_0_2_1() {
    let base = Config::upgraded();
    let mut keys = base.keys;
    for name in FIRST_ACTIONS {
        keys.set(action(name), custom().keys.get(action(name)));
    }
    assert_eq!(
        Config::decode(&layout_of_0_2_1(&custom())),
        Some(Config {
            language: base.language,
            control: base.control,
            clipboard_read: base.clipboard_read,
            keys,
            ..released(custom())
        })
    );
}

#[test]
fn decode_leaves_an_action_added_after_a_released_layout_unbound_when_its_shortcut_is_taken() {
    let mut keys = custom().keys;
    keys.set(Action::Paste, Config::upgraded().keys.get(Action::CopyMode));
    let decoded = Config::decode(&layout_of_0_5_0(&Config { keys, ..custom() }))
        .unwrap()
        .keys;
    assert_eq!(
        decoded.get(Action::Paste),
        Config::upgraded().keys.get(Action::CopyMode)
    );
    assert_eq!(decoded.get(Action::CopyMode), None);
}

#[test]
fn decode_rejects_a_layout_that_no_release_wrote() {
    assert_eq!(Config::decode(&patched(7, &[0x0c])), None);
}

#[test]
fn decode_rejects_another_magic() {
    assert_eq!(Config::decode(&patched(7, &[1])), None);
}

#[test]
fn decode_rejects_a_truncated_released_layout() {
    let encoded = layout_of_0_7_2(&sample());
    for length in [0, 7, 15, 23, 25, 27, 31, 88, 154, 155, 156, 157, 158] {
        assert_eq!(Config::decode(&encoded[..length]), None);
    }
}

#[test]
fn decode_reads_an_empty_font_family_in_a_released_layout_as_the_upgrade_family() {
    let base = Config::upgraded();
    assert_eq!(
        Config::decode(&layout_of_0_7_2(&Config {
            font_family: String::new(),
            ..base.clone()
        })),
        Some(base)
    );
}

#[test]
fn decode_keeps_the_first_of_repeated_fallback_fonts_in_a_released_layout() {
    let config = Config {
        font_fallback: vec![
            "IPAGothic".to_owned(),
            "Unifont".to_owned(),
            "IPAGothic".to_owned(),
        ],
        ..sample()
    };
    assert_eq!(
        Config::decode(&layout_of_0_7_2(&config))
            .unwrap()
            .font_fallback,
        ["IPAGothic", "Unifont"]
    );
}

#[test]
fn decode_keeps_a_shortcut_without_a_modifier_in_a_released_layout() {
    assert_eq!(
        Config::decode(&patched(89, &[0, b'v']))
            .unwrap()
            .keys
            .get(Action::Paste),
        Some(Shortcut {
            modifiers: Modifiers::NONE,
            key: Key::Character('v'),
        })
    );
}

#[test]
fn decode_rejects_an_unknown_language_in_a_released_layout() {
    assert_eq!(Config::decode(&patched(155, &[2])), None);
}

#[test]
fn decode_rejects_a_control_byte_other_than_zero_or_one_in_a_released_layout() {
    assert_eq!(Config::decode(&patched(156, &[2])), None);
}

#[test]
fn decode_rejects_a_clipboard_read_byte_other_than_zero_or_one_in_a_released_layout() {
    assert_eq!(Config::decode(&patched(157, &[2])), None);
}

#[test]
fn decode_rejects_more_than_sixteen_fallback_fonts_in_a_released_layout() {
    assert_eq!(Config::decode(&patched(158, &[17])), None);
}

#[test]
fn decode_rejects_an_empty_fallback_font_name_in_a_released_layout() {
    assert_eq!(Config::decode(&patched(158, &[1, 0])), None);
}

#[test]
fn decode_rejects_a_fallback_font_name_cut_by_the_end_of_a_released_layout() {
    assert_eq!(Config::decode(&patched(158, &[1, 9])), None);
}

#[test]
fn decode_rejects_a_fallback_font_name_that_is_not_utf8_in_a_released_layout() {
    assert_eq!(Config::decode(&patched(158, &[1, 2, 0xFF, 0xFE])), None);
}

#[test]
fn decode_reads_two_zero_bytes_as_no_shortcut_in_a_released_layout() {
    assert_eq!(
        Config::decode(&patched(89, &[0, 0]))
            .unwrap()
            .keys
            .get(Action::Paste),
        None
    );
}

#[test]
fn decode_rejects_modifiers_outside_the_four_in_a_released_layout() {
    assert_eq!(Config::decode(&patched(89, &[16, b'v'])), None);
}

#[test]
fn decode_rejects_an_uppercase_letter_in_a_released_layout() {
    assert_eq!(Config::decode(&patched(89, &[6, b'V'])), None);
}

#[test]
fn decode_rejects_a_byte_that_is_no_key_in_a_released_layout() {
    for key in [0, 0x20, 0x7F] {
        assert_eq!(Config::decode(&patched(89, &[6, key])), None);
    }
}

#[test]
fn decode_rejects_a_named_key_past_the_list_in_a_released_layout() {
    assert_eq!(Config::decode(&patched(89, &[6, 0x80 + 27])), None);
}

#[test]
fn decode_rejects_two_actions_with_one_shortcut_in_a_released_layout() {
    assert_eq!(Config::decode(&patched(89, &[6, b'c'])), None);
}

#[test]
fn decode_rejects_a_font_size_outside_the_range_in_a_released_layout() {
    assert_eq!(Config::decode(&patched(8, &200.0_f64.to_le_bytes())), None);
}

#[test]
fn decode_rejects_a_padding_outside_the_range_in_a_released_layout() {
    assert_eq!(Config::decode(&patched(16, &f64::NAN.to_le_bytes())), None);
}

#[test]
fn decode_rejects_columns_outside_the_range_in_a_released_layout() {
    assert_eq!(Config::decode(&patched(24, &1_u16.to_le_bytes())), None);
}

#[test]
fn decode_rejects_lines_outside_the_range_in_a_released_layout() {
    assert_eq!(Config::decode(&patched(26, &0_u16.to_le_bytes())), None);
}

#[test]
fn decode_rejects_a_scrollback_outside_the_range_in_a_released_layout() {
    assert_eq!(
        Config::decode(&patched(28, &2_000_000_u32.to_le_bytes())),
        None
    );
}

#[test]
fn decode_rejects_a_font_family_that_is_not_utf8_in_a_released_layout() {
    assert_eq!(Config::decode(&patched(159, &[0xFF])), None);
}

#[test]
fn active_rewrites_a_released_layout_as_records() {
    let directory = scratch("rewrite");
    let state = directory.join("settings.bin");
    fs::write(&state, layout_of_0_7_2(&custom())).unwrap();
    assert_eq!(active(&state), released(custom()));
    assert_eq!(fs::read(&state).unwrap(), released(custom()).encode());
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn active_leaves_a_file_of_records_as_it_is() {
    let directory = scratch("records");
    let state = directory.join("settings.bin");
    let mut kept = custom().encode();
    kept.extend_from_slice(&[0xE7, 0x03, 2, 0, 0, 0, 1, 2]);
    fs::write(&state, &kept).unwrap();
    assert_eq!(active(&state), custom());
    assert_eq!(fs::read(&state).unwrap(), kept);
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn active_leaves_a_file_it_cannot_read_as_it_is() {
    let directory = scratch("unreadable");
    let state = directory.join("settings.bin");
    let kept = patched(7, &[0x0c]);
    fs::write(&state, &kept).unwrap();
    assert_eq!(active(&state), Config::default());
    assert_eq!(fs::read(&state).unwrap(), kept);
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn active_takes_the_defaults_of_a_fresh_install_without_a_file() {
    let directory = scratch("fresh");
    let state = directory.join("settings.bin");
    assert_eq!(active(&state), Config::default());
    assert!(!state.exists());
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn keep_leaves_no_other_file_beside_the_state_file() {
    let directory = scratch("keep-alone");
    let state = directory.join("settings.bin");
    keep(&custom(), &state).unwrap();
    keep(&sample(), &state).unwrap();
    let names: Vec<_> = fs::read_dir(&directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names, ["settings.bin"]);
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn keep_replaces_the_earlier_state_file() {
    let directory = scratch("keep-replace");
    let state = directory.join("settings.bin");
    keep(&custom(), &state).unwrap();
    keep(&sample(), &state).unwrap();
    assert_eq!(fs::read(&state).unwrap(), sample().encode());
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn keep_creates_the_directory_of_the_state_file() {
    let directory = scratch("keep-directory");
    let state = directory.join("dartel/settings.bin");
    keep(&custom(), &state).unwrap();
    assert_eq!(active(&state), custom());
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn encode_writes_no_change_record_without_changes() {
    assert!(
        records(&custom().encode())
            .iter()
            .all(|record| record.0 != CHANGE)
    );
}

#[test]
fn encode_writes_one_change_record_for_each_change_after_the_control_scope() {
    let records = records(&tracking().encode());
    assert_eq!(
        records[32 + Action::ALL.len()..],
        [
            (FONT_FEATURES, b"zero\x01\x00cv01\x02\x01".to_vec()),
            (CONTROL_SCOPE, vec![0]),
            change_record("font.size", "13"),
            change_record("font.family", "\u{30e1}\u{30a4}\u{30ea}\u{30aa}"),
        ]
    );
}

#[test]
fn encode_writes_a_change_as_the_length_of_its_key_its_key_and_its_value_before() {
    let records = records(&tracking().encode());
    assert_eq!(
        records[34 + Action::ALL.len()],
        (CHANGE, b"\x09font.size13".to_vec())
    );
}

#[test]
fn encoded_changes_decode_to_the_same_changes() {
    assert_eq!(Config::decode(&tracking().encode()), Some(tracking()));
}

#[test]
fn decode_reads_no_changes_from_records_without_change_records() {
    assert_eq!(
        edited_from(&tracking(), |records| records
            .retain(|record| record.0 != CHANGE))
        .changes,
        []
    );
}

#[test]
fn decode_reads_no_changes_from_the_layouts_of_released_versions() {
    for bytes in [
        layout_of_0_7_2(&sample()),
        layout_of_0_5_0(&sample()),
        layout_of_0_2_1(&sample()),
    ] {
        assert_eq!(Config::decode(&bytes).unwrap().changes, []);
    }
}

#[test]
fn decode_reads_the_settings_beside_change_records_as_without_them() {
    assert_eq!(
        Config {
            changes: Vec::new(),
            ..Config::decode(&tracking().encode()).unwrap()
        },
        custom()
    );
}

#[test]
fn decode_reads_change_records_before_the_other_records() {
    let (mut changes, others): (Records, Records) = records(&tracking().encode())
        .into_iter()
        .partition(|record| record.0 == CHANGE);
    changes.extend(others);
    assert_eq!(Config::decode(&assembled(&changes)), Some(tracking()));
}

#[test]
fn decode_skips_a_change_record_it_cannot_read() {
    for value in [
        &[][..],
        &[5, b'a'],
        &[0, b'1', b'3'],
        &[2, 0xff, 0xfe, b'1'],
        &[1, b'a', 0xff],
    ] {
        assert_eq!(
            edited_from(&custom(), |records| records.push((CHANGE, value.to_vec()))),
            custom()
        );
    }
}

#[test]
fn decode_keeps_an_empty_value_before_a_change() {
    assert_eq!(
        edited_from(&custom(), |records| records
            .push(change_record("keys.paste", "")))
        .changes,
        [change("keys.paste", "")]
    );
}

#[test]
fn decode_keeps_the_first_of_two_change_records_of_one_key() {
    assert_eq!(
        edited_from(&custom(), |records| {
            records.push(change_record("font.size", "13"));
            records.push(change_record("font.size", "20"));
        })
        .changes,
        [change("font.size", "13")]
    );
}

#[test]
fn kept_changes_come_back_from_the_state_file() {
    let directory = scratch("keep-changes");
    let state = directory.join("settings.bin");
    keep(&tracking(), &state).unwrap();
    assert_eq!(active(&state).changes, tracking().changes);
    fs::remove_dir_all(directory).unwrap();
}
