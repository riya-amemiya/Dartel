use std::env;
use std::fs;
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::{Path, PathBuf};

use dartel_color::{Palette, Rgb};
use dartel_config::{
    Action, Ambiguous, Change, Config, CursorShape, Dropped, Error, FontFeature, Hold, Host, Issue,
    Key, Keys, Language, Ligatures, Locations, Meta, Modifiers, Mouse, Named, Parsed, Paste,
    Remote, Scope, Shortcut, Warning, active, expand, keep, load, save, split_host, toml,
};

const MACOS_SHORTCUTS: [&str; 56] = [
    "cmd+v",
    "cmd+c",
    "cmd+o",
    "cmd+f",
    "cmd+up",
    "cmd+down",
    "cmd+t",
    "cmd+w",
    "cmd+n",
    "cmd+left",
    "cmd+right",
    "cmd+1",
    "cmd+2",
    "cmd+3",
    "cmd+4",
    "cmd+5",
    "cmd+6",
    "cmd+7",
    "cmd+8",
    "cmd+9",
    "cmd++",
    "cmd+-",
    "cmd+0",
    "cmd+s",
    "cmd+l",
    "shift+pageup",
    "shift+pagedown",
    "cmd+r",
    "cmd+,",
    "cmd+shift+p",
    "",
    "",
    "cmd+shift+x",
    "cmd+ctrl+f",
    "",
    "",
    "",
    "cmd+d",
    "cmd+shift+d",
    "cmd+alt+left",
    "cmd+alt+right",
    "cmd+alt+up",
    "cmd+alt+down",
    "cmd+shift+enter",
    "cmd+ctrl++",
    "cmd+ctrl+left",
    "cmd+ctrl+right",
    "cmd+ctrl+up",
    "cmd+ctrl+down",
    "cmd+shift+alt+left",
    "cmd+shift+alt+right",
    "cmd+shift+alt+up",
    "cmd+shift+alt+down",
    "",
    "",
    "",
];
const LINUX_SHORTCUTS: [&str; 56] = [
    "ctrl+shift+v",
    "ctrl+shift+c",
    "ctrl+shift+o",
    "ctrl+shift+f",
    "ctrl+shift+up",
    "ctrl+shift+down",
    "ctrl+shift+t",
    "ctrl+shift+w",
    "ctrl+shift+n",
    "ctrl+shift+left",
    "ctrl+shift+right",
    "ctrl+shift+1",
    "ctrl+shift+2",
    "ctrl+shift+3",
    "ctrl+shift+4",
    "ctrl+shift+5",
    "ctrl+shift+6",
    "ctrl+shift+7",
    "ctrl+shift+8",
    "ctrl+shift+9",
    "ctrl+shift++",
    "ctrl+shift+-",
    "ctrl+shift+0",
    "ctrl+shift+s",
    "ctrl+shift+l",
    "shift+pageup",
    "shift+pagedown",
    "ctrl+shift+r",
    "ctrl+shift+,",
    "ctrl+shift+p",
    "",
    "",
    "ctrl+shift+x",
    "ctrl+shift+f11",
    "",
    "",
    "",
    "ctrl+shift+d",
    "ctrl+shift+e",
    "ctrl+shift+alt+left",
    "ctrl+shift+alt+right",
    "ctrl+shift+alt+up",
    "ctrl+shift+alt+down",
    "ctrl+shift+enter",
    "cmd+ctrl+shift++",
    "cmd+ctrl+shift+left",
    "cmd+ctrl+shift+right",
    "cmd+ctrl+shift+up",
    "cmd+ctrl+shift+down",
    "cmd+ctrl+shift+alt+left",
    "cmd+ctrl+shift+alt+right",
    "cmd+ctrl+shift+alt+up",
    "cmd+ctrl+shift+alt+down",
    "",
    "",
    "",
];
#[cfg(target_os = "macos")]
const DEFAULT_SHORTCUTS: [&str; 56] = MACOS_SHORTCUTS;
#[cfg(not(target_os = "macos"))]
const DEFAULT_SHORTCUTS: [&str; 56] = LINUX_SHORTCUTS;

const DOCUMENT: &str = "[interface]
language = \"en\"

[control]
enabled = false
scope = \"all\"

[clipboard]
read = false

[paste]
confirm = true

[font]
family = \"Test Mono\"
fallback = []
size = 13.0
cell-height = 0
cell-width = 0
ligatures = true
features = []
ambiguous-wide = false

[window]
columns = 120
lines = 30
padding = 8.0

[scrollback]
lines = 10000

[keyboard]
option-as-meta = \"left\"

[cursor]
shape = \"block\"
blink = false

[shell]
program = \"\"
arguments = []
directory = \"\"
hold = \"non-zero\"

[mouse]
hide-while-typing = true

[remote]
port = 7422
bind = \"0.0.0.0\"
hosts = []

[colors]
foreground = \"#E0E0E0\"
background = \"#191D27\"
cursor = \"#E0E0E0\"

[colors.normal]
black = \"#35424C\"
red = \"#B45648\"
green = \"#6CAA71\"
yellow = \"#C4AC62\"
blue = \"#6D96B4\"
magenta = \"#BD7BCD\"
cyan = \"#7CCBCD\"
white = \"#DEE5EB\"

[colors.bright]
black = \"#465C6D\"
red = \"#DF6C5A\"
green = \"#79BE7E\"
yellow = \"#E5C872\"
blue = \"#67B5ED\"
magenta = \"#D389E5\"
cyan = \"#84DDE0\"
white = \"#E5EFF5\"

[colors.selection]
background = \"#264F78\"
foreground = \"\"

[keys]
paste = \"ctrl+shift+v\"
copy = \"ctrl+shift+c\"
copy-output = \"ctrl+shift+o\"
search = \"ctrl+shift+f\"
previous-prompt = \"ctrl+shift+up\"
next-prompt = \"ctrl+shift+down\"
new-tab = \"ctrl+shift+t\"
close-tab = \"ctrl+shift+w\"
new-window = \"ctrl+shift+n\"
previous-tab = \"ctrl+shift+left\"
next-tab = \"ctrl+shift+right\"
tab-1 = \"ctrl+shift+1\"
tab-2 = \"ctrl+shift+2\"
tab-3 = \"ctrl+shift+3\"
tab-4 = \"ctrl+shift+4\"
tab-5 = \"ctrl+shift+5\"
tab-6 = \"ctrl+shift+6\"
tab-7 = \"ctrl+shift+7\"
tab-8 = \"ctrl+shift+8\"
tab-9 = \"ctrl+shift+9\"
zoom-in = \"ctrl+shift++\"
zoom-out = \"ctrl+shift+-\"
zoom-reset = \"ctrl+shift+0\"
save-settings = \"ctrl+shift+s\"
load-settings = \"ctrl+shift+l\"
page-up = \"shift+pageup\"
page-down = \"shift+pagedown\"
mouse-reporting = \"ctrl+shift+r\"
settings = \"ctrl+shift+,\"
command-palette = \"ctrl+shift+p\"
filter-output = \"\"
rerun-command = \"\"
copy-mode = \"ctrl+shift+x\"
fullscreen = \"ctrl+shift+f11\"
secure-input = \"\"
start-host = \"\"
stop-host = \"\"
split-right = \"ctrl+shift+d\"
split-below = \"ctrl+shift+e\"
focus-left = \"ctrl+shift+alt+left\"
focus-right = \"ctrl+shift+alt+right\"
focus-up = \"ctrl+shift+alt+up\"
focus-down = \"ctrl+shift+alt+down\"
enlarge-pane = \"ctrl+shift+enter\"
equalize-panes = \"cmd+ctrl+shift++\"
border-left = \"cmd+ctrl+shift+left\"
border-right = \"cmd+ctrl+shift+right\"
border-up = \"cmd+ctrl+shift+up\"
border-down = \"cmd+ctrl+shift+down\"
swap-left = \"cmd+ctrl+shift+alt+left\"
swap-right = \"cmd+ctrl+shift+alt+right\"
swap-up = \"cmd+ctrl+shift+alt+up\"
swap-down = \"cmd+ctrl+shift+alt+down\"
pane-to-new-tab = \"\"
pane-to-previous-tab = \"\"
pane-to-next-tab = \"\"
";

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

fn chord(modifiers: Modifiers, key: Key) -> Shortcut {
    Shortcut { modifiers, key }
}

fn parse(text: &str) -> Result<Config, Vec<toml::Error>> {
    Config::from_toml(text).map(|parsed| parsed.config)
}

fn bound(text: &str, action: Action) -> Option<Shortcut> {
    parse(text).unwrap().keys.get(action)
}

fn read(text: &str, action: Action) -> Shortcut {
    bound(text, action).unwrap()
}

fn rejected(text: &str) -> Vec<(usize, String)> {
    parse(text)
        .unwrap_err()
        .into_iter()
        .map(|error| (error.line, error.message))
        .collect()
}

fn refusal(line: usize, message: &str) -> Vec<(usize, String)> {
    vec![(line, message.to_owned())]
}

fn warned(text: &str) -> Vec<Warning> {
    Config::from_toml(text).unwrap().warnings
}

fn alpha(line: usize, key: &str) -> Warning {
    Warning {
        line: Some(line),
        issue: Issue::Alpha {
            key: key.to_owned(),
        },
    }
}

fn messages(warnings: &[Warning]) -> Vec<String> {
    warnings
        .iter()
        .map(|warning| warning.issue.to_string())
        .collect()
}

fn installed(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

fn chosen(texts: &[&str]) -> Vec<FontFeature> {
    texts
        .iter()
        .map(|text| FontFeature::parse(text).unwrap())
        .collect()
}

fn featured(texts: &[&str]) -> Config {
    Config {
        font_features: chosen(texts),
        ..sample()
    }
}

fn colored(foreground: Rgb, background: Rgb, cursor: Rgb) -> Config {
    Config {
        foreground,
        background,
        cursor,
        ..sample()
    }
}

fn longest_names() -> Vec<String> {
    (0..16)
        .map(|index| format!("{index:x}").repeat(255))
        .collect()
}

fn keys_document(shortcuts: &[&str; 56]) -> String {
    Action::ALL
        .into_iter()
        .zip(shortcuts)
        .fold(String::from("[keys]\n"), |document, (action, shortcut)| {
            format!("{document}{} = \"{shortcut}\"\n", action.name())
        })
}

fn scratch(name: &str) -> PathBuf {
    let path = env::temp_dir().join(format!("dartel-config-{}-{name}", std::process::id()));
    fs::create_dir_all(&path).unwrap();
    path
}

fn value(config: &Config, key: &str) -> String {
    config
        .settings()
        .into_iter()
        .find(|setting| setting.key == key)
        .unwrap()
        .value
}

fn changed(key: &str, value: &str) -> Config {
    sample().with(key, value).unwrap().config
}

fn refused(key: &str, value: &str) -> String {
    sample().with(key, value).unwrap_err().message
}

fn change(key: &str, before: &str) -> Change {
    Change {
        key: key.to_owned(),
        before: before.to_owned(),
    }
}

fn edit(config: &Config, key: &str, value: &str) -> Config {
    config.with(key, value).unwrap().config.tracked(config)
}

#[test]
fn default_config_carries_the_default_palette() {
    assert_eq!(Config::default().palette(), Palette::default());
}

#[test]
fn default_config_uses_the_documented_sizes() {
    let config = Config::default();
    assert_eq!(
        (
            config.font_size,
            config.columns,
            config.lines,
            config.padding,
            config.scrollback
        ),
        (13.0, 120, 30, 8.0, 10_000)
    );
}

#[test]
fn to_toml_writes_every_setting() {
    assert_eq!(sample().to_toml(), DOCUMENT);
}

#[test]
fn written_toml_reads_back_as_the_same_config() {
    assert_eq!(parse(DOCUMENT), Ok(sample()));
}

#[test]
fn font_family_with_special_characters_survives_a_round_trip() {
    let config = Config {
        font_family: "A \"B\" \\ C\u{7}\u{e9}".to_owned(),
        ..Config::default()
    };
    assert!(
        config
            .to_toml()
            .contains("family = \"A \\\"B\\\" \\\\ C\\u0007\u{e9}\"")
    );
    assert_eq!(parse(&config.to_toml()), Ok(config));
}

#[test]
fn empty_document_yields_the_defaults() {
    assert_eq!(parse(""), Ok(Config::default()));
}

#[test]
fn font_settings_are_read() {
    let config = parse("[font]\nfamily = \"Monaco\"\nsize = 15.5").unwrap();
    assert_eq!(config.font_family, "Monaco");
    assert_eq!(config.font_size, 15.5);
}

#[test]
fn default_language_is_english() {
    assert_eq!(Config::default().language, Language::English);
}

#[test]
fn language_is_read() {
    assert_eq!(
        parse("[interface]\nlanguage = \"ja\"").unwrap().language,
        Language::Japanese
    );
}

#[test]
fn language_codes_are_en_and_ja() {
    assert_eq!(Language::ALL.map(Language::code), ["en", "ja"]);
}

#[test]
fn japanese_has_a_japanese_locale_and_english_has_none() {
    assert_eq!(
        Language::ALL.map(Language::locale),
        [None, Some("ja_JP.UTF-8")]
    );
}

#[test]
fn unknown_language_is_rejected() {
    assert_eq!(
        rejected("[interface]\nlanguage = \"fr\""),
        refusal(2, "`interface.language` must be \"en\" or \"ja\"")
    );
}

#[test]
fn language_close_to_a_code_suggests_the_code() {
    assert_eq!(
        rejected("[interface]\nlanguage = \"jp\""),
        refusal(
            2,
            "`interface.language` must be \"en\" or \"ja\", did you mean \"ja\"?"
        )
    );
}

#[test]
fn language_in_capitals_suggests_the_code_in_lowercase() {
    assert_eq!(
        rejected("[interface]\nlanguage = \"EN\""),
        refusal(
            2,
            "`interface.language` must be \"en\" or \"ja\", did you mean \"en\"?"
        )
    );
}

#[test]
fn language_that_is_not_a_string_is_rejected() {
    assert_eq!(
        rejected("[interface]\nlanguage = 1"),
        refusal(2, "`interface.language` must be \"en\" or \"ja\"")
    );
}

#[test]
fn unknown_interface_key_is_rejected() {
    assert_eq!(
        rejected("[interface]\ntheme = \"dark\""),
        refusal(2, "unknown key `interface.theme`")
    );
}

#[test]
fn with_reads_a_language() {
    assert_eq!(
        changed("interface.language", "ja").language,
        Language::Japanese
    );
}

#[test]
fn default_config_keeps_the_control_socket_closed() {
    assert!(!Config::default().control);
}

#[test]
fn control_setting_is_read() {
    assert!(parse("[control]\nenabled = true").unwrap().control);
}

#[test]
fn control_setting_that_is_not_a_boolean_is_rejected() {
    for value in ["1", "\"true\"", "[true]"] {
        assert_eq!(
            rejected(&format!("[control]\nenabled = {value}")),
            refusal(2, "`control.enabled` must be true or false")
        );
    }
}

#[test]
fn unknown_control_key_is_rejected() {
    assert_eq!(
        rejected("[control]\npath = \"/tmp/dartel.sock\""),
        refusal(2, "unknown key `control.path`")
    );
}

#[test]
fn to_toml_writes_the_control_setting() {
    let config = Config {
        control: true,
        ..sample()
    };
    assert!(config.to_toml().contains("\n[control]\nenabled = true\n"));
}

#[test]
fn written_control_setting_reads_back_as_the_same_config() {
    let config = Config {
        control: true,
        ..sample()
    };
    assert_eq!(parse(&config.to_toml()), Ok(config));
}

#[test]
fn default_config_lets_the_control_socket_reach_every_tab() {
    assert_eq!(Config::default().control_scope, Scope::Every);
}

#[test]
fn control_scope_is_read() {
    for (text, scope) in [
        ("read", Scope::Read),
        ("opened", Scope::Opened),
        ("all", Scope::Every),
    ] {
        assert_eq!(
            parse(&format!("[control]\nscope = \"{text}\""))
                .unwrap()
                .control_scope,
            scope
        );
    }
}

#[test]
fn control_scope_that_names_no_scope_is_rejected() {
    for value in ["\"write\"", "\"All\"", "\"\"", "1", "true"] {
        assert_eq!(
            rejected(&format!("[control]\nscope = {value}")),
            refusal(
                2,
                "`control.scope` must be \"read\", \"opened\", or \"all\""
            )
        );
    }
}

#[test]
fn to_toml_writes_the_control_scope_after_the_control_setting() {
    let config = Config {
        control_scope: Scope::Read,
        ..sample()
    };
    assert!(
        config
            .to_toml()
            .contains("\n[control]\nenabled = false\nscope = \"read\"\n")
    );
}

#[test]
fn written_control_scope_reads_back_as_the_same_config() {
    for scope in Scope::ALL {
        let config = Config {
            control_scope: scope,
            ..sample()
        };
        assert_eq!(parse(&config.to_toml()), Ok(config));
    }
}

#[test]
fn settings_show_the_control_scope_without_quotes() {
    assert_eq!(value(&sample(), "control.scope"), "all");
}

#[test]
fn with_reads_a_control_scope() {
    assert_eq!(
        changed("control.scope", "opened").control_scope,
        Scope::Opened
    );
}

#[test]
fn with_rejects_text_that_names_no_control_scope() {
    assert_eq!(
        refused("control.scope", "write"),
        "`control.scope` must be \"read\", \"opened\", or \"all\""
    );
}

#[test]
fn settings_show_a_boolean_as_true_or_false() {
    assert_eq!(value(&sample(), "control.enabled"), "false");
}

#[test]
fn with_reads_a_boolean() {
    assert!(changed("control.enabled", "true").control);
}

#[test]
fn with_rejects_text_for_a_boolean() {
    assert_eq!(
        refused("control.enabled", "yes"),
        "`control.enabled` must be true or false"
    );
}

#[test]
fn default_config_does_not_answer_clipboard_queries() {
    assert!(!Config::default().clipboard_read);
}

#[test]
fn clipboard_read_setting_is_read() {
    assert!(parse("[clipboard]\nread = true").unwrap().clipboard_read);
}

#[test]
fn clipboard_read_setting_stays_off_when_the_key_is_absent() {
    assert!(
        !parse("[clipboard]\n[control]\nenabled = true")
            .unwrap()
            .clipboard_read
    );
}

#[test]
fn clipboard_read_setting_that_is_not_a_boolean_is_rejected() {
    for value in ["1", "\"true\"", "[true]"] {
        assert_eq!(
            rejected(&format!("[clipboard]\nread = {value}")),
            refusal(2, "`clipboard.read` must be true or false")
        );
    }
}

#[test]
fn unknown_clipboard_key_is_rejected() {
    assert_eq!(
        rejected("[clipboard]\nwrite = true"),
        refusal(2, "unknown key `clipboard.write`")
    );
}

#[test]
fn to_toml_writes_the_clipboard_read_setting_after_the_control_setting() {
    let config = Config {
        clipboard_read: true,
        ..sample()
    };
    assert!(
        config.to_toml().contains(
            "\n[control]\nenabled = false\nscope = \"all\"\n\n[clipboard]\nread = true\n"
        )
    );
}

#[test]
fn written_clipboard_read_setting_reads_back_as_the_same_config() {
    let config = Config {
        clipboard_read: true,
        ..sample()
    };
    assert_eq!(parse(&config.to_toml()), Ok(config));
}

#[test]
fn settings_show_the_clipboard_read_setting() {
    assert_eq!(value(&sample(), "clipboard.read"), "false");
}

#[test]
fn with_turns_on_the_clipboard_read_setting() {
    assert!(changed("clipboard.read", "true").clipboard_read);
}

#[test]
fn with_rejects_text_for_the_clipboard_read_setting() {
    assert_eq!(
        refused("clipboard.read", "yes"),
        "`clipboard.read` must be true or false"
    );
}

#[test]
fn default_config_confirms_an_unsafe_paste() {
    assert!(Config::default().paste.confirm);
}

#[test]
fn upgraded_config_pastes_without_confirmation() {
    assert!(!Config::upgraded().paste.confirm);
}

#[test]
fn paste_confirm_setting_is_read() {
    assert!(!parse("[paste]\nconfirm = false").unwrap().paste.confirm);
}

#[test]
fn paste_confirm_setting_stays_on_when_the_key_is_absent() {
    assert!(
        parse("[paste]\n[clipboard]\nread = true")
            .unwrap()
            .paste
            .confirm
    );
}

#[test]
fn paste_confirm_setting_that_is_not_a_boolean_is_rejected() {
    for value in ["0", "\"false\"", "[false]"] {
        assert_eq!(
            rejected(&format!("[paste]\nconfirm = {value}")),
            refusal(2, "`paste.confirm` must be true or false")
        );
    }
}

#[test]
fn misspelled_paste_key_is_rejected_with_a_suggestion() {
    assert_eq!(
        rejected("[paste]\nconfrim = false"),
        refusal(
            2,
            "unknown key `paste.confrim`, did you mean `paste.confirm`?"
        )
    );
}

#[test]
fn to_toml_writes_the_paste_section_after_the_clipboard_section() {
    let config = Config {
        paste: Paste { confirm: false },
        ..sample()
    };
    assert!(
        config
            .to_toml()
            .contains("\n[clipboard]\nread = false\n\n[paste]\nconfirm = false\n\n[font]\n")
    );
}

#[test]
fn written_paste_confirm_setting_reads_back_as_the_same_config() {
    for confirm in [false, true] {
        let config = Config {
            paste: Paste { confirm },
            ..sample()
        };
        assert_eq!(parse(&config.to_toml()), Ok(config));
    }
}

#[test]
fn settings_show_the_paste_confirm_setting() {
    assert_eq!(value(&sample(), "paste.confirm"), "true");
}

#[test]
fn with_turns_off_the_paste_confirm_setting() {
    assert!(!changed("paste.confirm", "false").paste.confirm);
}

#[test]
fn with_rejects_text_for_the_paste_confirm_setting() {
    assert_eq!(
        refused("paste.confirm", "no"),
        "`paste.confirm` must be true or false"
    );
}

#[test]
fn default_config_makes_the_left_option_key_meta() {
    assert_eq!(Config::default().option_as_meta, Meta::Left);
}

#[test]
fn option_as_meta_codes_are_left_right_both_and_none() {
    assert_eq!(Meta::ALL.map(Meta::code), ["left", "right", "both", "none"]);
}

#[test]
fn option_as_meta_is_read_for_every_code() {
    for meta in Meta::ALL {
        assert_eq!(
            parse(&format!("[keyboard]\noption-as-meta = \"{}\"", meta.code()))
                .unwrap()
                .option_as_meta,
            meta
        );
    }
}

#[test]
fn unknown_option_as_meta_is_rejected() {
    for value in ["\"Left\"", "\"alt\"", "\"\"", "1", "true", "[\"left\"]"] {
        assert_eq!(
            rejected(&format!("[keyboard]\noption-as-meta = {value}")),
            refusal(
                2,
                "`keyboard.option-as-meta` must be \"left\", \"right\", \"both\", or \"none\""
            )
        );
    }
}

#[test]
fn unknown_keyboard_key_is_rejected() {
    assert_eq!(
        rejected("[keyboard]\noption_as_meta = \"left\""),
        refusal(
            2,
            "unknown key `keyboard.option_as_meta`, did you mean `keyboard.option-as-meta`?"
        )
    );
}

#[test]
fn default_cursor_is_a_steady_block() {
    let config = Config::default();
    assert_eq!(
        (config.cursor_shape, config.cursor_blink),
        (CursorShape::Block, false)
    );
}

#[test]
fn to_toml_writes_option_as_meta_after_the_scrollback() {
    let config = Config {
        option_as_meta: Meta::Neither,
        ..sample()
    };
    assert!(
        config
            .to_toml()
            .contains("\n[scrollback]\nlines = 10000\n\n[keyboard]\noption-as-meta = \"none\"\n")
    );
}

#[test]
fn written_option_as_meta_reads_back_as_the_same_config() {
    for meta in Meta::ALL {
        let config = Config {
            option_as_meta: meta,
            ..sample()
        };
        assert_eq!(parse(&config.to_toml()), Ok(config));
    }
}

#[test]
fn cursor_shape_names_are_block_bar_and_underline() {
    assert_eq!(
        CursorShape::ALL.map(CursorShape::name),
        ["block", "bar", "underline"]
    );
}

#[test]
fn cursor_settings_are_read() {
    let config = parse("[cursor]\nshape = \"underline\"\nblink = true").unwrap();
    assert_eq!(
        (config.cursor_shape, config.cursor_blink),
        (CursorShape::Underline, true)
    );
}

#[test]
fn unknown_cursor_shape_is_rejected() {
    assert_eq!(
        rejected("[cursor]\nshape = \"beam\""),
        refusal(
            2,
            "`cursor.shape` must be \"block\", \"bar\", or \"underline\""
        )
    );
}

#[test]
fn cursor_shape_that_is_not_a_string_is_rejected() {
    assert_eq!(
        rejected("[cursor]\nshape = 2"),
        refusal(
            2,
            "`cursor.shape` must be \"block\", \"bar\", or \"underline\""
        )
    );
}

#[test]
fn cursor_blink_that_is_not_a_boolean_is_rejected() {
    for value in ["1", "\"true\"", "[true]"] {
        assert_eq!(
            rejected(&format!("[cursor]\nblink = {value}")),
            refusal(2, "`cursor.blink` must be true or false")
        );
    }
}

#[test]
fn unknown_cursor_key_is_rejected() {
    assert_eq!(
        rejected("[cursor]\ncolor = \"#FFFFFF\""),
        refusal(2, "unknown key `cursor.color`")
    );
}

#[test]
fn to_toml_writes_the_cursor_settings_after_the_keyboard_settings() {
    let config = Config {
        cursor_shape: CursorShape::Bar,
        cursor_blink: true,
        ..sample()
    };
    assert!(config.to_toml().contains(
        "\n[keyboard]\noption-as-meta = \"left\"\n\n[cursor]\nshape = \"bar\"\nblink = true\n\n[shell]\n"
    ));
}

#[test]
fn written_cursor_settings_read_back_as_the_same_config() {
    for shape in CursorShape::ALL {
        let config = Config {
            cursor_shape: shape,
            cursor_blink: true,
            ..sample()
        };
        assert_eq!(parse(&config.to_toml()), Ok(config));
    }
}

#[test]
fn settings_show_option_as_meta_as_its_code() {
    assert_eq!(value(&sample(), "keyboard.option-as-meta"), "left");
}

#[test]
fn with_reads_option_as_meta() {
    assert_eq!(
        changed("keyboard.option-as-meta", "both").option_as_meta,
        Meta::Both
    );
}

#[test]
fn settings_show_the_cursor_shape_by_its_name() {
    assert_eq!(value(&sample(), "cursor.shape"), "block");
}

#[test]
fn with_reads_a_cursor_shape() {
    assert_eq!(
        changed("cursor.shape", "bar").cursor_shape,
        CursorShape::Bar
    );
}

#[test]
fn with_rejects_an_unknown_option_as_meta() {
    assert_eq!(
        refused("keyboard.option-as-meta", "middle"),
        "`keyboard.option-as-meta` must be \"left\", \"right\", \"both\", or \"none\""
    );
}

#[test]
fn with_rejects_an_unknown_cursor_shape() {
    assert_eq!(
        refused("cursor.shape", "beam"),
        "`cursor.shape` must be \"block\", \"bar\", or \"underline\""
    );
}

#[test]
fn default_config_hides_the_pointer_while_typing() {
    assert!(Config::default().mouse.hide_while_typing);
}

#[test]
fn hiding_the_pointer_while_typing_is_read() {
    assert!(
        !parse("[mouse]\nhide-while-typing = false")
            .unwrap()
            .mouse
            .hide_while_typing
    );
}

#[test]
fn hiding_the_pointer_while_typing_that_is_not_a_boolean_is_rejected() {
    for value in ["1", "\"true\"", "[true]"] {
        assert_eq!(
            rejected(&format!("[mouse]\nhide-while-typing = {value}")),
            refusal(2, "`mouse.hide-while-typing` must be true or false")
        );
    }
}

#[test]
fn unknown_mouse_key_is_rejected() {
    assert_eq!(
        rejected("[mouse]\nhide = true"),
        refusal(2, "unknown key `mouse.hide`")
    );
}

#[test]
fn to_toml_writes_the_mouse_settings_after_the_shell_settings() {
    let config = Config {
        mouse: Mouse {
            hide_while_typing: false,
        },
        ..sample()
    };
    assert!(
        config
            .to_toml()
            .contains("\nhold = \"non-zero\"\n\n[mouse]\nhide-while-typing = false\n\n[remote]\n")
    );
}

#[test]
fn written_mouse_settings_read_back_as_the_same_config() {
    for hide_while_typing in [false, true] {
        let config = Config {
            mouse: Mouse { hide_while_typing },
            ..sample()
        };
        assert_eq!(parse(&config.to_toml()), Ok(config));
    }
}

#[test]
fn settings_show_hiding_the_pointer_while_typing_as_a_boolean() {
    assert_eq!(value(&sample(), "mouse.hide-while-typing"), "true");
}

#[test]
fn with_reads_hiding_the_pointer_while_typing() {
    assert!(
        !changed("mouse.hide-while-typing", "false")
            .mouse
            .hide_while_typing
    );
}

#[test]
fn with_rejects_hiding_the_pointer_while_typing_that_is_not_a_boolean() {
    assert_eq!(
        refused("mouse.hide-while-typing", "yes"),
        "`mouse.hide-while-typing` must be true or false"
    );
}

#[test]
fn encoded_mouse_settings_decode_to_the_same_config() {
    for hide_while_typing in [false, true] {
        let config = Config {
            mouse: Mouse { hide_while_typing },
            ..sample()
        };
        assert_eq!(Config::decode(&config.encode()), Some(config));
    }
}

#[test]
fn default_config_listens_on_port_7422_of_every_ipv4_address() {
    assert_eq!(
        Config::default().remote,
        Remote {
            port: 7422,
            bind: IpAddr::V4(Ipv4Addr::UNSPECIFIED),
            hosts: Vec::new(),
        }
    );
}

#[test]
fn remote_port_is_read() {
    for port in [1, 2222, 65_535] {
        assert_eq!(
            parse(&format!("[remote]\nport = {port}"))
                .unwrap()
                .remote
                .port,
            port
        );
    }
}

#[test]
fn remote_port_zero_is_rejected() {
    assert_eq!(
        rejected("[remote]\nport = 0"),
        refusal(2, "`remote.port` must be an integer from 1 to 65535")
    );
}

#[test]
fn remote_port_past_65535_is_rejected() {
    assert_eq!(
        rejected("[remote]\nport = 65536"),
        refusal(2, "`remote.port` must be an integer from 1 to 65535")
    );
}

#[test]
fn negative_remote_port_is_rejected() {
    assert_eq!(
        rejected("[remote]\nport = -7422"),
        refusal(2, "`remote.port` must be an integer from 1 to 65535")
    );
}

#[test]
fn remote_port_that_is_not_an_integer_is_rejected() {
    for value in ["7422.0", "\"7422\"", "true"] {
        assert_eq!(
            rejected(&format!("[remote]\nport = {value}")),
            refusal(2, "`remote.port` must be an integer from 1 to 65535")
        );
    }
}

#[test]
fn remote_bind_reads_an_ipv4_address() {
    assert_eq!(
        parse("[remote]\nbind = \"100.64.0.1\"")
            .unwrap()
            .remote
            .bind,
        IpAddr::V4(Ipv4Addr::new(100, 64, 0, 1))
    );
}

#[test]
fn remote_bind_reads_an_ipv6_address() {
    for (text, address) in [
        ("::", Ipv6Addr::UNSPECIFIED),
        ("::1", Ipv6Addr::LOCALHOST),
        (
            "fd7a:115c:a1e0::1",
            Ipv6Addr::new(0xfd7a, 0x115c, 0xa1e0, 0, 0, 0, 0, 1),
        ),
    ] {
        assert_eq!(
            parse(&format!("[remote]\nbind = \"{text}\""))
                .unwrap()
                .remote
                .bind,
            IpAddr::V6(address)
        );
    }
}

#[test]
fn remote_bind_that_is_not_an_ip_address_is_rejected() {
    for value in [
        "\"localhost\"",
        "\"0.0.0.0:7422\"",
        "\"256.0.0.1\"",
        "\"[::1]\"",
        "\" 0.0.0.0\"",
        "0",
    ] {
        assert_eq!(
            rejected(&format!("[remote]\nbind = {value}")),
            refusal(
                2,
                "`remote.bind` must be an IPv4 or IPv6 address such as \"0.0.0.0\" or \"::\""
            )
        );
    }
}

#[test]
fn empty_remote_bind_is_rejected() {
    assert_eq!(
        rejected("[remote]\nbind = \"\""),
        refusal(
            2,
            "`remote.bind` must be an IPv4 or IPv6 address such as \"0.0.0.0\" or \"::\""
        )
    );
}

#[test]
fn unknown_remote_key_is_rejected() {
    assert_eq!(
        rejected("[remote]\naddress = \"0.0.0.0\""),
        refusal(2, "unknown key `remote.address`")
    );
}

#[test]
fn to_toml_writes_the_remote_settings_after_the_mouse_settings() {
    let config = Config {
        remote: Remote {
            port: 2222,
            bind: IpAddr::V6(Ipv6Addr::LOCALHOST),
            hosts: Vec::new(),
        },
        ..sample()
    };
    assert!(config.to_toml().contains(
        "\nhide-while-typing = true\n\n[remote]\nport = 2222\nbind = \"::1\"\nhosts = []\n\n[colors]\n"
    ));
}

#[test]
fn written_remote_settings_read_back_as_the_same_config() {
    for remote in [
        Remote {
            port: 1,
            bind: IpAddr::V4(Ipv4Addr::LOCALHOST),
            hosts: Vec::new(),
        },
        Remote {
            port: 65_535,
            bind: IpAddr::V6(Ipv6Addr::new(0xfd7a, 0x115c, 0xa1e0, 0, 0, 0, 0, 1)),
            hosts: Vec::new(),
        },
    ] {
        let config = Config { remote, ..sample() };
        assert_eq!(parse(&config.to_toml()), Ok(config));
    }
}

#[test]
fn settings_show_the_remote_port_as_a_number() {
    assert_eq!(value(&sample(), "remote.port"), "7422");
}

#[test]
fn settings_show_the_remote_bind_as_its_address() {
    assert_eq!(value(&sample(), "remote.bind"), "0.0.0.0");
}

#[test]
fn with_reads_a_remote_port() {
    assert_eq!(changed("remote.port", "2222").remote.port, 2222);
}

#[test]
fn with_reads_an_ipv6_remote_bind() {
    assert_eq!(
        changed("remote.bind", "::").remote.bind,
        IpAddr::V6(Ipv6Addr::UNSPECIFIED)
    );
}

#[test]
fn with_rejects_a_remote_port_outside_its_range() {
    assert_eq!(
        refused("remote.port", "0"),
        "`remote.port` must be an integer from 1 to 65535"
    );
}

#[test]
fn with_rejects_a_remote_bind_that_is_not_an_ip_address() {
    assert_eq!(
        refused("remote.bind", "localhost"),
        "`remote.bind` must be an IPv4 or IPv6 address such as \"0.0.0.0\" or \"::\""
    );
}

fn host(name: &str, address: &str) -> Host {
    Host {
        name: name.to_owned(),
        address: address.to_owned(),
    }
}

fn hosting(hosts: Vec<Host>) -> Config {
    let mut config = sample();
    config.remote.hosts = hosts;
    config
}

fn listing(count: usize) -> String {
    let hosts = (0..count)
        .map(|index| format!("{{ name = \"h{index}\", address = \"box\" }}"))
        .collect::<Vec<_>>()
        .join(", ");
    format!("[remote]\nhosts = [{hosts}]")
}

const HOSTS_SHAPE: &str = "`remote.hosts` must be an array of at most 64 tables, each with a `name` and an `address` of 1 to 255 bytes";

#[test]
fn default_config_has_no_hosts() {
    assert_eq!(Config::default().remote.hosts, []);
}

#[test]
fn hosts_are_read_from_an_array_of_inline_tables() {
    assert_eq!(
        parse("[remote]\nhosts = [{ name = \"work\", address = \"box.local:2200\" }, { name = \"home\", address = \"nas\" }]")
            .unwrap()
            .remote
            .hosts,
        [host("work", "box.local:2200"), host("home", "nas")]
    );
}

#[test]
fn hosts_are_read_from_an_array_of_tables() {
    assert_eq!(
        parse("[[remote.hosts]]\nname = \"work\"\naddress = \"[fe80::1]:2200\"\n\n[[remote.hosts]]\naddress = \"::1\"\nname = \"loop\"")
            .unwrap()
            .remote
            .hosts,
        [host("work", "[fe80::1]:2200"), host("loop", "::1")]
    );
}

#[test]
fn empty_hosts_array_is_read_as_no_hosts() {
    assert_eq!(parse("[remote]\nhosts = []").unwrap().remote.hosts, []);
}

#[test]
fn hosts_that_are_not_an_array_are_rejected() {
    assert_eq!(
        rejected("[remote]\nhosts = \"box\""),
        refusal(2, HOSTS_SHAPE)
    );
}

#[test]
fn more_than_sixty_four_hosts_are_rejected() {
    assert_eq!(rejected(&listing(65)), refusal(2, HOSTS_SHAPE));
}

#[test]
fn sixty_four_hosts_are_read() {
    assert_eq!(parse(&listing(64)).unwrap().remote.hosts.len(), 64);
}

#[test]
fn host_that_is_not_a_table_is_rejected() {
    assert_eq!(
        rejected("[remote]\nhosts = [\"box\"]"),
        refusal(2, HOSTS_SHAPE)
    );
}

#[test]
fn host_without_an_address_is_rejected() {
    assert_eq!(
        rejected("[remote]\nhosts = [{ name = \"work\" }]"),
        refusal(2, HOSTS_SHAPE)
    );
}

#[test]
fn host_with_a_key_other_than_name_and_address_is_rejected() {
    assert_eq!(
        rejected("[remote]\nhosts = [{ name = \"work\", address = \"box\", port = 22 }]"),
        refusal(2, HOSTS_SHAPE)
    );
}

#[test]
fn host_whose_name_is_not_a_string_is_rejected() {
    assert_eq!(
        rejected("[remote]\nhosts = [{ name = 1, address = \"box\" }]"),
        refusal(2, HOSTS_SHAPE)
    );
}

#[test]
fn host_with_an_empty_name_is_rejected() {
    assert_eq!(
        rejected("[remote]\nhosts = [{ name = \"\", address = \"box\" }]"),
        refusal(2, HOSTS_SHAPE)
    );
}

#[test]
fn host_with_a_name_of_more_than_255_bytes_is_rejected() {
    assert_eq!(
        rejected(&format!(
            "[remote]\nhosts = [{{ name = \"{}\", address = \"box\" }}]",
            "n".repeat(256)
        )),
        refusal(2, HOSTS_SHAPE)
    );
}

#[test]
fn host_with_an_address_of_more_than_255_bytes_is_rejected() {
    assert_eq!(
        rejected(&format!(
            "[remote]\nhosts = [{{ name = \"work\", address = \"{}\" }}]",
            "a".repeat(256)
        )),
        refusal(2, HOSTS_SHAPE)
    );
}

#[test]
fn host_with_a_port_that_connect_refuses_is_rejected() {
    assert_eq!(
        rejected("[remote]\nhosts = [{ name = \"work\", address = \"box:0\" }]"),
        refusal(
            2,
            "`remote.hosts` must be an array of hosts whose addresses `dartel connect` takes, but `0` is not a port"
        )
    );
}

#[test]
fn host_with_an_address_that_connect_refuses_is_rejected() {
    assert_eq!(
        rejected("[remote]\nhosts = [{ name = \"work\", address = \"a b\" }]"),
        refusal(
            2,
            "`remote.hosts` must be an array of hosts whose addresses `dartel connect` takes, but `a b` is not a host"
        )
    );
}

#[test]
fn two_hosts_with_one_name_are_rejected() {
    assert_eq!(
        rejected(
            "[remote]\nhosts = [{ name = \"work\", address = \"a\" }, { name = \"work\", address = \"b\" }]"
        ),
        refusal(
            2,
            "`remote.hosts` must be an array that names each host once, not \"work\" more than once"
        )
    );
}

#[test]
fn to_toml_writes_the_hosts_as_inline_tables_after_the_bind() {
    let config = hosting(vec![host("work", "box:2200"), host("home", "[::1]")]);
    assert!(config.to_toml().contains(
        "\nbind = \"0.0.0.0\"\nhosts = [{ name = \"work\", address = \"box:2200\" }, { name = \"home\", address = \"[::1]\" }]\n\n[colors]\n"
    ));
}

#[test]
fn written_hosts_read_back_as_the_same_config() {
    let config = hosting(vec![
        host("\u{4ed5}\u{4e8b} \"main\"\\", "box.local:2200"),
        host("v6", "[fd7a:115c:a1e0::1]:7422"),
    ]);
    assert_eq!(parse(&config.to_toml()), Ok(config));
}

#[test]
fn settings_show_no_hosts_as_an_empty_list() {
    assert_eq!(value(&sample(), "remote.hosts"), "");
}

#[test]
fn settings_show_the_hosts_as_a_toml_array() {
    assert_eq!(
        value(&hosting(vec![host("work", "box")]), "remote.hosts"),
        "[{ name = \"work\", address = \"box\" }]"
    );
}

#[test]
fn with_hosts_replaces_the_hosts() {
    assert_eq!(
        hosting(vec![host("work", "box")])
            .with_hosts(&[host("home", "nas:2200")])
            .unwrap()
            .config
            .remote
            .hosts,
        [host("home", "nas:2200")]
    );
}

#[test]
fn with_hosts_of_an_empty_list_removes_every_host() {
    assert_eq!(
        hosting(vec![host("work", "box")])
            .with_hosts(&[])
            .unwrap()
            .config
            .remote
            .hosts,
        []
    );
}

#[test]
fn with_hosts_rejects_an_address_that_connect_refuses() {
    assert_eq!(
        sample()
            .with_hosts(&[host("work", "#box")])
            .unwrap_err()
            .message,
        "`remote.hosts` must be an array of hosts whose addresses `dartel connect` takes, but `#box` is not a host"
    );
}

#[test]
fn with_reads_hosts_written_as_toml() {
    assert_eq!(
        hosting(vec![host("work", "box")])
            .with("remote.hosts", "[{ name = \"home\", address = \"nas\" }]")
            .unwrap()
            .config
            .remote
            .hosts,
        [host("home", "nas")]
    );
}

#[test]
fn tracked_records_the_hosts_before_a_change() {
    let before = hosting(vec![host("work", "box")]);
    assert_eq!(
        before
            .with_hosts(&[host("home", "nas")])
            .unwrap()
            .config
            .tracked(&before)
            .changes,
        [change(
            "remote.hosts",
            "[{ name = \"work\", address = \"box\" }]"
        )]
    );
}

#[test]
fn dropped_writes_hosts_as_a_toml_array() {
    let current = sample()
        .with_hosts(&[host("work", "box")])
        .unwrap()
        .config
        .tracked(&sample());
    assert_eq!(
        current.dropped(&parse("").unwrap()),
        [Dropped {
            key: "remote.hosts".to_owned(),
            current: "[{ name = \"work\", address = \"box\" }]".to_owned(),
            loaded: "[]".to_owned()
        }]
    );
}

#[test]
fn split_host_takes_a_host_without_a_port() {
    assert_eq!(split_host("box"), Ok(("box".to_owned(), None)));
}

#[test]
fn split_host_takes_the_port_after_a_colon() {
    assert_eq!(split_host("box:2200"), Ok(("box".to_owned(), Some(2200))));
}

#[test]
fn split_host_takes_an_ipv6_address_in_brackets() {
    assert_eq!(
        split_host("[fe80::1]:2200"),
        Ok(("fe80::1".to_owned(), Some(2200)))
    );
}

#[test]
fn split_host_refuses_an_empty_host() {
    assert_eq!(split_host(""), Err("`` is not a host".to_owned()));
}

#[test]
fn resolve_fills_a_missing_port_with_the_remote_port() {
    assert_eq!(sample().remote.resolve("box"), Ok(("box".to_owned(), 7422)));
}

#[test]
fn resolve_keeps_the_port_of_the_address() {
    assert_eq!(
        sample().remote.resolve("[::1]:2200"),
        Ok(("::1".to_owned(), 2200))
    );
}

#[test]
fn resolve_refuses_an_address_that_connect_refuses() {
    assert_eq!(
        sample().remote.resolve("box:ssh"),
        Err("`ssh` is not a port".to_owned())
    );
}

#[test]
fn knows_a_host_saved_without_a_port_at_the_remote_port() {
    assert!(hosting(vec![host("work", "box")]).remote.knows("box", 7422));
}

#[test]
fn knows_a_host_saved_with_its_port() {
    assert!(
        hosting(vec![host("work", "[::1]:2200")])
            .remote
            .knows("::1", 2200)
    );
}

#[test]
fn knows_not_a_saved_host_at_another_port() {
    assert!(
        !hosting(vec![host("work", "box:2200")])
            .remote
            .knows("box", 7422)
    );
}

#[test]
fn knows_not_another_host_at_the_same_port() {
    assert!(!hosting(vec![host("work", "box")]).remote.knows("nas", 7422));
}

#[test]
fn knows_skips_a_saved_address_that_connect_refuses() {
    assert!(
        !hosting(vec![host("broken", "box:0")])
            .remote
            .knows("box", 0)
    );
}

#[test]
fn encoded_remote_settings_decode_to_the_same_config() {
    for remote in [
        Remote {
            port: 1,
            bind: IpAddr::V4(Ipv4Addr::new(100, 64, 0, 1)),
            hosts: Vec::new(),
        },
        Remote {
            port: 65_535,
            bind: IpAddr::V6(Ipv6Addr::LOCALHOST),
            hosts: Vec::new(),
        },
    ] {
        let config = Config { remote, ..sample() };
        assert_eq!(Config::decode(&config.encode()), Some(config));
    }
}

#[test]
fn encoded_cursor_settings_decode_to_the_same_config() {
    for shape in CursorShape::ALL {
        let config = Config {
            cursor_shape: shape,
            cursor_blink: true,
            ..sample()
        };
        assert_eq!(Config::decode(&config.encode()), Some(config));
    }
}

#[test]
fn default_config_starts_the_login_shell_in_the_home_directory() {
    let config = Config::default();
    assert_eq!(
        (config.program, config.arguments, config.directory),
        (String::new(), Vec::new(), String::new())
    );
}

#[test]
fn shell_settings_are_read() {
    let config = parse(
        "[shell]\nprogram = \"/bin/bash\"\narguments = [\"--norc\", \"\", \"-i\"]\ndirectory = \"~/src\"",
    )
    .unwrap();
    assert_eq!(
        (config.program, config.arguments, config.directory),
        (
            "/bin/bash".to_owned(),
            vec!["--norc".to_owned(), String::new(), "-i".to_owned()],
            "~/src".to_owned()
        )
    );
}

#[test]
fn shell_arguments_accept_the_most_arguments_of_the_longest_length() {
    let argument = "x".repeat(255);
    let config = parse(&format!(
        "shell.arguments = [{}]",
        vec![format!("\"{argument}\""); 32].join(", ")
    ))
    .unwrap();
    assert_eq!(config.arguments, vec![argument; 32]);
}

#[test]
fn shell_arguments_with_more_than_thirty_two_entries_are_rejected() {
    assert_eq!(
        rejected(&format!(
            "shell.arguments = [{}]",
            vec!["\"-l\""; 33].join(", ")
        )),
        refusal(
            1,
            "`shell.arguments` must be an array of at most 32 strings of 0 to 255 bytes"
        )
    );
}

#[test]
fn shell_argument_longer_than_255_bytes_is_rejected() {
    assert_eq!(
        rejected(&format!(
            "shell.arguments = [\"{}\"]",
            "\u{3042}".repeat(86)
        )),
        refusal(
            1,
            "`shell.arguments` must be an array of at most 32 strings of 0 to 255 bytes"
        )
    );
}

#[test]
fn shell_arguments_that_are_not_an_array_of_strings_are_rejected() {
    for value in ["\"-l\"", "[\"-l\", 1]", "[[\"-l\"]]", "true"] {
        assert_eq!(
            rejected(&format!("[shell]\narguments = {value}")),
            refusal(
                2,
                "`shell.arguments` must be an array of at most 32 strings of 0 to 255 bytes"
            )
        );
    }
}

#[test]
fn shell_program_that_is_not_a_string_is_rejected() {
    assert_eq!(
        rejected("[shell]\nprogram = [\"/bin/sh\"]"),
        refusal(2, "`shell.program` must be a string")
    );
}

#[test]
fn shell_directory_that_is_not_a_string_is_rejected() {
    assert_eq!(
        rejected("[shell]\ndirectory = 1"),
        refusal(2, "`shell.directory` must be a string")
    );
}

#[test]
fn to_toml_writes_the_shell_after_the_cursor() {
    let config = Config {
        program: "/bin/sh".to_owned(),
        arguments: vec!["-l".to_owned(), String::new()],
        directory: "~/src".to_owned(),
        ..sample()
    };
    assert!(config.to_toml().contains(
        "\nblink = false\n\n[shell]\nprogram = \"/bin/sh\"\narguments = [\"-l\", \"\"]\ndirectory = \"~/src\"\nhold = \"non-zero\"\n\n[mouse]\n"
    ));
}

#[test]
fn shell_settings_with_special_characters_survive_a_round_trip() {
    let config = Config {
        program: "/opt/\u{30b7}\u{30a7}\u{30eb} \"x\"\\y".to_owned(),
        arguments: vec![
            "-c".to_owned(),
            "echo \"$HOME\" \\\n\u{7}".to_owned(),
            String::new(),
        ],
        directory: "~/\u{4f5c}\u{696d} dir".to_owned(),
        ..sample()
    };
    assert_eq!(parse(&config.to_toml()), Ok(config));
}

#[test]
fn settings_show_the_shell_arguments_joined_by_commas() {
    let config = Config {
        arguments: vec!["--norc".to_owned(), "-i".to_owned()],
        ..sample()
    };
    assert_eq!(value(&config, "shell.arguments"), "--norc, -i");
}

#[test]
fn with_reads_the_shell_program() {
    assert_eq!(
        changed("shell.program", "/usr/bin/fish").program,
        "/usr/bin/fish"
    );
}

#[test]
fn with_reads_the_start_directory() {
    assert_eq!(changed("shell.directory", "~/src").directory, "~/src");
}

#[test]
fn with_items_keeps_each_argument_as_it_is() {
    let arguments = vec!["-c".to_owned(), "a, b".to_owned(), String::new()];
    assert_eq!(
        sample()
            .with_items("shell.arguments", &arguments)
            .unwrap()
            .config
            .arguments,
        arguments
    );
}

#[test]
fn with_items_rejects_more_than_thirty_two_arguments() {
    assert_eq!(
        sample()
            .with_items("shell.arguments", &vec!["-l".to_owned(); 33])
            .unwrap_err()
            .message,
        "`shell.arguments` must be an array of at most 32 strings of 0 to 255 bytes"
    );
}

#[test]
fn with_items_rejects_an_unknown_key() {
    assert_eq!(
        sample().with_items("shell.argv", &[]).unwrap_err().message,
        "unknown key `shell.argv`, did you mean `shell.hold`?"
    );
}

#[test]
fn start_directory_of_an_empty_setting_is_none() {
    assert_eq!(sample().start_directory(Some(Path::new("/home/u"))), None);
}

#[test]
fn start_directory_replaces_a_leading_tilde_with_the_home_directory() {
    let config = changed("shell.directory", "~/src");
    assert_eq!(
        config.start_directory(Some(Path::new("/home/u"))),
        Some(PathBuf::from("/home/u/src"))
    );
}

#[test]
fn start_directory_keeps_an_absolute_path() {
    let config = changed("shell.directory", "/srv/www");
    assert_eq!(
        config.start_directory(Some(Path::new("/home/u"))),
        Some(PathBuf::from("/srv/www"))
    );
}

#[test]
fn start_directory_keeps_the_tilde_without_a_home_directory() {
    let config = changed("shell.directory", "~/src");
    assert_eq!(config.start_directory(None), Some(PathBuf::from("~/src")));
}

#[test]
fn missing_directory_is_false_for_an_empty_setting() {
    assert!(!sample().missing_directory(Some(Path::new("/nonexistent/dartel-home"))));
}

#[test]
fn missing_directory_is_false_for_an_existing_directory() {
    let directory = scratch("missing-existing");
    let config = changed("shell.directory", directory.to_str().unwrap());
    assert!(!config.missing_directory(None));
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn missing_directory_is_true_for_a_path_that_does_not_exist() {
    let config = changed("shell.directory", "/nonexistent/dartel-directory");
    assert!(config.missing_directory(None));
}

#[test]
fn missing_directory_is_true_for_a_file() {
    let directory = scratch("missing-file");
    let file = directory.join("file");
    fs::write(&file, b"").unwrap();
    let config = changed("shell.directory", file.to_str().unwrap());
    assert!(config.missing_directory(None));
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn missing_directory_looks_under_the_home_directory_for_a_leading_tilde() {
    let home = scratch("missing-home");
    fs::create_dir(home.join("src")).unwrap();
    let config = changed("shell.directory", "~/src");
    assert!(!config.missing_directory(Some(&home)));
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn missing_directory_is_true_for_a_leading_tilde_without_a_home_directory() {
    let config = changed("shell.directory", "~/src");
    assert!(config.missing_directory(None));
}

#[test]
fn default_config_has_no_fallback_fonts() {
    assert_eq!(Config::default().font_fallback, Vec::<String>::new());
}

#[test]
fn font_fallback_is_read_in_its_order() {
    assert_eq!(
        parse("[font]\nfallback = [\"IPAGothic\", \"Noto Sans CJK JP\"]")
            .unwrap()
            .font_fallback,
        ["IPAGothic", "Noto Sans CJK JP"]
    );
}

#[test]
fn font_fallback_accepts_an_array_over_several_lines() {
    assert_eq!(
        parse("[font]\nfallback = [\n  'IPAGothic',\n  \"Unifont\",\n]")
            .unwrap()
            .font_fallback,
        ["IPAGothic", "Unifont"]
    );
}

#[test]
fn font_fallback_accepts_the_most_names_of_the_longest_length() {
    let names = longest_names();
    let config = parse(&format!(
        "font.fallback = [{}]",
        names
            .iter()
            .map(|name| format!("\"{name}\""))
            .collect::<Vec<_>>()
            .join(", ")
    ))
    .unwrap();
    assert_eq!(config.font_fallback, names);
}

#[test]
fn font_fallback_counts_the_bytes_of_a_name() {
    assert_eq!(
        rejected(&format!("font.fallback = [\"{}\"]", "\u{3042}".repeat(86))),
        refusal(
            1,
            "`font.fallback` must be an array of at most 16 strings of 1 to 255 bytes"
        )
    );
}

#[test]
fn font_fallback_that_is_not_an_array_is_rejected() {
    assert_eq!(
        rejected("[font]\nfallback = \"IPAGothic\""),
        refusal(
            2,
            "`font.fallback` must be an array of at most 16 strings of 1 to 255 bytes"
        )
    );
}

#[test]
fn font_fallback_with_an_element_that_is_not_a_string_is_rejected() {
    for element in ["1", "true", "[\"IPAGothic\"]", "{ name = \"IPAGothic\" }"] {
        assert_eq!(
            rejected(&format!("[font]\nfallback = [\"Unifont\", {element}]")),
            refusal(
                2,
                "`font.fallback` must be an array of at most 16 strings of 1 to 255 bytes"
            )
        );
    }
}

#[test]
fn font_fallback_with_an_empty_name_is_rejected() {
    assert_eq!(
        rejected("[font]\nfallback = [\"IPAGothic\", \"\"]"),
        refusal(
            2,
            "`font.fallback` must be an array of at most 16 strings of 1 to 255 bytes"
        )
    );
}

#[test]
fn font_fallback_with_more_than_sixteen_names_is_rejected() {
    assert_eq!(
        rejected(&format!(
            "font.fallback = [{}]",
            vec!["\"IPAGothic\""; 17].join(", ")
        )),
        refusal(
            1,
            "`font.fallback` must be an array of at most 16 strings of 1 to 255 bytes"
        )
    );
}

#[test]
fn font_fallback_with_a_name_longer_than_255_bytes_is_rejected() {
    assert_eq!(
        rejected(&format!("font.fallback = [\"{}\"]", "x".repeat(256))),
        refusal(
            1,
            "`font.fallback` must be an array of at most 16 strings of 1 to 255 bytes"
        )
    );
}

#[test]
fn font_fallback_that_names_a_font_twice_is_rejected() {
    assert_eq!(
        rejected("[font]\nfallback = [\"IPAGothic\", \"Unifont\", \"IPAGothic\"]"),
        refusal(
            2,
            "`font.fallback` must be an array that names each font once, not \"IPAGothic\" more than once"
        )
    );
}

#[test]
fn font_fallback_names_that_differ_in_case_are_different_fonts() {
    assert_eq!(
        parse("font.fallback = [\"Unifont\", \"unifont\"]")
            .unwrap()
            .font_fallback,
        ["Unifont", "unifont"]
    );
}

#[test]
fn with_rejects_fallback_fonts_that_name_a_font_twice() {
    assert_eq!(
        refused("font.fallback", "Unifont, IPAGothic, Unifont"),
        "`font.fallback` must be an array that names each font once, not \"Unifont\" more than once"
    );
}

#[test]
fn empty_font_family_is_rejected() {
    assert_eq!(
        rejected("[font]\nfamily = \"\""),
        refusal(
            2,
            "`font.family` must be a font family name, not an empty string"
        )
    );
}

#[test]
fn with_rejects_an_empty_font_family() {
    assert_eq!(
        refused("font.family", ""),
        "`font.family` must be a font family name, not an empty string"
    );
}

#[test]
fn to_toml_writes_the_fallback_fonts_as_an_array() {
    let config = Config {
        font_fallback: vec!["IPAGothic".to_owned(), "Noto Sans CJK JP".to_owned()],
        ..sample()
    };
    assert!(
        config
            .to_toml()
            .contains("\nfallback = [\"IPAGothic\", \"Noto Sans CJK JP\"]\n")
    );
}

#[test]
fn fallback_fonts_with_special_characters_survive_a_round_trip() {
    let config = Config {
        font_fallback: vec![
            "A \"B\" \\ C\u{7}".to_owned(),
            "\u{30e1}\u{30a4}\u{30ea}\u{30aa}".to_owned(),
            "IPAGothic".to_owned(),
        ],
        ..sample()
    };
    assert_eq!(parse(&config.to_toml()), Ok(config));
}

#[test]
fn default_cell_is_the_size_of_the_font_with_ligatures() {
    let config = Config::default();
    assert_eq!(
        (config.cell_height, config.cell_width, config.ligatures),
        (0, 0, Ligatures::On)
    );
}

#[test]
fn cell_settings_are_read() {
    let config = parse("[font]\ncell-height = 4\ncell-width = -1\nligatures = false").unwrap();
    assert_eq!(
        (config.cell_height, config.cell_width, config.ligatures),
        (4, -1, Ligatures::Off)
    );
}

#[test]
fn cell_adjustments_accept_the_ends_of_their_range() {
    let config = parse("[font]\ncell-height = -8\ncell-width = 32").unwrap();
    assert_eq!((config.cell_height, config.cell_width), (-8, 32));
}

#[test]
fn cell_adjustment_outside_its_range_is_rejected() {
    for (key, value) in [
        ("cell-height", -9),
        ("cell-height", 33),
        ("cell-width", -9),
        ("cell-width", 33),
    ] {
        assert_eq!(
            rejected(&format!("[font]\n{key} = {value}")),
            refusal(2, &format!("`font.{key}` must be an integer from -8 to 32"))
        );
    }
}

#[test]
fn cell_adjustment_that_is_not_an_integer_is_rejected() {
    for value in ["1.5", "\"2\"", "true"] {
        assert_eq!(
            rejected(&format!("[font]\ncell-height = {value}")),
            refusal(2, "`font.cell-height` must be an integer from -8 to 32")
        );
    }
}

#[test]
fn ligatures_that_are_not_a_boolean_are_rejected() {
    assert_eq!(
        rejected("[font]\nligatures = \"off\""),
        refusal(2, "`font.ligatures` must be true or false")
    );
}

#[test]
fn to_toml_writes_the_cell_settings_after_the_font_size() {
    let config = Config {
        cell_height: -2,
        cell_width: 3,
        ligatures: Ligatures::Off,
        ..sample()
    };
    assert!(config.to_toml().contains(
        "\nsize = 13.0\ncell-height = -2\ncell-width = 3\nligatures = false\nfeatures = []\nambiguous-wide = false\n\n[window]\n"
    ));
}

#[test]
fn written_cell_settings_read_back_as_the_same_config() {
    for (cell_height, cell_width, ligatures) in [(-8, 32, Ligatures::Off), (32, -8, Ligatures::On)]
    {
        let config = Config {
            cell_height,
            cell_width,
            ligatures,
            ..sample()
        };
        assert_eq!(parse(&config.to_toml()), Ok(config));
    }
}

#[test]
fn encoded_cell_settings_decode_to_the_same_config() {
    for (cell_height, cell_width, ligatures) in [(-8, 32, Ligatures::Off), (32, -8, Ligatures::On)]
    {
        let config = Config {
            cell_height,
            cell_width,
            ligatures,
            ..sample()
        };
        assert_eq!(Config::decode(&config.encode()), Some(config));
    }
}

#[test]
fn settings_show_a_negative_cell_adjustment_with_its_sign() {
    let config = Config {
        cell_height: -3,
        ..sample()
    };
    assert_eq!(value(&config, "font.cell-height"), "-3");
}

#[test]
fn with_reads_a_negative_cell_adjustment() {
    assert_eq!(changed("font.cell-height", "-3").cell_height, -3);
}

#[test]
fn with_rejects_a_cell_adjustment_outside_its_range() {
    assert_eq!(
        refused("font.cell-width", "-9"),
        "`font.cell-width` must be an integer from -8 to 32"
    );
}

#[test]
fn with_rejects_a_lone_minus_sign_as_a_number() {
    assert_eq!(
        refused("font.cell-width", "-"),
        "`font.cell-width` must be an integer from -8 to 32"
    );
}

#[test]
fn with_turns_off_ligatures() {
    assert_eq!(changed("font.ligatures", "false").ligatures, Ligatures::Off);
}

#[test]
fn default_config_has_no_font_features() {
    assert_eq!(Config::default().font_features, []);
}

#[test]
fn font_features_are_read_in_their_order() {
    assert_eq!(
        parse("[font]\nfeatures = [\"zero\", \"-calt\", \"cv01=2\"]")
            .unwrap()
            .font_features,
        [
            FontFeature {
                tag: *b"zero",
                value: 1
            },
            FontFeature {
                tag: *b"calt",
                value: 0
            },
            FontFeature {
                tag: *b"cv01",
                value: 2
            },
        ]
    );
}

#[test]
fn font_feature_with_the_value_zero_is_turned_off() {
    assert_eq!(
        FontFeature::parse("calt=0"),
        Some(FontFeature {
            tag: *b"calt",
            value: 0
        })
    );
}

#[test]
fn font_feature_with_the_value_one_is_written_without_it() {
    assert_eq!(FontFeature::parse("zero=1").unwrap().to_string(), "zero");
}

#[test]
fn font_features_that_are_not_an_array_of_features_are_rejected() {
    for value in [
        "\"zero\"",
        "[1]",
        "[\"\"]",
        "[\"-\"]",
        "[\"zer\"]",
        "[\"zeros\"]",
        "[\"ze o\"]",
        "[\"+zero\"]",
        "[\"-zero=1\"]",
        "[\"cv01=\"]",
        "[\"cv01=x\"]",
        "[\"cv01=-1\"]",
        "[\"cv01=65536\"]",
        "[\"\u{3042}a\"]",
    ] {
        assert_eq!(
            rejected(&format!("[font]\nfeatures = {value}")),
            refusal(
                2,
                "`font.features` must be an array of at most 32 OpenType features such as \"zero\", \"-calt\", or \"cv01=2\""
            )
        );
    }
}

#[test]
fn font_features_accept_thirty_two_features() {
    let names: Vec<String> = (1..=32).map(|index| format!("\"cv{index:02}\"")).collect();
    assert_eq!(
        parse(&format!("font.features = [{}]", names.join(", ")))
            .unwrap()
            .font_features
            .len(),
        32
    );
}

#[test]
fn more_than_thirty_two_font_features_are_rejected() {
    let names: Vec<String> = (1..=33).map(|index| format!("\"cv{index:02}\"")).collect();
    assert_eq!(
        rejected(&format!("font.features = [{}]", names.join(", "))),
        refusal(
            1,
            "`font.features` must be an array of at most 32 OpenType features such as \"zero\", \"-calt\", or \"cv01=2\""
        )
    );
}

#[test]
fn font_features_that_name_a_feature_twice_are_rejected() {
    assert_eq!(
        rejected("[font]\nfeatures = [\"cv01\", \"zero\", \"cv01=2\"]"),
        refusal(
            2,
            "`font.features` must be an array that names each feature once, not \"cv01\" more than once"
        )
    );
}

#[test]
fn to_toml_writes_the_font_features_after_the_ligatures() {
    assert!(
        featured(&["zero", "-calt", "cv01=2"])
            .to_toml()
            .contains("\nligatures = true\nfeatures = [\"zero\", \"-calt\", \"cv01=2\"]\n")
    );
}

#[test]
fn written_font_features_read_back_as_the_same_config() {
    let config = featured(&["zero", "-calt", "cv01=2"]);
    assert_eq!(parse(&config.to_toml()), Ok(config));
}

#[test]
fn encoded_font_features_decode_to_the_same_config() {
    let config = featured(&["zero", "-calt", "cv01=65535"]);
    assert_eq!(Config::decode(&config.encode()), Some(config));
}

#[test]
fn settings_show_the_font_features_joined_by_commas() {
    assert_eq!(
        value(&featured(&["zero", "-calt"]), "font.features"),
        "zero, -calt"
    );
}

#[test]
fn with_reads_font_features_separated_by_commas() {
    assert_eq!(
        changed("font.features", "zero, cv01=2").font_features,
        chosen(&["zero", "cv01=2"])
    );
}

#[test]
fn default_counts_ambiguous_characters_as_one_cell() {
    assert_eq!(Config::default().ambiguous, Ambiguous::Narrow);
}

#[test]
fn ambiguous_wide_is_read() {
    for (text, ambiguous) in [("true", Ambiguous::Wide), ("false", Ambiguous::Narrow)] {
        assert_eq!(
            parse(&format!("[font]\nambiguous-wide = {text}"))
                .unwrap()
                .ambiguous,
            ambiguous
        );
    }
}

#[test]
fn ambiguous_wide_that_is_not_a_boolean_is_rejected() {
    for value in ["2", "\"wide\""] {
        assert_eq!(
            rejected(&format!("[font]\nambiguous-wide = {value}")),
            refusal(2, "`font.ambiguous-wide` must be true or false")
        );
    }
}

#[test]
fn to_toml_writes_the_ambiguous_width_after_the_font_features() {
    let config = Config {
        ambiguous: Ambiguous::Wide,
        ..sample()
    };
    assert!(
        config
            .to_toml()
            .contains("\nligatures = true\nfeatures = []\nambiguous-wide = true\n\n[window]\n")
    );
}

#[test]
fn written_ambiguous_width_reads_back_as_the_same_config() {
    for ambiguous in Ambiguous::ALL {
        let config = Config {
            ambiguous,
            ..sample()
        };
        assert_eq!(parse(&config.to_toml()), Ok(config));
    }
}

#[test]
fn with_counts_ambiguous_characters_as_two_cells() {
    assert_eq!(
        changed("font.ambiguous-wide", "true").ambiguous,
        Ambiguous::Wide
    );
}

#[test]
fn font_size_accepts_an_integer() {
    assert_eq!(parse("font.size = 16").unwrap().font_size, 16.0);
}

#[test]
fn window_settings_are_read() {
    let config = parse("[window]\ncolumns = 120\nlines = 40\npadding = 0").unwrap();
    assert_eq!(
        (config.columns, config.lines, config.padding),
        (120, 40, 0.0)
    );
}

#[test]
fn scrollback_lines_are_read() {
    assert_eq!(parse("scrollback.lines = 0").unwrap().scrollback, 0);
}

#[test]
fn default_hold_keeps_a_tab_open_after_a_failure() {
    assert_eq!(Config::default().hold, Hold::NonZero);
}

#[test]
fn upgraded_hold_closes_the_tab() {
    assert_eq!(Config::upgraded().hold, Hold::Never);
}

#[test]
fn shell_hold_is_read() {
    for (text, hold) in [
        ("never", Hold::Never),
        ("non-zero", Hold::NonZero),
        ("always", Hold::Always),
    ] {
        assert_eq!(
            parse(&format!("[shell]\nhold = \"{text}\"")).unwrap().hold,
            hold
        );
    }
}

#[test]
fn shell_hold_survives_a_round_trip() {
    for hold in Hold::ALL {
        let config = Config {
            hold,
            ..Config::default()
        };
        assert_eq!(parse(&config.to_toml()), Ok(config));
    }
}

#[test]
fn hold_keeps_the_tab_by_its_value_and_the_success_of_the_shell() {
    assert_eq!(
        Hold::ALL.map(|hold| (hold.keeps(true), hold.keeps(false))),
        [(false, false), (false, true), (true, true)]
    );
}

#[test]
fn base_colors_are_read() {
    let config =
        parse("[colors]\nforeground = \"#010203\"\nbackground = \"#abc\"\ncursor = \"#0A0B0C\"")
            .unwrap();
    assert_eq!(config.foreground, Rgb::new(1, 2, 3));
    assert_eq!(config.background, Rgb::new(0xAA, 0xBB, 0xCC));
    assert_eq!(config.cursor, Rgb::new(10, 11, 12));
}

#[test]
fn color_with_an_alpha_channel_drops_the_alpha() {
    assert_eq!(
        parse("colors.cursor = \"#01020380\"").unwrap().cursor,
        Rgb::new(1, 2, 3)
    );
}

#[test]
fn color_with_an_alpha_channel_warns_that_the_alpha_is_ignored() {
    assert_eq!(
        warned("[colors]\n\ncursor = \"#01020380\""),
        [alpha(3, "colors.cursor")]
    );
}

#[test]
fn color_with_an_alpha_just_below_opaque_warns() {
    assert_eq!(
        warned("[colors]\ncursor = \"#010203FE\""),
        [alpha(2, "colors.cursor")]
    );
}

#[test]
fn shade_with_an_opaque_alpha_channel_gives_no_warning() {
    assert_eq!(warned("[colors.bright]\nred = \"#FF0000FF\""), []);
}

#[test]
fn color_with_a_lowercase_opaque_alpha_channel_gives_no_warning() {
    assert_eq!(warned("[colors]\ncursor = \"#010203ff\""), []);
}

#[test]
fn color_with_an_opaque_alpha_channel_applies_its_color() {
    assert_eq!(
        parse("colors.cursor = \"#010203FF\"").unwrap().cursor,
        Rgb::new(1, 2, 3)
    );
}

#[test]
fn colors_without_an_alpha_channel_give_no_warning() {
    assert_eq!(
        warned("[colors]\nforeground = \"#E0E0E0\"\nbackground = \"#000\""),
        []
    );
}

#[test]
fn alpha_warnings_come_in_the_order_of_their_lines() {
    assert_eq!(
        warned("colors.bright.red = \"#FF000080\"\n[colors.normal]\nred = \"#FF000080\""),
        [alpha(1, "colors.bright.red"), alpha(3, "colors.normal.red")]
    );
}

#[test]
fn warnings_do_not_stop_a_file_with_errors_from_failing() {
    assert_eq!(
        rejected("[colors]\ncursor = \"#01020380\"\nbackground = \"black\""),
        refusal(3, "`colors.background` must be a color such as \"#212733\"")
    );
}

#[test]
fn with_warns_about_an_alpha_channel() {
    let parsed = sample().with("colors.cursor", "#01020380").unwrap();
    assert_eq!(parsed.config.cursor, Rgb::new(1, 2, 3));
    assert_eq!(
        messages(&parsed.warnings),
        ["`colors.cursor` has an alpha channel, which is ignored"]
    );
}

#[test]
fn foreground_below_four_and_a_half_to_one_warns() {
    let white = Rgb::new(0xFF, 0xFF, 0xFF);
    assert_eq!(
        colored(Rgb::new(0x77, 0x77, 0x77), white, Rgb::new(0, 0, 0))
            .warnings(&installed(&["Test Mono"]), &[]),
        [Warning {
            line: None,
            issue: Issue::Contrast {
                key: "colors.foreground",
                ratio: 4.47,
                least: 4.5
            }
        }]
    );
}

#[test]
fn foreground_at_four_and_a_half_to_one_gives_no_warning() {
    let white = Rgb::new(0xFF, 0xFF, 0xFF);
    assert_eq!(
        colored(Rgb::new(0x76, 0x76, 0x76), white, Rgb::new(0, 0, 0))
            .warnings(&installed(&["Test Mono"]), &[]),
        []
    );
}

#[test]
fn cursor_below_three_to_one_warns() {
    let white = Rgb::new(0xFF, 0xFF, 0xFF);
    assert_eq!(
        colored(Rgb::new(0, 0, 0), white, Rgb::new(0x99, 0x99, 0x99))
            .warnings(&installed(&["Test Mono"]), &[]),
        [Warning {
            line: None,
            issue: Issue::Contrast {
                key: "colors.cursor",
                ratio: 2.84,
                least: 3.0
            }
        }]
    );
}

#[test]
fn cursor_at_three_to_one_gives_no_warning() {
    let white = Rgb::new(0xFF, 0xFF, 0xFF);
    assert_eq!(
        colored(Rgb::new(0, 0, 0), white, Rgb::new(0x94, 0x94, 0x94))
            .warnings(&installed(&["Test Mono"]), &[]),
        []
    );
}

#[test]
fn ansi_colors_are_not_checked_for_contrast() {
    let config = Config {
        ansi: [sample().background; 16],
        ..sample()
    };
    assert_eq!(config.warnings(&installed(&["Test Mono"]), &[]), []);
}

#[test]
fn default_config_gives_no_warning_when_its_font_is_installed() {
    let config = Config::default();
    assert_eq!(
        config.warnings(std::slice::from_ref(&config.font_family), &[]),
        []
    );
}

#[test]
fn font_family_that_is_not_installed_warns_with_the_closest_installed_family() {
    let config = Config {
        font_family: "DejaVu Sans Mnoo".to_owned(),
        ..sample()
    };
    assert_eq!(
        config.warnings(
            &installed(&["DejaVu Sans", "DejaVu Sans Mono", "Noto Sans"]),
            &[]
        ),
        [Warning {
            line: None,
            issue: Issue::Missing {
                key: "font.family",
                name: "DejaVu Sans Mnoo".to_owned(),
                closest: Some("DejaVu Sans Mono".to_owned())
            }
        }]
    );
}

#[test]
fn font_family_in_another_case_warns_with_the_installed_spelling() {
    let config = Config {
        font_family: "dejavu sans mono".to_owned(),
        ..sample()
    };
    assert_eq!(
        messages(&config.warnings(&installed(&["DejaVu Sans Mono"]), &[])),
        [
            "`font.family` \"dejavu sans mono\" is not installed, the closest installed family is \"DejaVu Sans Mono\""
        ]
    );
}

#[test]
fn font_family_far_from_every_installed_family_warns_without_a_suggestion() {
    assert_eq!(
        messages(&sample().warnings(&installed(&["Noto Sans CJK JP"]), &[])),
        ["`font.family` \"Test Mono\" is not installed"]
    );
}

#[test]
fn each_fallback_font_that_is_not_installed_warns() {
    let config = Config {
        font_fallback: vec![
            "IPAGothic".to_owned(),
            "Unifnot".to_owned(),
            "Wingdings".to_owned(),
        ],
        ..sample()
    };
    assert_eq!(
        messages(&config.warnings(&installed(&["IPAGothic", "Test Mono", "Unifont"]), &[])),
        [
            "`font.fallback` \"Unifnot\" is not installed, the closest installed family is \"Unifont\"",
            "`font.fallback` \"Wingdings\" is not installed",
        ]
    );
}

#[test]
fn installed_fonts_give_no_warning() {
    let config = Config {
        font_fallback: vec!["IPAGothic".to_owned()],
        ..sample()
    };
    assert_eq!(
        config.warnings(&installed(&["IPAGothic", "Test Mono"]), &[]),
        []
    );
}

#[test]
fn each_font_feature_that_the_font_lacks_warns() {
    assert_eq!(
        messages(
            &featured(&["zero", "ss99", "-liga"])
                .warnings(&installed(&["Test Mono"]), &[*b"calt", *b"zero"])
        ),
        [
            "`font.features` \"ss99\" is not a feature of the font",
            "`font.features` \"liga\" is not a feature of the font",
        ]
    );
}

#[test]
fn font_features_of_the_font_give_no_warning() {
    assert_eq!(
        featured(&["zero", "-calt"]).warnings(&installed(&["Test Mono"]), &[*b"calt", *b"zero"]),
        []
    );
}

#[test]
fn warnings_list_contrast_before_fonts() {
    let config = Config {
        font_fallback: vec!["Wingdings".to_owned()],
        ..colored(
            Rgb::new(0x80, 0x80, 0x80),
            Rgb::new(0x80, 0x80, 0x80),
            Rgb::new(0x80, 0x80, 0x80),
        )
    };
    assert_eq!(
        messages(&config.warnings(&[], &[])),
        [
            "`colors.foreground` on `colors.background` has a contrast ratio of 1.00:1, below 4.5:1",
            "`colors.cursor` on `colors.background` has a contrast ratio of 1.00:1, below 3:1",
            "`font.family` \"Test Mono\" is not installed",
            "`font.fallback` \"Wingdings\" is not installed",
        ]
    );
}

#[test]
fn warning_display_starts_with_its_line() {
    assert_eq!(
        alpha(4, "colors.cursor").to_string(),
        "line 4: `colors.cursor` has an alpha channel, which is ignored"
    );
}

#[test]
fn warning_display_without_a_line_is_the_message() {
    assert_eq!(
        Warning {
            line: None,
            issue: Issue::Missing {
                key: "font.family",
                name: "Test Mono".to_owned(),
                closest: None
            }
        }
        .to_string(),
        "`font.family` \"Test Mono\" is not installed"
    );
}

#[test]
fn contrast_display_gives_the_ratio_and_its_minimum() {
    assert_eq!(
        Issue::Contrast {
            key: "colors.foreground",
            ratio: 4.47,
            least: 4.5
        }
        .to_string(),
        "`colors.foreground` on `colors.background` has a contrast ratio of 4.47:1, below 4.5:1"
    );
}

#[test]
fn contrast_display_writes_a_whole_minimum_without_decimals() {
    assert_eq!(
        Issue::Contrast {
            key: "colors.cursor",
            ratio: 2.84,
            least: 3.0
        }
        .to_string(),
        "`colors.cursor` on `colors.background` has a contrast ratio of 2.84:1, below 3:1"
    );
}

#[test]
fn missing_font_display_gives_the_closest_installed_family() {
    assert_eq!(
        Issue::Missing {
            key: "font.family",
            name: "DejaVu Sans Mnoo".to_owned(),
            closest: Some("DejaVu Sans Mono".to_owned())
        }
        .to_string(),
        "`font.family` \"DejaVu Sans Mnoo\" is not installed, the closest installed family is \"DejaVu Sans Mono\""
    );
}

#[test]
fn normal_colors_fill_the_first_eight_entries() {
    let config = parse(
        "[colors.normal]\nblack = \"#000001\"\nred = \"#000002\"\ngreen = \"#000003\"\nyellow = \"#000004\"\nblue = \"#000005\"\nmagenta = \"#000006\"\ncyan = \"#000007\"\nwhite = \"#000008\"",
    )
    .unwrap();
    let expected: Vec<_> = (1..=8).map(|blue| Rgb::new(0, 0, blue)).collect();
    assert_eq!(config.ansi[..8], expected);
    assert_eq!(config.ansi[8..], Config::default().ansi[8..]);
}

#[test]
fn bright_colors_fill_the_last_eight_entries() {
    let config = parse(
        "[colors.bright]\nblack = \"#000001\"\nred = \"#000002\"\ngreen = \"#000003\"\nyellow = \"#000004\"\nblue = \"#000005\"\nmagenta = \"#000006\"\ncyan = \"#000007\"\nwhite = \"#000008\"",
    )
    .unwrap();
    let expected: Vec<_> = (1..=8).map(|blue| Rgb::new(0, 0, blue)).collect();
    assert_eq!(config.ansi[8..], expected);
    assert_eq!(config.ansi[..8], Config::default().ansi[..8]);
}

#[test]
fn syntax_error_keeps_its_line() {
    assert_eq!(rejected("[font]\nsize ="), refusal(2, "expected a value"));
}

#[test]
fn unknown_top_level_key_is_rejected() {
    assert_eq!(rejected("theme = 1"), refusal(1, "unknown key `theme`"));
}

#[test]
fn unknown_font_key_is_rejected() {
    assert_eq!(
        rejected("[font]\nweight = 1"),
        refusal(2, "unknown key `font.weight`")
    );
}

#[test]
fn unknown_window_key_is_rejected() {
    assert_eq!(
        rejected("[window]\ntitle = 1"),
        refusal(2, "unknown key `window.title`")
    );
}

#[test]
fn unknown_scrollback_key_is_rejected() {
    assert_eq!(
        rejected("[scrollback]\nlimit = 1"),
        refusal(2, "unknown key `scrollback.limit`")
    );
}

#[test]
fn unknown_shell_key_is_rejected() {
    assert_eq!(
        rejected("[shell]\ncommand = \"/bin/sh\""),
        refusal(2, "unknown key `shell.command`")
    );
}

#[test]
fn unknown_colors_key_is_rejected() {
    assert_eq!(
        rejected("[colors]\nhighlight = \"#000000\""),
        refusal(2, "unknown key `colors.highlight`")
    );
}

#[test]
fn unknown_color_name_is_rejected() {
    assert_eq!(
        rejected("[colors.normal]\norange = \"#000000\""),
        refusal(2, "unknown key `colors.normal.orange`")
    );
}

#[test]
fn unknown_section_close_to_a_section_suggests_it() {
    assert_eq!(
        rejected("[colours]\nforeground = \"#E0E0E0\""),
        refusal(1, "unknown key `colours`, did you mean `colors`?")
    );
}

#[test]
fn unknown_key_close_to_a_key_of_its_section_suggests_it() {
    assert_eq!(
        rejected("[font]\nszie = 13"),
        refusal(2, "unknown key `font.szie`, did you mean `font.size`?")
    );
}

#[test]
fn key_suggestion_ignores_case() {
    assert_eq!(
        rejected("[Window]\ncolumns = 80"),
        refusal(1, "unknown key `Window`, did you mean `window`?")
    );
}

#[test]
fn unknown_normal_shade_close_to_a_shade_suggests_it() {
    assert_eq!(
        rejected("[colors.normal]\nmagneta = \"#000000\""),
        refusal(
            2,
            "unknown key `colors.normal.magneta`, did you mean `colors.normal.magenta`?"
        )
    );
}

#[test]
fn unknown_bright_shade_close_to_a_shade_suggests_it() {
    assert_eq!(
        rejected("[colors.bright]\ncyna = \"#000000\""),
        refusal(
            2,
            "unknown key `colors.bright.cyna`, did you mean `colors.bright.cyan`?"
        )
    );
}

#[test]
fn every_error_of_the_file_is_reported_with_its_line() {
    assert_eq!(
        rejected(
            "theme = 1\n[font]\nfamily = \"\"\nsize = 1\n[window]\nlines = 0\n[colors]\ncursor = \"red\""
        ),
        vec![
            (1, "unknown key `theme`".to_owned()),
            (
                3,
                "`font.family` must be a font family name, not an empty string".to_owned()
            ),
            (4, "`font.size` must be a number from 4 to 96".to_owned()),
            (
                6,
                "`window.lines` must be an integer from 1 to 1000".to_owned()
            ),
            (
                8,
                "`colors.cursor` must be a color such as \"#212733\"".to_owned()
            ),
        ]
    );
}

#[test]
fn errors_are_reported_in_the_order_of_their_lines() {
    assert_eq!(
        rejected("colors.cursor = \"red\"\n[font]\nsize = 1\n[colors.normal]\nred = \"red\""),
        vec![
            (
                1,
                "`colors.cursor` must be a color such as \"#212733\"".to_owned()
            ),
            (3, "`font.size` must be a number from 4 to 96".to_owned()),
            (
                5,
                "`colors.normal.red` must be a color such as \"#212733\"".to_owned()
            ),
        ]
    );
}

#[test]
fn syntax_error_is_the_only_error_reported() {
    assert_eq!(
        rejected("font.size = 1\n[window\nlines = 0"),
        refusal(2, "expected `]` after the table name")
    );
}

#[test]
fn section_that_is_not_a_table_is_rejected() {
    for section in [
        "control",
        "clipboard",
        "font",
        "window",
        "scrollback",
        "shell",
        "colors",
        "keys",
    ] {
        assert_eq!(
            rejected(&format!("{section} = 1")),
            refusal(1, &format!("`{section}` must be a table"))
        );
    }
}

#[test]
fn color_group_that_is_not_a_table_is_rejected() {
    for group in ["normal", "bright", "selection"] {
        assert_eq!(
            rejected(&format!("[colors]\n{group} = 1")),
            refusal(2, &format!("`colors.{group}` must be a table"))
        );
    }
}

#[test]
fn font_family_that_is_not_a_string_is_rejected() {
    assert_eq!(
        rejected("font.family = 1"),
        refusal(1, "`font.family` must be a string")
    );
}

#[test]
fn font_size_outside_the_range_is_rejected() {
    for size in ["3.9", "97", "nan", "\"13\""] {
        assert_eq!(
            rejected(&format!("font.size = {size}")),
            refusal(1, "`font.size` must be a number from 4 to 96")
        );
    }
}

#[test]
fn window_padding_outside_the_range_is_rejected() {
    for padding in ["-1", "64.5", "true"] {
        assert_eq!(
            rejected(&format!("window.padding = {padding}")),
            refusal(1, "`window.padding` must be a number from 0 to 64")
        );
    }
}

#[test]
fn window_columns_outside_the_range_are_rejected() {
    for columns in ["1", "1001", "80.0"] {
        assert_eq!(
            rejected(&format!("window.columns = {columns}")),
            refusal(1, "`window.columns` must be an integer from 2 to 1000")
        );
    }
}

#[test]
fn window_lines_outside_the_range_are_rejected() {
    for lines in ["0", "1001", "\"24\""] {
        assert_eq!(
            rejected(&format!("window.lines = {lines}")),
            refusal(1, "`window.lines` must be an integer from 1 to 1000")
        );
    }
}

#[test]
fn scrollback_lines_outside_the_range_are_rejected() {
    for lines in ["-1", "1000001", "1.5"] {
        assert_eq!(
            rejected(&format!("scrollback.lines = {lines}")),
            refusal(1, "`scrollback.lines` must be an integer from 0 to 1000000")
        );
    }
}

#[test]
fn shell_hold_other_than_the_three_values_is_rejected() {
    for hold in ["\"sometimes\"", "\"Never\"", "\"\"", "1", "true"] {
        assert_eq!(
            rejected(&format!("shell.hold = {hold}")),
            refusal(
                1,
                "`shell.hold` must be \"never\", \"non-zero\", or \"always\""
            )
        );
    }
}

#[test]
fn malformed_base_color_is_rejected() {
    for color in [
        "\"212733\"",
        "\"#21273\"",
        "\"#GG2733\"",
        "1",
        "\"rgb:21/27/33\"",
    ] {
        assert_eq!(
            rejected(&format!("colors.cursor = {color}")),
            refusal(1, "`colors.cursor` must be a color such as \"#212733\"")
        );
    }
}

#[test]
fn malformed_named_color_is_rejected() {
    assert_eq!(
        rejected("[colors.bright]\nred = \"red\""),
        refusal(2, "`colors.bright.red` must be a color such as \"#212733\"")
    );
}

#[test]
fn default_selection_is_the_earlier_blue_behind_the_color_of_the_text() {
    let config = Config::default();
    assert_eq!(
        (config.selection_background, config.selection_foreground),
        (Rgb::new(0x26, 0x4F, 0x78), None)
    );
}

#[test]
fn selection_colors_are_read() {
    let config =
        parse("[colors.selection]\nbackground = \"#010203\"\nforeground = \"#abc\"").unwrap();
    assert_eq!(config.selection_background, Rgb::new(1, 2, 3));
    assert_eq!(
        config.selection_foreground,
        Some(Rgb::new(0xAA, 0xBB, 0xCC))
    );
}

#[test]
fn empty_selection_foreground_keeps_the_color_of_the_text() {
    assert_eq!(
        parse("colors.selection.foreground = \"\"").map(|config| config.selection_foreground),
        Ok(None)
    );
}

#[test]
fn selection_colors_with_an_alpha_channel_warn_that_the_alpha_is_ignored() {
    assert_eq!(
        warned("[colors.selection]\nbackground = \"#264F7880\"\nforeground = \"#10101080\""),
        [
            alpha(2, "colors.selection.background"),
            alpha(3, "colors.selection.foreground"),
        ]
    );
}

#[test]
fn selection_colors_with_an_opaque_alpha_channel_give_no_warning() {
    assert_eq!(
        warned("[colors.selection]\nbackground = \"#264F78FF\"\nforeground = \"#101010ff\""),
        []
    );
}

#[test]
fn empty_selection_foreground_gives_no_warning() {
    assert_eq!(warned("colors.selection.foreground = \"\""), []);
}

#[test]
fn malformed_selection_background_is_rejected() {
    for color in ["\"\"", "\"264F78\"", "1", "\"rgb:26/4f/78\""] {
        assert_eq!(
            rejected(&format!("colors.selection.background = {color}")),
            refusal(
                1,
                "`colors.selection.background` must be a color such as \"#212733\""
            )
        );
    }
}

#[test]
fn malformed_selection_foreground_is_rejected() {
    for color in ["\"FFFFFF\"", "\"#GGGGGG\"", "false", "\"rgb:ff/ff/ff\""] {
        assert_eq!(
            rejected(&format!("colors.selection.foreground = {color}")),
            refusal(
                1,
                "`colors.selection.foreground` must be a color such as \"#212733\", or \"\" for the color of the text"
            )
        );
    }
}

#[test]
fn unknown_selection_key_is_rejected() {
    assert_eq!(
        rejected("[colors.selection]\ntext = \"#000000\""),
        refusal(2, "unknown key `colors.selection.text`")
    );
}

#[test]
fn to_toml_writes_the_selection_colors_after_the_bright_colors() {
    let config = Config {
        selection_background: Rgb::new(1, 2, 3),
        selection_foreground: Some(Rgb::new(4, 5, 6)),
        ..sample()
    };
    assert!(config.to_toml().contains(
        "white = \"#E5EFF5\"\n\n[colors.selection]\nbackground = \"#010203\"\nforeground = \"#040506\"\n\n[keys]\n"
    ));
}

#[test]
fn written_selection_colors_read_back_as_the_same_config() {
    for foreground in [None, Some(Rgb::new(4, 5, 6))] {
        let config = Config {
            selection_background: Rgb::new(1, 2, 3),
            selection_foreground: foreground,
            ..sample()
        };
        assert_eq!(parse(&config.to_toml()), Ok(config));
    }
}

#[test]
fn default_keys_are_the_platform_shortcuts() {
    assert_eq!(
        Action::ALL.map(|action| Keys::default()
            .get(action)
            .map_or_default(|shortcut| shortcut.to_string())),
        DEFAULT_SHORTCUTS
    );
}

#[test]
fn default_config_carries_the_default_keys() {
    assert_eq!(Config::default().keys, Keys::default());
}

#[test]
fn action_names_are_the_keys_of_the_keys_table() {
    assert_eq!(
        Action::ALL.map(Action::name),
        [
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
            "fullscreen",
            "secure-input",
            "start-host",
            "stop-host",
            "split-right",
            "split-below",
            "focus-left",
            "focus-right",
            "focus-up",
            "focus-down",
            "enlarge-pane",
            "equalize-panes",
            "border-left",
            "border-right",
            "border-up",
            "border-down",
            "swap-left",
            "swap-right",
            "swap-up",
            "swap-down",
            "pane-to-new-tab",
            "pane-to-previous-tab",
            "pane-to-next-tab",
        ]
    );
}

#[test]
fn default_fullscreen_shortcut_is_held_by_no_other_action() {
    let keys = Keys::default();
    let fullscreen = keys.get(Action::Fullscreen);
    assert!(fullscreen.is_some());
    assert!(
        Action::ALL
            .into_iter()
            .filter(|action| *action != Action::Fullscreen)
            .all(|action| keys.get(action) != fullscreen)
    );
}

#[test]
fn fullscreen_reads_its_shortcut_from_the_keys_table() {
    assert_eq!(
        bound("[keys]\nfullscreen = \"f11\"", Action::Fullscreen),
        Some(chord(Modifiers::NONE, Key::Named(Named::F11)))
    );
}

#[test]
fn fullscreen_without_a_shortcut_is_read_from_an_empty_value() {
    assert_eq!(bound("[keys]\nfullscreen = \"\"", Action::Fullscreen), None);
}

#[test]
fn default_fullscreen_shortcut_given_to_another_action_is_rejected() {
    assert_eq!(
        rejected(&format!("keys.copy-mode = \"{}\"", DEFAULT_SHORTCUTS[33])),
        refusal(
            1,
            "`keys.copy-mode` must be a shortcut that `keys.fullscreen` does not use"
        )
    );
}

#[test]
fn secure_input_has_no_default_shortcut() {
    assert_eq!(Keys::default().get(Action::SecureInput), None);
}

#[test]
fn secure_input_reads_its_shortcut_from_the_keys_table() {
    assert_eq!(
        bound("[keys]\nsecure-input = \"ctrl+alt+s\"", Action::SecureInput),
        Some(chord(Modifiers::CTRL | Modifiers::ALT, Key::Character('s')))
    );
}

#[test]
fn start_host_has_no_default_shortcut() {
    assert_eq!(Keys::default().get(Action::StartHost), None);
}

#[test]
fn stop_host_has_no_default_shortcut() {
    assert_eq!(Keys::default().get(Action::StopHost), None);
}

#[test]
fn start_host_reads_its_shortcut_from_the_keys_table() {
    assert_eq!(
        bound("[keys]\nstart-host = \"ctrl+alt+h\"", Action::StartHost),
        Some(chord(Modifiers::CTRL | Modifiers::ALT, Key::Character('h')))
    );
}

#[test]
fn stop_host_reads_its_shortcut_from_the_keys_table() {
    assert_eq!(
        bound("[keys]\nstop-host = \"ctrl+alt+j\"", Action::StopHost),
        Some(chord(Modifiers::CTRL | Modifiers::ALT, Key::Character('j')))
    );
}

#[test]
fn splits_read_their_shortcuts_from_the_keys_table() {
    let document = "[keys]\nsplit-right = \"ctrl+alt+r\"\nsplit-below = \"ctrl+alt+b\"";
    assert_eq!(
        [Action::SplitRight, Action::SplitBelow].map(|action| bound(document, action)),
        ['r', 'b'].map(|key| Some(chord(Modifiers::CTRL | Modifiers::ALT, Key::Character(key))))
    );
}

#[test]
fn enlarge_pane_without_a_shortcut_is_read_from_an_empty_value() {
    assert_eq!(
        bound("[keys]\nenlarge-pane = \"\"", Action::EnlargePane),
        None
    );
}

#[test]
fn borders_read_their_shortcuts_from_the_keys_table() {
    let document = "[keys]\nborder-left = \"ctrl+alt+h\"\nborder-down = \"ctrl+alt+j\"\nborder-up = \"ctrl+alt+k\"\nborder-right = \"ctrl+alt+l\"";
    assert_eq!(
        [
            Action::BorderLeft,
            Action::BorderDown,
            Action::BorderUp,
            Action::BorderRight,
        ]
        .map(|action| bound(document, action)),
        ['h', 'j', 'k', 'l']
            .map(|key| Some(chord(Modifiers::CTRL | Modifiers::ALT, Key::Character(key))))
    );
}

#[test]
fn moves_of_a_pane_to_another_tab_have_no_default_shortcut() {
    assert_eq!(
        [
            Action::PaneToNewTab,
            Action::PaneToPreviousTab,
            Action::PaneToNextTab,
        ]
        .map(|action| Keys::default().get(action)),
        [None; 3]
    );
}

#[test]
fn moves_of_a_pane_to_another_tab_read_their_shortcuts_from_the_keys_table() {
    let document = "[keys]\npane-to-new-tab = \"ctrl+alt+t\"\npane-to-previous-tab = \"ctrl+alt+[\"\npane-to-next-tab = \"ctrl+alt+]\"";
    assert_eq!(
        [
            Action::PaneToNewTab,
            Action::PaneToPreviousTab,
            Action::PaneToNextTab,
        ]
        .map(|action| bound(document, action)),
        ['t', '[', ']']
            .map(|key| Some(chord(Modifiers::CTRL | Modifiers::ALT, Key::Character(key))))
    );
}

#[cfg(target_os = "macos")]
#[test]
fn every_action_is_supported_on_macos() {
    assert!(Action::ALL.into_iter().all(Action::supported));
}

#[cfg(not(target_os = "macos"))]
#[test]
fn secure_input_is_the_one_action_not_supported_on_linux() {
    assert_eq!(
        Action::ALL
            .into_iter()
            .filter(|action| !action.supported())
            .collect::<Vec<_>>(),
        [Action::SecureInput]
    );
}

#[test]
fn modifiers_contain_their_parts_and_nothing_else() {
    let held = Modifiers::CTRL | Modifiers::ALT;
    assert!(held.contains(Modifiers::CTRL));
    assert!(held.contains(Modifiers::ALT));
    assert!(held.contains(Modifiers::NONE));
    assert!(!held.contains(Modifiers::CTRL | Modifiers::SHIFT));
    assert!(!held.contains(Modifiers::CMD));
}

#[test]
fn modifiers_count_their_parts() {
    assert_eq!(Modifiers::NONE.count(), 0);
    assert_eq!((Modifiers::CMD | Modifiers::SHIFT).count(), 2);
    assert_eq!((Modifiers::CMD | Modifiers::CMD).count(), 1);
}

#[test]
fn keys_set_replaces_one_shortcut() {
    let mut keys = Keys::default();
    keys.set(Action::Copy, None);
    assert_eq!(keys.get(Action::Copy), None);
    assert_eq!(keys.get(Action::Paste), Keys::default().get(Action::Paste));
}

#[test]
fn shortcut_display_writes_the_modifiers_in_a_fixed_order() {
    assert_eq!(
        chord(
            Modifiers::ALT | Modifiers::SHIFT | Modifiers::CTRL | Modifiers::CMD,
            Key::Character('k')
        )
        .to_string(),
        "cmd+ctrl+shift+alt+k"
    );
}

#[test]
fn shortcut_display_writes_the_name_of_a_named_key() {
    assert_eq!(
        chord(Modifiers::NONE, Key::Named(Named::PageDown)).to_string(),
        "pagedown"
    );
}

#[test]
fn shortcut_is_parsed_from_what_its_display_writes() {
    for text in ["cmd+ctrl+shift+alt+k", "ctrl++", "+", "a", "escape", "f12"] {
        assert_eq!(text.parse::<Shortcut>().unwrap().to_string(), text);
    }
}

#[test]
fn parsed_shortcut_ignores_the_case_of_its_names() {
    assert_eq!(
        "Ctrl+C".parse(),
        Ok(chord(Modifiers::CTRL, Key::Character('c')))
    );
    assert_eq!("PageUp".parse(), Ok(Shortcut::from(Named::PageUp)));
}

#[test]
fn capital_letter_alone_is_parsed_as_the_letter_with_shift() {
    assert_eq!(
        "G".parse(),
        Ok(chord(Modifiers::SHIFT, Key::Character('g')))
    );
}

#[test]
fn text_that_is_no_shortcut_is_refused_with_the_part_that_is_unknown() {
    for (text, message) in [
        ("ctrl+", "`ctrl+` is not a key such as ctrl+c"),
        (
            "crtl+c",
            "`crtl` in `crtl+c` is not cmd, ctrl, shift, or alt, did you mean `ctrl`?",
        ),
        (
            "ctrl+pgup",
            "`pgup` is not the name of a key, did you mean `pageup`?",
        ),
        ("return", "`return` is not the name of a key"),
    ] {
        assert_eq!(text.parse::<Shortcut>(), Err(message.to_owned()));
    }
}

#[test]
fn keys_are_read() {
    assert_eq!(
        read("[keys]\ncopy = \"alt+c\"", Action::Copy),
        chord(Modifiers::ALT, Key::Character('c'))
    );
}

#[test]
fn new_window_shortcut_is_read() {
    assert_eq!(
        read("keys.new-window = \"alt+n\"", Action::NewWindow),
        chord(Modifiers::ALT, Key::Character('n'))
    );
}

#[test]
fn new_window_shortcut_that_new_tab_uses_is_rejected() {
    assert_eq!(
        rejected(&format!("keys.new-window = \"{}\"", DEFAULT_SHORTCUTS[6])),
        refusal(
            1,
            "`keys.new-window` must be a shortcut that `keys.new-tab` does not use"
        )
    );
}

#[test]
fn keys_left_out_keep_their_defaults() {
    assert_eq!(
        bound("[keys]\ncopy = \"alt+c\"", Action::Paste),
        Keys::default().get(Action::Paste)
    );
}

#[test]
fn key_without_modifiers_is_read() {
    assert_eq!(
        read("keys.search = \"f5\"", Action::Search),
        chord(Modifiers::NONE, Key::Named(Named::F5))
    );
}

#[test]
fn shortcut_names_ignore_case() {
    assert_eq!(
        read("keys.page-up = \"CTRL+Shift+PageUp\"", Action::PageUp),
        chord(
            Modifiers::CTRL | Modifiers::SHIFT,
            Key::Named(Named::PageUp)
        )
    );
}

#[test]
fn letter_key_is_kept_in_lowercase() {
    assert_eq!(
        read("keys.copy = \"ctrl+C\"", Action::Copy),
        chord(Modifiers::CTRL, Key::Character('c'))
    );
}

#[test]
fn plus_key_follows_the_last_plus() {
    assert_eq!(
        read("keys.zoom-in = \"cmd++\"", Action::ZoomIn),
        chord(Modifiers::CMD, Key::Character('+'))
    );
}

#[test]
fn lone_plus_is_the_plus_key_and_needs_a_modifier() {
    assert_eq!(
        rejected("keys.zoom-in = \"+\""),
        refusal(
            1,
            "`keys.zoom-in` must be a shortcut with cmd, ctrl, or alt, because `+` would take a key from typing"
        )
    );
}

#[test]
fn character_key_without_a_modifier_is_rejected() {
    assert_eq!(
        rejected("keys.search = \"f\""),
        refusal(
            1,
            "`keys.search` must be a shortcut with cmd, ctrl, or alt, because `f` would take a key from typing"
        )
    );
}

#[test]
fn character_key_with_only_shift_is_rejected() {
    assert_eq!(
        rejected("keys.search = \"shift+f\""),
        refusal(
            1,
            "`keys.search` must be a shortcut with cmd, ctrl, or alt, because `shift+f` would take a key from typing"
        )
    );
}

#[test]
fn typing_keys_without_cmd_ctrl_or_alt_are_rejected() {
    for name in ["enter", "tab", "space", "backspace", "delete", "escape"] {
        for shortcut in [name.to_owned(), format!("shift+{name}")] {
            assert_eq!(
                rejected(&format!("keys.search = \"{shortcut}\"")),
                refusal(
                    1,
                    &format!(
                        "`keys.search` must be a shortcut with cmd, ctrl, or alt, because `{shortcut}` would take a key from typing"
                    )
                )
            );
        }
    }
}

#[test]
fn typing_keys_with_cmd_ctrl_or_alt_are_read() {
    for (prefix, modifiers) in [
        ("cmd", Modifiers::CMD),
        ("ctrl", Modifiers::CTRL),
        ("alt", Modifiers::ALT),
    ] {
        for (name, key) in [
            ("enter", Key::Named(Named::Enter)),
            ("tab", Key::Named(Named::Tab)),
            ("space", Key::Named(Named::Space)),
            ("backspace", Key::Named(Named::Backspace)),
            ("delete", Key::Named(Named::Delete)),
            ("escape", Key::Named(Named::Escape)),
            ("k", Key::Character('k')),
        ] {
            assert_eq!(
                read(
                    &format!("keys.search = \"{prefix}+{name}\""),
                    Action::Search
                ),
                chord(modifiers, key)
            );
        }
    }
}

#[test]
fn keys_that_do_not_type_need_no_modifier() {
    for (name, named) in [
        ("up", Named::Up),
        ("down", Named::Down),
        ("left", Named::Left),
        ("right", Named::Right),
        ("pageup", Named::PageUp),
        ("pagedown", Named::PageDown),
        ("home", Named::Home),
        ("end", Named::End),
        ("insert", Named::Insert),
        ("f1", Named::F1),
        ("f12", Named::F12),
    ] {
        for (prefix, modifiers) in [("", Modifiers::NONE), ("shift+", Modifiers::SHIFT)] {
            assert_eq!(
                read(
                    &format!(
                        "[keys]\npage-up = \"\"\npage-down = \"\"\nsearch = \"{prefix}{name}\""
                    ),
                    Action::Search
                ),
                chord(modifiers, Key::Named(named))
            );
        }
    }
}

#[test]
fn default_shortcuts_of_both_platforms_are_accepted() {
    for shortcuts in [MACOS_SHORTCUTS, LINUX_SHORTCUTS] {
        let keys = parse(&keys_document(&shortcuts)).unwrap().keys;
        assert_eq!(
            Action::ALL.map(|action| keys
                .get(action)
                .map_or_default(|shortcut| shortcut.to_string())),
            shortcuts
        );
    }
}

#[test]
fn every_named_key_is_read_by_its_name() {
    for (name, named) in [
        ("up", Named::Up),
        ("down", Named::Down),
        ("left", Named::Left),
        ("right", Named::Right),
        ("pageup", Named::PageUp),
        ("pagedown", Named::PageDown),
        ("home", Named::Home),
        ("end", Named::End),
        ("enter", Named::Enter),
        ("tab", Named::Tab),
        ("escape", Named::Escape),
        ("space", Named::Space),
        ("backspace", Named::Backspace),
        ("delete", Named::Delete),
        ("insert", Named::Insert),
        ("f1", Named::F1),
        ("f2", Named::F2),
        ("f3", Named::F3),
        ("f4", Named::F4),
        ("f5", Named::F5),
        ("f6", Named::F6),
        ("f7", Named::F7),
        ("f8", Named::F8),
        ("f9", Named::F9),
        ("f10", Named::F10),
        ("f11", Named::F11),
        ("f12", Named::F12),
    ] {
        assert_eq!(
            read(&format!("keys.copy = \"alt+{name}\""), Action::Copy),
            chord(Modifiers::ALT, Key::Named(named))
        );
        assert_eq!(
            chord(Modifiers::ALT, Key::Named(named)).to_string(),
            format!("alt+{name}")
        );
    }
}

#[test]
fn empty_string_leaves_the_action_without_a_shortcut() {
    assert_eq!(bound("keys.copy = \"\"", Action::Copy), None);
}

#[test]
fn swapped_shortcuts_are_accepted() {
    let config = parse("[keys]\npaste = \"ctrl+shift+c\"\ncopy = \"ctrl+shift+v\"").unwrap();
    assert_eq!(
        (
            config.keys.get(Action::Paste),
            config.keys.get(Action::Copy)
        ),
        (
            Some(chord(
                Modifiers::CTRL | Modifiers::SHIFT,
                Key::Character('c')
            )),
            Some(chord(
                Modifiers::CTRL | Modifiers::SHIFT,
                Key::Character('v')
            ))
        )
    );
}

#[test]
fn to_toml_writes_an_empty_string_for_an_action_without_a_shortcut() {
    let mut config = sample();
    config.keys.set(Action::CloseTab, None);
    assert!(config.to_toml().contains("\nclose-tab = \"\"\n"));
}

#[test]
fn keys_with_quote_characters_survive_a_round_trip() {
    let mut config = sample();
    config.keys.set(
        Action::Copy,
        Some(chord(Modifiers::ALT, Key::Character('"'))),
    );
    config.keys.set(
        Action::Paste,
        Some(chord(Modifiers::ALT, Key::Character('\\'))),
    );
    assert!(config.to_toml().contains("\ncopy = \"alt+\\\"\"\n"));
    assert!(config.to_toml().contains("\npaste = \"alt+\\\\\"\n"));
    assert_eq!(parse(&config.to_toml()), Ok(config));
}

#[test]
fn unknown_action_is_rejected() {
    assert_eq!(
        rejected("[keys]\nquit = \"ctrl+q\""),
        refusal(2, "unknown key `keys.quit`")
    );
}

#[test]
fn unknown_action_close_to_an_action_suggests_it() {
    assert_eq!(
        rejected("[keys]\nnew-tba = \"alt+t\""),
        refusal(
            2,
            "unknown key `keys.new-tba`, did you mean `keys.new-tab`?"
        )
    );
}

#[test]
fn every_bad_shortcut_of_the_keys_table_is_reported() {
    assert_eq!(
        rejected(
            "[keys]\npaste = \"alt+p\"\ncopy = \"alt+p\"\nsearch = \"s\"\nnew-tab = \"meta+t\""
        ),
        vec![
            (
                3,
                "`keys.copy` must be a shortcut that `keys.paste` does not use".to_owned()
            ),
            (
                4,
                "`keys.search` must be a shortcut with cmd, ctrl, or alt, because `s` would take a key from typing".to_owned()
            ),
            (
                5,
                "`keys.new-tab` must be a shortcut whose modifiers are cmd, ctrl, shift, or alt, not `meta`".to_owned()
            ),
        ]
    );
}

#[test]
fn shortcut_that_is_not_a_string_is_rejected() {
    assert_eq!(
        rejected("keys.copy = 1"),
        refusal(1, "`keys.copy` must be a string")
    );
}

#[test]
fn shortcut_ending_in_a_modifier_is_rejected() {
    assert_eq!(
        rejected("keys.copy = \"ctrl+\""),
        refusal(1, "`keys.copy` must be a shortcut such as \"ctrl+shift+c\"")
    );
}

#[test]
fn unknown_modifier_is_rejected() {
    assert_eq!(
        rejected("keys.copy = \"meta+c\""),
        refusal(
            1,
            "`keys.copy` must be a shortcut whose modifiers are cmd, ctrl, shift, or alt, not `meta`"
        )
    );
}

#[test]
fn unknown_modifier_close_to_a_modifier_suggests_it() {
    assert_eq!(
        rejected("keys.copy = \"crtl+c\""),
        refusal(
            1,
            "`keys.copy` must be a shortcut whose modifiers are cmd, ctrl, shift, or alt, not `crtl`, did you mean `ctrl`?"
        )
    );
}

#[test]
fn unknown_key_name_is_rejected() {
    assert_eq!(
        rejected("keys.copy = \"ctrl+volumeup\""),
        refusal(
            1,
            "`keys.copy` must be a shortcut that ends in a known key, not `volumeup`"
        )
    );
}

#[test]
fn unknown_key_name_close_to_a_key_name_suggests_it() {
    assert_eq!(
        rejected("keys.copy = \"alt+PageDwon\""),
        refusal(
            1,
            "`keys.copy` must be a shortcut that ends in a known key, not `PageDwon`, did you mean `pagedown`?"
        )
    );
}

#[test]
fn key_outside_ascii_is_rejected() {
    assert_eq!(
        rejected("keys.copy = \"ctrl+\u{e9}\""),
        refusal(
            1,
            "`keys.copy` must be a shortcut that ends in a known key, not `\u{e9}`"
        )
    );
}

#[test]
fn shortcut_used_twice_in_the_file_is_rejected_at_the_second_use() {
    assert_eq!(
        rejected("[keys]\npaste = \"alt+p\"\n\ncopy = \"ALT+P\""),
        refusal(
            4,
            "`keys.copy` must be a shortcut that `keys.paste` does not use"
        )
    );
}

#[test]
fn shortcut_of_a_default_action_is_rejected() {
    assert_eq!(
        rejected(&format!("keys.copy = \"{}\"", DEFAULT_SHORTCUTS[0])),
        refusal(
            1,
            "`keys.copy` must be a shortcut that `keys.paste` does not use"
        )
    );
}

#[test]
fn load_keeps_the_keys_for_the_next_start() {
    let directory = scratch("load-keys");
    let (file, state) = (
        directory.join("dartel.toml"),
        directory.join("settings.bin"),
    );
    fs::write(&file, "[keys]\ncopy = \"alt+c\"\npaste = \"\"").unwrap();
    let keys = load(&file, &state).unwrap().config.keys;
    assert_eq!(active(&state).keys, keys);
    assert_eq!(keys.get(Action::Paste), None);
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn load_keeps_the_fallback_fonts_for_the_next_start() {
    let directory = scratch("load-fallback");
    let (file, state) = (
        directory.join("dartel.toml"),
        directory.join("settings.bin"),
    );
    fs::write(
        &file,
        "[font]\nfallback = [\"WenQuanYi Zen Hei\", \"IPAGothic\"]",
    )
    .unwrap();
    let fallback = load(&file, &state).unwrap().config.font_fallback;
    assert_eq!(active(&state).font_fallback, fallback);
    assert_eq!(fallback, ["WenQuanYi Zen Hei", "IPAGothic"]);
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn encoded_config_decodes_to_the_same_config() {
    let config = Config {
        language: Language::Japanese,
        control: true,
        control_scope: Scope::Opened,
        clipboard_read: true,
        paste: Paste { confirm: false },
        option_as_meta: Meta::Both,
        font_family: "\u{30e1}\u{30a4}\u{30ea}\u{30aa}".to_owned(),
        font_fallback: vec!["IPAGothic".to_owned(), "\u{6587}\u{6cc9}".to_owned()],
        font_size: 15.5,
        cell_height: -8,
        cell_width: 32,
        ligatures: Ligatures::Off,
        font_features: chosen(&["zero", "-calt", "cv01=2"]),
        ambiguous: Ambiguous::Wide,
        columns: 132,
        lines: 43,
        padding: 2.5,
        scrollback: 250_000,
        program: "/usr/bin/fish".to_owned(),
        arguments: vec![
            "--login".to_owned(),
            String::new(),
            "\u{30bf}\u{30d6}".to_owned(),
        ],
        directory: "~/\u{4f5c}\u{696d}".to_owned(),
        hold: Hold::Always,
        foreground: Rgb::new(1, 2, 3),
        background: Rgb::new(4, 5, 6),
        cursor: Rgb::new(7, 8, 9),
        ansi: std::array::from_fn(|index| Rgb::new(index as u8, 100, 200)),
        cursor_shape: CursorShape::Underline,
        cursor_blink: true,
        selection_background: Rgb::new(10, 11, 12),
        selection_foreground: Some(Rgb::new(13, 14, 15)),
        mouse: Mouse {
            hide_while_typing: false,
        },
        remote: Remote {
            port: 2222,
            bind: IpAddr::V6(Ipv6Addr::LOCALHOST),
            hosts: Vec::new(),
        },
        keys: sample().keys,
        changes: vec![Change {
            key: "font.size".to_owned(),
            before: "13".to_owned(),
        }],
    };
    assert_eq!(Config::decode(&config.encode()), Some(config));
}

#[test]
fn encoded_selection_that_keeps_the_color_of_the_text_decodes_to_the_same_config() {
    let config = Config {
        selection_background: Rgb::new(10, 11, 12),
        selection_foreground: None,
        ..sample()
    };
    assert_eq!(Config::decode(&config.encode()), Some(config));
}

#[test]
fn encoded_keys_decode_to_the_same_keys() {
    let mut keys = Keys::default();
    keys.set(Action::Paste, None);
    keys.set(
        Action::Copy,
        Some(chord(
            Modifiers::CMD | Modifiers::CTRL | Modifiers::SHIFT | Modifiers::ALT,
            Key::Character('~'),
        )),
    );
    keys.set(
        Action::Search,
        Some(chord(Modifiers::NONE, Key::Named(Named::F12))),
    );
    let config = Config {
        keys,
        ..Config::default()
    };
    assert_eq!(Config::decode(&config.encode()), Some(config));
}

#[test]
fn encoded_language_decodes_to_the_same_language() {
    let config = Config {
        language: Language::Japanese,
        ..sample()
    };
    assert_eq!(Config::decode(&config.encode()), Some(config));
}

#[test]
fn encoded_control_setting_decodes_to_the_same_config() {
    let config = Config {
        control: true,
        ..sample()
    };
    assert_eq!(Config::decode(&config.encode()), Some(config));
}

#[test]
fn encoded_clipboard_read_setting_decodes_to_the_same_config() {
    let config = Config {
        clipboard_read: true,
        ..sample()
    };
    assert_eq!(Config::decode(&config.encode()), Some(config));
}

#[test]
fn encoded_paste_confirm_setting_decodes_to_the_same_config() {
    let config = Config {
        paste: Paste { confirm: false },
        ..sample()
    };
    assert_eq!(Config::decode(&config.encode()), Some(config));
}

#[test]
fn encoded_option_as_meta_decodes_to_the_same_config() {
    for meta in Meta::ALL {
        let config = Config {
            option_as_meta: meta,
            ..sample()
        };
        assert_eq!(Config::decode(&config.encode()), Some(config));
    }
}

#[test]
fn encoded_fallback_fonts_at_the_limits_decode_to_the_same_config() {
    let config = Config {
        font_fallback: longest_names(),
        ..sample()
    };
    assert_eq!(Config::decode(&config.encode()), Some(config));
}

#[test]
fn palette_takes_the_configured_colors() {
    let config = Config {
        foreground: Rgb::new(1, 1, 1),
        background: Rgb::new(2, 2, 2),
        cursor: Rgb::new(3, 3, 3),
        ansi: std::array::from_fn(|index| Rgb::new(index as u8, 0, 0)),
        ..Config::default()
    };
    let palette = config.palette();
    assert_eq!(
        (palette.foreground, palette.background, palette.cursor),
        (Rgb::new(1, 1, 1), Rgb::new(2, 2, 2), Rgb::new(3, 3, 3))
    );
    for index in 0..16 {
        assert_eq!(palette.indexed(index), Rgb::new(index, 0, 0));
    }
    assert_eq!(palette.indexed(16), Palette::default().indexed(16));
}

#[test]
fn locations_fall_back_to_the_home_directory() {
    assert_eq!(
        Locations::resolve(Some("/home/u".into()), None, None),
        Some(Locations {
            file: "/home/u/.config/dartel/dartel.toml".into(),
            state: "/home/u/.local/state/dartel/settings.bin".into(),
        })
    );
}

#[test]
fn locations_follow_absolute_xdg_directories() {
    assert_eq!(
        Locations::resolve(
            Some("/home/u".into()),
            Some("/etc/xdg".into()),
            Some("/var/state".into())
        ),
        Some(Locations {
            file: "/etc/xdg/dartel/dartel.toml".into(),
            state: "/var/state/dartel/settings.bin".into(),
        })
    );
}

#[test]
fn locations_ignore_relative_xdg_directories() {
    assert_eq!(
        Locations::resolve(
            Some("/home/u".into()),
            Some("config".into()),
            Some(String::new().into())
        ),
        Locations::resolve(Some("/home/u".into()), None, None)
    );
}

#[test]
fn locations_resolve_without_a_home_when_both_xdg_directories_are_set() {
    assert_eq!(
        Locations::resolve(None, Some("/c".into()), Some("/s".into())),
        Some(Locations {
            file: "/c/dartel/dartel.toml".into(),
            state: "/s/dartel/settings.bin".into(),
        })
    );
}

#[test]
fn locations_are_unknown_without_a_home() {
    assert_eq!(Locations::resolve(None, None, None), None);
    assert_eq!(
        Locations::resolve(Some(String::new().into()), None, None),
        None
    );
    assert_eq!(Locations::resolve(None, Some("/c".into()), None), None);
    assert_eq!(Locations::resolve(None, None, Some("/s".into())), None);
}

#[test]
fn locations_from_the_environment_match_the_resolved_ones() {
    assert_eq!(
        Locations::from_env(),
        Locations::resolve(
            env::var_os("HOME"),
            env::var_os("XDG_CONFIG_HOME"),
            env::var_os("XDG_STATE_HOME")
        )
    );
}

#[test]
fn expand_replaces_a_lone_tilde_with_the_home_directory() {
    assert_eq!(
        expand("~", Some(Path::new("/home/u"))),
        PathBuf::from("/home/u")
    );
}

#[test]
fn expand_replaces_a_leading_tilde_directory() {
    assert_eq!(
        expand("~/x/dartel.toml", Some(Path::new("/home/u"))),
        PathBuf::from("/home/u/x/dartel.toml")
    );
}

#[test]
fn expand_keeps_other_paths() {
    for path in ["~user/x", "/etc/dartel.toml", "relative/~/x", ""] {
        assert_eq!(
            expand(path, Some(Path::new("/home/u"))),
            PathBuf::from(path)
        );
    }
}

#[test]
fn expand_keeps_a_tilde_without_a_home_directory() {
    assert_eq!(expand("~/x", None), PathBuf::from("~/x"));
}

#[test]
fn active_config_is_the_default_without_a_state() {
    let directory = scratch("active-missing");
    assert_eq!(active(&directory.join("settings.bin")), Config::default());
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn active_config_is_the_default_for_an_unreadable_state() {
    let directory = scratch("active-corrupt");
    fs::write(directory.join("settings.bin"), b"not a state").unwrap();
    assert_eq!(active(&directory.join("settings.bin")), Config::default());
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn save_writes_the_toml_and_creates_the_directories() {
    let directory = scratch("save");
    let file = directory.join("nested/dartel.toml");
    save(&sample(), &file).unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), DOCUMENT);
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn save_fails_when_the_parent_is_a_file() {
    let directory = scratch("save-blocked");
    fs::write(directory.join("blocker"), b"").unwrap();
    assert!(save(&sample(), &directory.join("blocker/dartel.toml")).is_err());
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn load_returns_the_config_and_keeps_it_as_the_active_one() {
    let directory = scratch("load");
    let (file, state) = (
        directory.join("dartel.toml"),
        directory.join("state/settings.bin"),
    );
    fs::write(&file, "[font]\nfamily = \"Test Mono\"\nsize = 20").unwrap();
    let expected = Config {
        font_family: "Test Mono".to_owned(),
        font_size: 20.0,
        ..Config::default()
    };
    assert_eq!(
        load(&file, &state).unwrap(),
        Parsed {
            config: expected.clone(),
            warnings: Vec::new()
        }
    );
    assert_eq!(active(&state), expected);
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn load_returns_the_warnings_and_keeps_the_config() {
    let directory = scratch("load-warned");
    let (file, state) = (
        directory.join("dartel.toml"),
        directory.join("settings.bin"),
    );
    fs::write(&file, "[colors]\ncursor = \"#01020380\"").unwrap();
    let parsed = load(&file, &state).unwrap();
    assert_eq!(parsed.warnings, [alpha(2, "colors.cursor")]);
    assert_eq!(active(&state), parsed.config);
    assert_eq!(parsed.config.cursor, Rgb::new(1, 2, 3));
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn load_fails_for_a_missing_file() {
    let directory = scratch("load-missing");
    let outcome = load(
        &directory.join("dartel.toml"),
        &directory.join("settings.bin"),
    );
    assert!(matches!(outcome, Err(Error::Io(error)) if error.kind() == io::ErrorKind::NotFound));
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn load_fails_for_an_invalid_file_and_keeps_the_state() {
    let directory = scratch("load-invalid");
    let (file, state) = (
        directory.join("dartel.toml"),
        directory.join("settings.bin"),
    );
    fs::write(&file, "font.size = 1").unwrap();
    assert!(matches!(
        load(&file, &state),
        Err(Error::Toml(errors)) if matches!(errors[..], [toml::Error { line: 1, .. }])
    ));
    assert!(!state.exists());
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn load_fails_with_every_error_of_the_file() {
    let directory = scratch("load-errors");
    let (file, state) = (
        directory.join("dartel.toml"),
        directory.join("settings.bin"),
    );
    fs::write(&file, "font.size = 1\nwindow.lines = 0").unwrap();
    assert!(matches!(
        load(&file, &state),
        Err(Error::Toml(errors))
            if matches!(errors[..], [toml::Error { line: 1, .. }, toml::Error { line: 2, .. }])
    ));
    assert!(!state.exists());
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn load_fails_when_the_state_cannot_be_written() {
    let directory = scratch("load-blocked");
    let file = directory.join("dartel.toml");
    fs::write(&file, "").unwrap();
    assert!(matches!(
        load(&file, &file.join("settings.bin")),
        Err(Error::Io(_))
    ));
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn keep_writes_the_config_as_the_active_one() {
    let directory = scratch("keep");
    let state = directory.join("state/settings.bin");
    keep(&changed("font.size", "20"), &state).unwrap();
    assert_eq!(active(&state), changed("font.size", "20"));
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn keep_fails_when_the_parent_is_a_file() {
    let directory = scratch("keep-blocked");
    fs::write(directory.join("blocker"), b"").unwrap();
    assert!(keep(&sample(), &directory.join("blocker/settings.bin")).is_err());
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn settings_list_every_key_of_the_toml_in_its_order() {
    let shades = [
        "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
    ];
    let expected: Vec<String> = [
        "interface.language",
        "control.enabled",
        "control.scope",
        "clipboard.read",
        "paste.confirm",
        "font.family",
        "font.fallback",
        "font.size",
        "font.cell-height",
        "font.cell-width",
        "font.ligatures",
        "font.features",
        "font.ambiguous-wide",
        "window.columns",
        "window.lines",
        "window.padding",
        "scrollback.lines",
        "keyboard.option-as-meta",
        "cursor.shape",
        "cursor.blink",
        "shell.program",
        "shell.arguments",
        "shell.directory",
        "shell.hold",
        "mouse.hide-while-typing",
        "remote.port",
        "remote.bind",
        "remote.hosts",
        "colors.foreground",
        "colors.background",
        "colors.cursor",
    ]
    .into_iter()
    .map(str::to_owned)
    .chain(shades.map(|shade| format!("colors.normal.{shade}")))
    .chain(shades.map(|shade| format!("colors.bright.{shade}")))
    .chain(["colors.selection.background", "colors.selection.foreground"].map(str::to_owned))
    .chain(Action::ALL.map(|action| format!("keys.{}", action.name())))
    .collect();
    assert_eq!(
        sample()
            .settings()
            .into_iter()
            .map(|setting| setting.key)
            .collect::<Vec<_>>(),
        expected
    );
}

#[test]
fn settings_show_text_without_quotes() {
    assert_eq!(value(&sample(), "font.family"), "Test Mono");
}

#[test]
fn settings_show_whole_numbers_without_a_fraction() {
    let config = sample();
    assert_eq!(value(&config, "font.size"), "13");
    assert_eq!(value(&config, "window.padding"), "8");
    assert_eq!(value(&config, "window.columns"), "120");
}

#[test]
fn settings_show_a_fraction_of_a_number() {
    assert_eq!(value(&changed("font.size", "13.5"), "font.size"), "13.5");
}

#[test]
fn settings_show_the_fallback_fonts_joined_by_commas() {
    let config = Config {
        font_fallback: vec!["IPAGothic".to_owned(), "Noto Color Emoji".to_owned()],
        ..sample()
    };
    assert_eq!(
        value(&config, "font.fallback"),
        "IPAGothic, Noto Color Emoji"
    );
}

#[test]
fn settings_show_no_fallback_fonts_as_an_empty_value() {
    assert_eq!(value(&sample(), "font.fallback"), "");
}

#[test]
fn settings_show_a_color_as_its_hex_code() {
    assert_eq!(value(&sample(), "colors.bright.white"), "#E5EFF5");
}

#[test]
fn settings_show_a_shortcut_as_it_is_written() {
    assert_eq!(value(&sample(), "keys.copy"), "ctrl+shift+c");
}

#[test]
fn settings_show_an_action_without_a_shortcut_as_an_empty_value() {
    let mut config = sample();
    config.keys.set(Action::Copy, None);
    assert_eq!(value(&config, "keys.copy"), "");
}

#[test]
fn with_changes_one_setting_and_keeps_the_others() {
    assert_eq!(
        changed("window.columns", "132"),
        Config {
            columns: 132,
            ..sample()
        }
    );
}

#[test]
fn with_reads_text_without_quotes() {
    assert_eq!(changed("font.family", "Fira Code").font_family, "Fira Code");
}

#[test]
fn with_keeps_quotes_and_backslashes_in_text() {
    assert_eq!(
        changed("font.family", "A \"B\" \\C").font_family,
        "A \"B\" \\C"
    );
}

#[test]
fn with_reads_a_whole_number() {
    assert_eq!(changed("font.size", "15").font_size, 15.0);
}

#[test]
fn with_reads_a_fraction_of_a_number() {
    assert_eq!(changed("window.padding", "2.5").padding, 2.5);
}

#[test]
fn with_reads_fallback_fonts_separated_by_commas() {
    assert_eq!(
        changed("font.fallback", "IPAGothic, Noto Color Emoji").font_fallback,
        ["IPAGothic", "Noto Color Emoji"]
    );
}

#[test]
fn with_skips_empty_names_between_commas() {
    assert_eq!(
        changed("font.fallback", " IPAGothic, ,Unifont ,").font_fallback,
        ["IPAGothic", "Unifont"]
    );
}

#[test]
fn with_reads_an_empty_value_as_no_fallback_fonts() {
    let config = Config {
        font_fallback: vec!["IPAGothic".to_owned()],
        ..sample()
    };
    assert_eq!(
        config
            .with("font.fallback", "")
            .unwrap()
            .config
            .font_fallback,
        Vec::<String>::new()
    );
}

#[test]
fn with_reads_a_color() {
    assert_eq!(
        changed("colors.normal.red", "#112233").ansi[1],
        Rgb::new(0x11, 0x22, 0x33)
    );
}

#[test]
fn with_reads_a_hold() {
    assert_eq!(changed("shell.hold", "always").hold, Hold::Always);
}

#[test]
fn with_rejects_an_unknown_hold() {
    assert_eq!(
        refused("shell.hold", "sometimes"),
        "`shell.hold` must be \"never\", \"non-zero\", or \"always\""
    );
}

#[test]
fn settings_show_the_hold_without_quotes() {
    assert_eq!(value(&sample(), "shell.hold"), "non-zero");
}

#[test]
fn with_reads_a_selection_foreground() {
    assert_eq!(
        changed("colors.selection.foreground", "#112233").selection_foreground,
        Some(Rgb::new(0x11, 0x22, 0x33))
    );
}

#[test]
fn with_reads_an_empty_value_as_the_color_of_the_text() {
    let config = Config {
        selection_foreground: Some(Rgb::new(1, 2, 3)),
        ..sample()
    };
    assert_eq!(
        config
            .with("colors.selection.foreground", "")
            .map(|parsed| parsed.config.selection_foreground),
        Ok(None)
    );
}

#[test]
fn with_rejects_a_malformed_selection_background() {
    assert_eq!(
        refused("colors.selection.background", ""),
        "`colors.selection.background` must be a color such as \"#212733\""
    );
}

#[test]
fn settings_show_a_selection_that_keeps_the_color_of_the_text_as_an_empty_value() {
    assert_eq!(value(&sample(), "colors.selection.foreground"), "");
}

#[test]
fn with_reads_a_shortcut() {
    assert_eq!(
        changed("keys.search", "alt+f").keys.get(Action::Search),
        Some(chord(Modifiers::ALT, Key::Character('f')))
    );
}

#[test]
fn with_reads_an_empty_value_as_no_shortcut() {
    assert_eq!(changed("keys.search", "").keys.get(Action::Search), None);
}

#[test]
fn with_rejects_a_number_outside_the_range() {
    assert_eq!(
        refused("font.size", "200"),
        "`font.size` must be a number from 4 to 96"
    );
}

#[test]
fn with_rejects_text_for_a_number() {
    assert_eq!(
        refused("font.size", "large"),
        "`font.size` must be a number from 4 to 96"
    );
}

#[test]
fn with_rejects_an_empty_value_for_a_number() {
    assert_eq!(
        refused("scrollback.lines", ""),
        "`scrollback.lines` must be an integer from 0 to 1000000"
    );
}

#[test]
fn with_rejects_a_fraction_for_an_integer() {
    assert_eq!(
        refused("window.lines", "24.5"),
        "`window.lines` must be an integer from 1 to 1000"
    );
}

#[test]
fn with_rejects_a_malformed_color() {
    assert_eq!(
        refused("colors.cursor", "112233"),
        "`colors.cursor` must be a color such as \"#212733\""
    );
}

#[test]
fn with_rejects_a_shortcut_that_another_action_uses() {
    assert_eq!(
        refused("keys.copy", "ctrl+shift+v"),
        "`keys.copy` must be a shortcut that `keys.paste` does not use"
    );
}

#[test]
fn with_rejects_an_unknown_key() {
    assert_eq!(
        refused("font.variant", "bold"),
        "unknown key `font.variant`"
    );
}

#[test]
fn with_rejects_a_section_as_a_key() {
    assert_eq!(refused("font", "Test Mono"), "unknown key `font`");
}

#[test]
fn with_suggests_the_closest_key() {
    assert_eq!(
        refused("font.szie", "13"),
        "unknown key `font.szie`, did you mean `font.size`?"
    );
}

#[test]
fn with_rejects_a_shortcut_without_a_modifier() {
    assert_eq!(
        refused("keys.search", "f"),
        "`keys.search` must be a shortcut with cmd, ctrl, or alt, because `f` would take a key from typing"
    );
}

#[test]
fn with_gives_no_warning_for_an_opaque_color() {
    assert_eq!(
        sample().with("colors.cursor", "#010203").unwrap().warnings,
        []
    );
}

#[test]
fn with_gives_no_warning_for_an_opaque_alpha_channel() {
    assert_eq!(
        sample()
            .with("colors.cursor", "#010203Ff")
            .unwrap()
            .warnings,
        []
    );
}

#[test]
fn error_display_shows_the_cause() {
    assert_eq!(
        Error::from(vec![toml::Error {
            line: 2,
            message: "expected a value".to_owned()
        }])
        .to_string(),
        "line 2: expected a value"
    );
    assert_eq!(
        Error::from(vec![
            toml::Error {
                line: 1,
                message: "unknown key `theme`".to_owned()
            },
            toml::Error {
                line: 3,
                message: "`font.size` must be a number from 4 to 96".to_owned()
            },
        ])
        .to_string(),
        "line 1: unknown key `theme`; line 3: `font.size` must be a number from 4 to 96"
    );
    assert_eq!(
        Error::from(io::Error::other("disk is full")).to_string(),
        "disk is full"
    );
}

#[test]
fn default_config_has_no_changes() {
    assert_eq!(Config::default().changes, []);
}

#[test]
fn from_toml_gives_no_changes() {
    assert_eq!(parse("[font]\nsize = 14").unwrap().changes, []);
}

#[test]
fn tracked_records_a_changed_key_with_its_value_before_the_change() {
    assert_eq!(
        edit(&sample(), "font.size", "14").changes,
        [change("font.size", "13")]
    );
}

#[test]
fn tracked_records_nothing_for_an_unchanged_config() {
    assert_eq!(sample().tracked(&sample()).changes, []);
}

#[test]
fn tracked_keeps_the_first_value_of_a_key_changed_twice() {
    let once = edit(&sample(), "font.size", "14");
    assert_eq!(
        edit(&once, "font.size", "15").changes,
        [change("font.size", "13")]
    );
}

#[test]
fn tracked_forgets_a_key_changed_back_to_its_first_value() {
    let once = edit(&sample(), "font.size", "14");
    assert_eq!(edit(&once, "font.size", "13").changes, []);
}

#[test]
fn tracked_adds_a_second_key_after_the_first() {
    let once = edit(&sample(), "font.size", "14");
    assert_eq!(
        edit(&once, "window.columns", "100").changes,
        [change("font.size", "13"), change("window.columns", "120")]
    );
}

#[test]
fn tracked_starts_from_the_changes_of_the_previous_config() {
    let previous = Config {
        changes: vec![change("window.columns", "100")],
        ..sample()
    };
    let draft = sample().with("font.size", "14").unwrap().config;
    assert_eq!(
        draft.tracked(&previous).changes,
        [change("window.columns", "100"), change("font.size", "13")]
    );
}

#[test]
fn tracked_records_a_shortcut_by_its_key() {
    assert_eq!(
        edit(&sample(), "keys.paste", "").changes,
        [change("keys.paste", "ctrl+shift+v")]
    );
}

#[test]
fn dropped_is_empty_without_changes() {
    let current = Config {
        columns: 100,
        ..sample()
    };
    assert_eq!(current.dropped(&parse("").unwrap()), []);
}

#[test]
fn dropped_lists_a_changed_key_that_the_load_sets_to_another_value() {
    let current = edit(&sample(), "font.size", "14");
    assert_eq!(
        current.dropped(&parse("[font]\nsize = 12").unwrap()),
        [Dropped {
            key: "font.size".to_owned(),
            current: "14".to_owned(),
            loaded: "12".to_owned()
        }]
    );
}

#[test]
fn dropped_skips_a_changed_key_that_the_load_sets_to_the_same_value() {
    let current = edit(&sample(), "font.size", "14");
    assert_eq!(current.dropped(&parse("[font]\nsize = 14").unwrap()), []);
}

#[test]
fn dropped_skips_a_changed_key_that_the_file_leaves_at_the_same_value() {
    let loaded = Config {
        columns: 100,
        ..sample()
    };
    let current = edit(&loaded, "window.columns", "120");
    assert_eq!(current.dropped(&parse("").unwrap()), []);
}

#[test]
fn dropped_lists_a_changed_key_that_the_file_leaves_at_another_value() {
    let current = edit(&sample(), "window.columns", "100");
    assert_eq!(
        current.dropped(&parse("").unwrap()),
        [Dropped {
            key: "window.columns".to_owned(),
            current: "100".to_owned(),
            loaded: "120".to_owned()
        }]
    );
}

#[test]
fn dropped_skips_a_key_that_the_window_did_not_change() {
    let current = edit(
        &Config {
            columns: 100,
            ..sample()
        },
        "font.size",
        "14",
    );
    assert_eq!(current.dropped(&parse("[font]\nsize = 14").unwrap()), []);
}

#[test]
fn dropped_lists_the_keys_in_the_order_of_the_settings() {
    let current = edit(&edit(&sample(), "window.columns", "100"), "font.size", "14");
    let keys: Vec<String> = current
        .dropped(&parse("").unwrap())
        .into_iter()
        .map(|dropped| dropped.key)
        .collect();
    assert_eq!(keys, ["font.size", "window.columns"]);
}

#[test]
fn dropped_writes_text_as_a_toml_string() {
    let current = edit(&sample(), "font.family", "Window Mono");
    assert_eq!(
        current.dropped(&parse("[font]\nfamily = \"Loaded Mono\"").unwrap()),
        [Dropped {
            key: "font.family".to_owned(),
            current: "\"Window Mono\"".to_owned(),
            loaded: "\"Loaded Mono\"".to_owned()
        }]
    );
}

#[test]
fn dropped_writes_fallback_fonts_as_a_toml_array() {
    let current = edit(&sample(), "font.fallback", "IPAGothic, Noto Emoji");
    assert_eq!(
        current.dropped(&parse("").unwrap()),
        [Dropped {
            key: "font.fallback".to_owned(),
            current: "[\"IPAGothic\", \"Noto Emoji\"]".to_owned(),
            loaded: "[]".to_owned()
        }]
    );
}

#[test]
fn dropped_display_names_the_key_and_both_values() {
    assert_eq!(
        Dropped {
            key: "font.size".to_owned(),
            current: "14".to_owned(),
            loaded: "12".to_owned()
        }
        .to_string(),
        "the load replaces `font.size` = 14, changed in the settings window, with 12"
    );
}

#[test]
fn read_returns_the_settings_of_the_file_and_keeps_nothing() {
    let directory = scratch("read");
    let file = directory.join("dartel.toml");
    fs::write(&file, "[window]\ncolumns = 100").unwrap();
    assert_eq!(dartel_config::read(&file).unwrap().config.columns, 100);
    assert_eq!(fs::read_dir(&directory).unwrap().count(), 1);
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn load_clears_the_changes_of_the_state_file() {
    let directory = scratch("load-changes");
    let (file, state) = (
        directory.join("dartel.toml"),
        directory.join("settings.bin"),
    );
    keep(&edit(&sample(), "font.size", "14"), &state).unwrap();
    fs::write(&file, "[font]\nsize = 12").unwrap();
    load(&file, &state).unwrap();
    assert_eq!(active(&state).changes, []);
    fs::remove_dir_all(directory).unwrap();
}
