const DARTEL: &str = r#"Usage: dartel [COMMAND [ARGUMENTS...]]

Without a command, open the terminal window. With a command, do one job in the
terminal that runs it, or drive the tabs of a running Dartel. Run
dartel COMMAND --help for the arguments of one command.

A shell that Dartel starts has DARTEL_BIN set to this executable. Dartel puts
no dartel command on PATH, so run the commands as "$DARTEL_BIN" COMMAND there.

Commands:
  config      Save the settings in use to a TOML file, or load one
  shell       Print the shell integration script for zsh, bash, or fish
  icat        Show image files in the terminal
  show-key    Print the bytes that the terminal sends for each key
  record      Save what a shell prints to a file
  replay      Play a recording in the terminal
  clipboard   Put standard input on the clipboard, or print the clipboard
  grep        Search files for lines that match a pattern
  mux         Run shells in sessions with windows and panes, shown in any terminal
  find        List the files whose names match a pattern
  key         Print the public key of this machine for the remote mode
  serve       Host shells of this machine for the remote mode

Commands for a running Dartel, while its control socket is open:
  list        Print the tabs of every window
  stats       Print what Dartel and the programs in its tabs cost, every second
  read        Print the text of a tab
  history     Print the commands that ran in a tab
  screenshot  Save a tab to a PNG file
  send        Type text into a tab
  open        Open a tab
  split       Split a tab into panes
  run         Run a command in a tab and print its output
  wait        Wait for the end of a command, a text, a pause, or a password prompt
  focus       Bring a tab to the front
  close       Close a tab
  title       Set the title of a tab
  connect     Open a tab on a shell of another machine

Options:
  --help      Print this help
  --version   Print the version
"#;

const VERSION: &str = concat!("dartel ", env!("CARGO_PKG_VERSION"), "\n");

const CONFIG: &str = r#"Usage: dartel config save [FILE]
       dartel config load [FILE]

save writes the settings in use to the TOML file FILE, with every key, and
prints its path. load reads the TOML file FILE and keeps its settings, every
running Dartel applies them to all of its windows at once, and every later
start of Dartel uses the kept settings without reading FILE again.

A file may leave out any key, and a missing key keeps its default. An unknown
key, a wrong type, a value outside its range, an empty font family, a font
named twice in font.fallback, a feature named twice in font.features, a host
name used twice or an address that dartel connect refuses in remote.hosts, two
actions with the same shortcut, or a shortcut that would take a key from typing
stops the load, and the kept settings stay as they were. Every such error of the
file is printed with its line number, and a name close to a known one comes with
the closest name. A TOML syntax error is printed alone.

Warnings never stop the load. load prints one line after "warning:" for a
color with an alpha channel other than FF, which is ignored, for
colors.foreground below a contrast ratio of 4.5:1 or colors.cursor below 3:1
on colors.background, the thresholds of WCAG 2.2 success criteria 1.4.3 and
1.4.11, for a font that is not installed, with the closest installed family,
and for a feature in font.features that the font does not have. load scans
the installed fonts for the last two checks.

Dartel keeps a record of the keys that the settings window changed since the
last load or save, and both commands clear it. load also prints a warning for
each such key that the load gives another value, with the value in use and the
value after the load, and loads the file all the same. When save cannot keep
the cleared record, it prints a warning, keeps the file it wrote and the
record, and exits with success.

FILE defaults to $XDG_CONFIG_HOME/dartel/dartel.toml, or
~/.config/dartel/dartel.toml when the variable is unset. The kept settings live
in $XDG_STATE_HOME/dartel/settings.bin, or ~/.local/state/dartel/settings.bin.

Options:
  --help  Print this help

Exit status:
  0  The settings were saved or loaded, with or without warnings
  1  The file cannot be read or written, the load was refused, or the home
     directory is unknown, with one line on standard error for each error
"#;

const SHELL: &str = r#"Usage: dartel shell zsh | bash | fish

Print the shell integration script for zsh, bash, or fish. The script makes
the shell mark each prompt and command with OSC 133 and report its working
directory with OSC 7, which the prompt shortcuts, Copy Output, Filter Output,
Run Command Again, new tabs and panes, dartel run, dartel wait, dartel history,
and the output and command options of dartel read rely on.

A shell that Dartel starts has DARTEL_BIN set, so this line in the startup file
of the shell loads the script only inside Dartel:

  zsh, in ~/.zshrc
    [[ -n $DARTEL_BIN ]] && eval "$("$DARTEL_BIN" shell zsh)"
  bash, in ~/.bash_profile
    [ -n "$DARTEL_BIN" ] && eval "$("$DARTEL_BIN" shell bash)"
  fish, in ~/.config/fish/config.fish
    test -n "$DARTEL_BIN"; and "$DARTEL_BIN" shell fish | source

The script also completes the subcommands of dartel, their options, and the
ids of the open tabs, for a command named dartel and for "$DARTEL_BIN". In
zsh, the line has to come after compinit.

The bash script needs bash 4.4 or later to mark commands, and it leaves out the
command line, so Run Command Again does nothing in bash, and dartel history
shows the text that the screen has after the prompt.

Options:
  --help  Print this help

Exit status:
  0  The script was printed
"#;

const ICAT: &str = r"Usage: dartel icat FILE...

Show PNG, GIF, JPEG, and WebP files one below the other in the terminal that
runs the command, with the kitty graphics protocol. The command reads no reply,
so it works in any terminal that reads image data in the escape code, and a
terminal without the protocol shows nothing. No running Dartel is needed.

In a tab of Dartel, a large image goes through a temporary file in /tmp, which
Dartel deletes after reading it. Over ssh, in dartel mux, in dartel record, and
where Dartel cannot open the file, the image stays in the escape code.

An image starts in the first column, and one wider than the window is scaled
to the width of the window. A PNG of at most 4096 pixels on each side is sent
as it is, and every other image is decoded and sent as RGBA pixels. An image
larger than 16384 pixels on a side is refused. A GIF or a WebP with several
frames plays as an animation.

Options:
  --help  Print this help

Exit status:
  0  Every file was shown
  1  A file cannot be read or decoded, with its name and the error on standard
     error. The files before it were shown.
";

const SHOW_KEY: &str = r"Usage: dartel show-key [--kitty]

Print the bytes that the terminal sends for each key press, one line for each
read. A byte from ! to ~ is shown as it is, except the backslash, which is
shown as \\. Every other byte, the space included, is shown as \x and two
hexadecimal digits. Ctrl+C or Ctrl+D pressed alone ends the command, and the
terminal gets back its settings. No running Dartel is needed.

Options:
  --kitty  Push the kitty keyboard flag 8 while the command runs, so each line
           shows the CSI u form of the key
  --help   Print this help

Exit status:
  0  Ctrl+C or Ctrl+D ended the command
  1  Standard input is not a terminal, with one line on standard error
";

const CLIPBOARD: &str = r"Usage: dartel clipboard copy
       dartel clipboard paste

copy reads standard input to its end and puts it on the clipboard. paste writes
the clipboard to standard output as it is, without a newline after it. Both
talk to the controlling terminal through OSC 52, so they work in a pipe and in
any terminal that speaks OSC 52, and over ssh they reach the clipboard of the
machine that the terminal runs on. No running Dartel is needed.

copy refuses input that is not UTF-8 or that is longer than 12582906 bytes.
paste needs a terminal that lets programs read the clipboard, which in Dartel
is the setting clipboard.read, off by default, and it stops when nothing
arrives for two seconds.

Examples:
  dartel clipboard copy < notes.txt
  dartel clipboard paste | wc -l

Options:
  --help  Print this help

Exit status:
  0  The clipboard was copied or pasted
  1  The input was refused, the terminal cannot be opened, did not answer, or
     answered with damaged data, with one line on standard error
";

const KEY: &str = r"Usage: dartel key

Print the public key of this machine on one line, in the form that a line of
authorized-keys.txt starts with, so the line can be given to dartel serve allow
on the host as it is. The secret key is never printed. No running Dartel is
needed.

The key pair lives in identity.key, next to the kept settings in
$XDG_STATE_HOME/dartel, or ~/.local/state/dartel when the variable is unset.
When the file is missing, the command makes a new key pair and writes it there,
readable only by its owner, and prints the same key on every later run.

Options:
  --help  Print this help

Exit status:
  0  The key was printed
  1  The file cannot be read, parsed, or written, or the home directory is
     unknown, with one line on standard error
";

const SERVE: &str = r"Usage: dartel serve [--foreground]
       dartel serve stop | install
       dartel serve allow KEY [NAME]

Host shells of this machine for the remote mode, so that a guest Dartel opens
tabs on them with dartel connect. No running Dartel is needed.

dartel serve starts the host in the background, prints the address and port
it listens on, and returns. The host listens on remote.bind and remote.port of
the settings, 0.0.0.0 and 7422 by default, keeps running after the terminal or
the window that started it is closed, and stops only with dartel serve stop
or a reboot. When a host already runs for this user, it says so and starts no
second one.

  --foreground       Run the host in this process until it is stopped
  stop               Stop the running host and every shell it started
  allow KEY [NAME]   Let in the guest whose public key is KEY, the line that
                     dartel key prints on the guest, with NAME as a comment.
                     A running host reads the keys again for every
                     connection, so no restart is needed
  install            Start the host at every login, with a LaunchAgent on
                     macOS and a systemd user unit on Linux

The keys live in authorized-keys.txt, and the socket that stop talks to in
serve.sock, next to the kept settings in $XDG_STATE_HOME/dartel, or
~/.local/state/dartel when the variable is unset.

Options:
  --help  Print this help

Exit status:
  0  The host started or already runs, stopped or was not running, the key was
     added, or the host was installed
  1  The host cannot start, such as for a port in use, the key is not a public
     key or is already authorized, a file cannot be read or written, or the
     home directory is unknown, with one line on standard error
  2  The arguments are wrong, with the usage on standard error
";

pub fn text(words: &[&str]) -> Option<&'static str> {
    match words {
        ["--help", ..] => Some(DARTEL),
        ["--version", ..] => Some(VERSION),
        ["record", "--help", ..] => Some(dartel_record::RECORD_HELP),
        ["mux", rest @ ..] => dartel_mux::help(rest),
        [command, rest @ ..] if rest.contains(&"--help") => match *command {
            "config" => Some(CONFIG),
            "shell" => Some(SHELL),
            "icat" => Some(ICAT),
            "show-key" => Some(SHOW_KEY),
            "clipboard" => Some(CLIPBOARD),
            "key" => Some(KEY),
            "serve" => Some(SERVE),
            _ => None,
        },
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_alone_or_first_prints_the_overview() {
        assert_eq!(text(&["--help"]), Some(DARTEL));
        assert_eq!(text(&["--help", "list"]), Some(DARTEL));
    }

    #[test]
    fn version_alone_or_first_prints_the_version() {
        assert_eq!(text(&["--version"]), Some(VERSION));
        assert_eq!(text(&["--version", "list"]), Some(VERSION));
        assert_eq!(text(&["--version", "--help"]), Some(VERSION));
    }

    #[test]
    fn help_before_version_prints_the_overview() {
        assert_eq!(text(&["--help", "--version"]), Some(DARTEL));
    }

    #[test]
    fn version_after_a_command_is_not_the_version_option() {
        for words in [
            ["config", "--version"].as_slice(),
            &["shell", "zsh", "--version"],
            &["list", "--version"],
            &["grep", "--version"],
            &["find", "--version"],
        ] {
            assert_eq!(text(words), None);
        }
    }

    #[test]
    fn version_is_the_name_and_the_package_version_on_one_line() {
        assert_eq!(VERSION, format!("dartel {}\n", env!("CARGO_PKG_VERSION")));
    }

    #[test]
    fn help_after_a_command_prints_the_help_of_the_command() {
        for (words, help) in [
            (["config", "--help"].as_slice(), CONFIG),
            (&["config", "save", "--help"], CONFIG),
            (&["shell", "--help"], SHELL),
            (&["shell", "zsh", "--help"], SHELL),
            (&["icat", "a.png", "--help"], ICAT),
            (&["show-key", "--kitty", "--help"], SHOW_KEY),
            (&["clipboard", "--help"], CLIPBOARD),
            (&["mux", "--help"], dartel_mux::HELP),
            (&["mux", "attach", "work", "--help"], dartel_mux::HELP),
            (&["key", "--help"], KEY),
            (&["serve", "--help"], SERVE),
            (&["serve", "allow", "--help"], SERVE),
            (&["record", "--help"], dartel_record::RECORD_HELP),
        ] {
            assert_eq!(text(words), Some(help));
        }
    }

    #[test]
    fn help_after_the_file_of_record_is_part_of_the_command() {
        assert_eq!(text(&["record", "demo.cast", "man", "--help"]), None);
    }

    #[test]
    fn help_after_a_mux_command_that_takes_options_is_its_own_help() {
        for command in ["open", "read", "send", "wait"] {
            let help = text(&["mux", command, "--help"]).unwrap();
            assert!(help.starts_with(&format!("Usage: dartel mux {command} ")));
        }
    }

    #[test]
    fn help_in_the_text_that_mux_types_is_part_of_the_text() {
        assert_eq!(text(&["mux", "send", "work", "git", "--help"]), None);
        assert_eq!(text(&["mux", "open", "git", "--help"]), None);
    }

    #[test]
    fn commands_that_parse_their_own_options_get_no_help_here() {
        for command in ["grep", "find", "replay", "list", "send", "open"] {
            assert_eq!(text(&[command, "--help"]), None);
        }
    }

    #[test]
    fn words_without_help_get_no_help() {
        assert_eq!(text(&[]), None);
        assert_eq!(text(&["shell", "zsh"]), None);
    }

    #[test]
    fn every_help_starts_with_its_usage() {
        for (help, usage) in [
            (DARTEL, "Usage: dartel ["),
            (CONFIG, "Usage: dartel config save "),
            (SHELL, "Usage: dartel shell zsh "),
            (ICAT, "Usage: dartel icat FILE"),
            (SHOW_KEY, "Usage: dartel show-key ["),
            (CLIPBOARD, "Usage: dartel clipboard copy\n"),
            (dartel_mux::HELP, "Usage: dartel mux [new [NAME]]\n"),
            (KEY, "Usage: dartel key\n"),
            (SERVE, "Usage: dartel serve [--foreground]\n"),
        ] {
            assert!(help.starts_with(usage));
        }
    }
}
