# Dartel

A fast terminal emulator written in Rust. Apple Silicon macOS is the first target, and Linux on x86_64 and aarch64 is the second.

## Name

Dartel (ダーテル) comes from Dart, to fly like an arrow, and Terminal. With the long vowel, the name sounds like acceleration stretching out.

## Features

- GPU rendering with wgpu, one draw call for a frame of text
- VT parser that scans runs of printable ASCII with NEON or SSE2
- Several windows, each with its own tabs and a tab bar that Dartel draws, with a close button on each tab, a new tab button, and renaming by a double click
- Tabs split into panes side by side and one above the other, each with its own shell, with borders to drag, shortcuts that move the focus or a border, swap two panes, make them equal in size, or enlarge one to the whole tab, and actions that move a pane to another tab
- Full screen without a border for the window in front, on the screen it is on
- A tab whose shell fails stays open with the exit status, so an error that closed the shell can still be read
- Settings in a settings window with font menus and color pickers, and in a TOML file that is loaded and saved on request, with a load or a change applied to every running Dartel at once
- A load reports every error of the file at once with its line and the closest known name, and warns about low contrast, fonts that are not installed, and an ignored alpha other than `FF`
- A load that would replace settings changed in the settings window since the last load or save names them, and the window asks before it applies such a load
- A program other than the login shell for new tabs, with its arguments, and the directory they start in, in the settings, with a notice when that directory does not exist
- English and Japanese for the menu bar, the settings window, the prompts, the notices, and the warnings, with notices wider than the window wrapped onto more lines
- A block, bar, or underline cursor, steady or blinking, chosen in the settings and changed by programs with DECSCUSR, which blinks only in the window that has the focus
- The mouse pointer hidden while typing and shown again when the mouse moves or a button is pressed, on by default
- Scrollback with literal and regex search, scrolling by the pixel with a trackpad, and a bar on the right edge that shows the position while the view is scrolled back
- Lines rewrap when the window width changes
- True color and 256 colors, bold, dim, italic, straight, double, curly, dotted, and dashed underlines, strikethrough, and inverse
- Answers to XTGETTCAP and DECRQSS queries, so a program such as Neovim finds true color and styled underlines over ssh, where `COLORTERM` does not arrive
- Wide characters, combining marks, and emoji through font fallback
- Symbols whose East Asian Width is ambiguous, such as `○` and `★`, in one cell or, with a setting, in two, with box drawing characters kept in one
- Emoji sequences such as families, skin tones, and flags drawn as one emoji when the font joins them, each covering the cells of its characters
- Grapheme cluster widths through mode 2027, which a program turns on with `CSI ? 2027 h` to have a family, a flag, or an emoji with U+FE0F take the two cells of one emoji
- Programming ligatures such as `->` and `!=` when the font has them, each covering the cells of its characters, with a setting that turns them off
- OpenType features of the font, such as a slashed zero with `zero` or a stylistic set with `ss01`, chosen in the settings
- A taller or shorter line and a wider or narrower cell than the font gives, chosen in the settings, with the text centered in the cell and the window keeping its columns and lines
- Box drawing characters, block elements, and the Powerline arrows drawn by Dartel to fill the cell, so lines join without gaps between cells and rows
- Images through Sixel, the kitty graphics protocol, and the iTerm2 inline image protocol
- `dartel icat` shows PNG, GIF, JPEG, and WebP files in the terminal and plays animated GIF and WebP files
- `dartel show-key` prints the bytes that each key press sends, in the legacy form or in the form of the kitty keyboard protocol
- `dartel record` saves what a shell prints to an asciicast v2 file, and `dartel replay` plays it back with its pauses, faster or with long pauses cut
- `dartel clipboard copy` and `dartel clipboard paste` copy standard input to the clipboard and paste the clipboard to standard output through OSC 52, in any terminal that speaks it, also from a shell on another machine
- `dartel grep` searches files recursively and links each match to its file, so a click opens it
- `dartel mux` keeps shells running in sessions after the terminal closes, with windows and panes split side by side, and shows a session again in any terminal, also over ssh, with Ctrl+B as the prefix key, its `open`, `read`, `send`, and `wait` drive a session by command without a terminal, and `cargo install dartel-mux` installs it alone as `dartel-mux` on a machine without Dartel
- `dartel find` lists the files whose names match a pattern, with the command line of fd or the expressions of find
- `dartel key` prints the public key of this machine for the remote mode, and creates the key pair on first use
- `dartel serve` hosts the shells of this machine for the remote mode in the background until `dartel serve stop`, `dartel serve allow` lets in the public key of a guest, and `dartel serve install` starts the host at every login, and the command palette starts and stops the host too
- `dartel --help` lists the subcommands, `--help` after a subcommand prints its arguments, options, and exit status, and `dartel --version` prints the version
- The kitty keyboard protocol
- The left, the right, both, or neither Option key as Meta on macOS
- Secure Keyboard Entry on macOS, which keeps other programs from reading the keys typed into Dartel
- Shell integration through OSC 133 and OSC 7, with a click on the command line that moves the cursor there, and completion of the `dartel` subcommands, their options, and the ids of the open tabs in zsh, bash, and fish
- `dartel` subcommands that list, read, type into, open, split, run commands in, and wait on tabs, list the commands that ran in them, and save them as PNG images through a Unix socket, for agents and scripts, off by default
- A button in the settings window that writes a Claude Code skill on the `dartel` subcommands to `~/.claude/skills/dartel/SKILL.md`
- Links from OSC 8, and URLs and file paths that open with a click
- Mouse reporting, bracketed paste, focus events, synchronized updates, and the alternate screen
- IME input, with a text longer than the row wrapped onto the next one while it is composed, and a thick underline under the clause being converted when the input method reports it
- Files dropped on the window typed as their paths, with spaces and shell metacharacters escaped
- Selection by drag, rectangle, word, or line, in a background color and a text color chosen in the settings, and copy and paste through the system clipboard, and on Linux the primary selection with a middle click paste
- A question before a paste of several lines or of control characters other than tabs into a shell without bracketed paste, which would run them as commands, and no other paste until it is answered
- A menu on the right button with copy and paste, the link under the pointer, the commands on the last output, tabs, search, the settings, and the command palette
- OSC 52 copy, and OSC 52 clipboard reading, off by default

## Build and run

Dartel builds with stable Rust.

```sh
cargo build --release -p dartel
./target/release/dartel
```

On Linux, Dartel needs a Vulkan or OpenGL ES driver, and copy and paste use `wl-copy` and `wl-paste` or `xclip`. On x86_64 Linux, it also needs an x86-64-v3 CPU, one with AVX2.

## Documentation

- [Shortcuts](docs/readme/shortcuts.md) lists the keyboard shortcuts and how the `[keys]` table changes them, and describes the command palette, the search prompt, the keys of copy mode, and the font size shortcuts.
- [Menu bar](docs/readme/menu-bar.md) lists the menus and items on macOS.
- [Context menu](docs/readme/context-menu.md) lists the items of the menu that a right click opens, and explains how Shift opens it while the application gets the mouse.
- [Tabs and windows](docs/readme/tabs-and-windows.md) explains where new tabs and windows start, how a long press moves a tab, splitting a tab into panes, the state dots and the progress line of a tab, the line on a tab that a program typed into, and what each window keeps.
- [Selection](docs/readme/selection.md) explains selecting text and rectangles with the mouse or in copy mode, and stopping mouse reporting for a tab.
- [Shell integration](docs/readme/shell-integration.md) lists the OSC 133 and OSC 7 sequences and the startup lines for zsh, bash, and fish, and explains the completion of the `dartel` subcommands.
- [Commands](docs/readme/commands.md) explains Copy Output, Filter Output, and Run Command Again.
- [Control socket](docs/readme/control-socket.md) explains the `list`, `stats`, `read`, `history`, `screenshot`, `send`, `open`, `split`, `run`, `wait`, `focus`, `close`, `title`, and `connect` subcommands and the socket they use, how `control.scope` limits it to reading or to the tabs opened through it, and how `connect` opens a tab on a shell of another machine.
- [Links](docs/readme/links.md) explains what a click on a link, a URL, or a path opens, and `dartel grep` and `dartel find`, their options, output, and exit status.
- [Keyboard](docs/readme/keyboard.md) covers the kitty keyboard protocol, the Option key, and Secure Keyboard Entry on macOS.
- [Images](docs/readme/images.md) covers Sixel, the kitty graphics protocol, its Unicode placeholders and animation, the iTerm2 inline image protocol, and `dartel icat`.
- [Recording](docs/readme/recording.md) explains `dartel record` and `dartel replay`, their options and exit status, and what the asciicast v2 file holds.
- [Clipboard](docs/readme/clipboard.md) explains `dartel clipboard copy` and `dartel clipboard paste`, their limits, messages, and exit status, and the setting that `paste` needs in Dartel.
- [Terminal multiplexer](docs/readme/mux.md) explains `dartel mux`, its sessions, windows, and panes, the commands that need no terminal, the keys after Ctrl+B, the mouse, the status line, what reaches the terminal that shows a session, the environment of its shells, and its exit status.
- [Remote mode](docs/readme/remote.md) explains `dartel key`, the key pair it prints the public key of, hosting shells with `dartel serve`, letting a guest in with `dartel serve allow`, the start at login, and their exit status.
- [Settings](docs/readme/settings.md) explains saving and loading the settings, the settings window and its button that exports the Claude Code skill, every key with its range and default, the cursor, the selection colors, the program, arguments, and start directory of new tabs, hiding the pointer while typing, fonts, the size of the cell, ligatures, OpenType features, the width of ambiguous characters, emoji sequences, fallback, the port and the address of `dartel serve`, the defaults outside the settings file, and the queries that tell a program what Dartel supports.
- [Crash log](docs/readme/crash-log.md) says where panic reports are written.
- [Architecture](docs/architecture.md) lists the crates and links to the design notes, one file per topic, which explain the threads, the data structures, and the rendering path with diagrams.
- [Contributing](CONTRIBUTING.md)
- [Security policy](SECURITY.md)

## License

[MIT](LICENSE)
