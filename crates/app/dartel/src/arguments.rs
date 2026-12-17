use dartel_control::remote;
use dartel_remote::serve;
use hc_internal::args::{
    Action, Choice, Command, HYPHEN, Kind, REQUIRED, Spec, choice, flag, positional,
};

const HELP: Spec = flag("help", "help").act(Action::Help);

const SHELLS: &[Choice] = &[choice("zsh", &[]), choice("bash", &[]), choice("fish", &[])];

static PLAIN: &[Spec] = &[HELP];

static FILED: &[Spec] = &[HELP, positional("FILE", 1).kind(Kind::Path)];

static SHELLED: &[Spec] = &[
    HELP,
    positional("SHELL", 1)
        .bits(REQUIRED)
        .kind(Kind::Choice(SHELLS)),
];

static IMAGES: &[Spec] = &[
    HELP,
    positional("FILE", 1)
        .append()
        .bits(REQUIRED)
        .kind(Kind::Path),
];

static KEYED: &[Spec] = &[flag("kitty", "kitty"), HELP];

static TOP: &[Spec] = &[HELP, flag("version", "version").act(Action::Version)];

static SAVE: Command = Command::new("save", "Write the settings in use to a TOML file", FILED);

static LOAD: Command = Command::new("load", "Keep the settings of a TOML file", FILED);

static CONFIG: Command = Command::new(
    "config",
    "Save the settings in use to a TOML file, or load one",
    PLAIN,
)
.subcommands(&[&SAVE, &LOAD])
.bits(REQUIRED);

static SHELL: Command = Command::new(
    "shell",
    "Print the shell integration script for zsh, bash, or fish",
    SHELLED,
);

static ICAT: Command = Command::new("icat", "Show image files in the terminal", IMAGES);

static SHOW_KEY: Command = Command::new(
    "show-key",
    "Print the bytes that the terminal sends for each key",
    KEYED,
);

static COPY: Command = Command::new("copy", "Put standard input on the clipboard", PLAIN);

static PASTE: Command = Command::new("paste", "Print the clipboard", PLAIN);

static CLIPBOARD: Command = Command::new(
    "clipboard",
    "Put standard input on the clipboard, or print the clipboard",
    PLAIN,
)
.subcommands(&[&COPY, &PASTE])
.bits(REQUIRED);

static FIND: Command =
    Command::new("find", "List the files whose names match a pattern", &[]).bits(HYPHEN);

static KEY: Command = Command::new(
    "key",
    "Print the public key of this machine for the remote mode",
    PLAIN,
);

pub static DARTEL: Command = Command::new(
    "dartel",
    "Open the terminal window, or do one job in the terminal that runs it",
    TOP,
)
.subcommands(&[
    &CONFIG,
    &SHELL,
    &ICAT,
    &SHOW_KEY,
    &dartel_record::RECORD,
    &dartel_record::REPLAY,
    &CLIPBOARD,
    &dartel_grep::COMMAND,
    &dartel_mux::COMMAND,
    &FIND,
    &KEY,
    &serve::COMMAND,
    &remote::LIST,
    &remote::READ,
    &remote::SEND,
    &remote::OPEN,
    &remote::WAIT,
    &remote::FOCUS,
    &remote::CLOSE,
    &remote::TITLE,
    &remote::CONNECT,
]);

pub fn status(word: Option<&str>) -> u8 {
    match word {
        Some("record" | "replay") => 1,
        Some(word) if remote::COMMANDS.iter().any(|command| command.name == word) => 1,
        _ => 2,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usage_errors_of_record_replay_and_the_control_commands_exit_with_1() {
        for word in ["record", "replay", "list", "read", "connect"] {
            assert_eq!(status(Some(word)), 1, "{word}");
        }
    }

    #[test]
    fn other_usage_errors_exit_with_2() {
        for word in [
            None,
            Some("grep"),
            Some("mux"),
            Some("serve"),
            Some("nothing"),
        ] {
            assert_eq!(status(word), 2, "{word:?}");
        }
    }
}
