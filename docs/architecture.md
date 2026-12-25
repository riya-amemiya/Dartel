# Architecture

Dartel is a terminal emulator split into twenty-nine crates, which sit in four
groups under `crates/`. `terminal` holds the parser, the terminal state, the
search, and the PTY, which turn the bytes a shell writes into terminal state,
the colors and the palette, the cell width of a character, and the encoder of
the kitty keyboard protocol.
`image` holds the image type, one decoder crate for each image
format under `codec`, and the sender of the `icat` subcommand. `tools` holds
the crates of subcommands that talk to the terminal they run in, `dartel-tty`,
which opens the controlling terminal, puts it into raw mode, and reads it,
`dartel-showkey`, which shows the bytes of each key press for the `show-key`
subcommand, `dartel-record`, which records a shell in a pseudo terminal of its
own for the `record` subcommand and plays the recording back for `replay`,
`dartel-clipboard`, which copies to and pastes from the clipboard of the
terminal through OSC 52 for the `clipboard` subcommand, `dartel-grep`,
which searches files with `hc-internal` for the `grep` subcommand and links
each match to its file, `dartel-mux`, which keeps shells in sessions of a
server in the background, shows a session with its windows and panes in any
terminal, and drives one without a terminal for the `mux` subcommand, and `dartel-find`, which lists files
by name with the file walker of `hfd` from `hc-internal` for the `find`
subcommand.
`app` holds the settings, the TOML parser, the protocol and the clients of the
control socket, the matching of the command palette, `dartel-remote`, which
holds the frames, the key files, the encrypted transport, the steps of the
guest, the `key` and `serve` subcommands, and the sessions of the host of the remote mode,
`dartel-font`, which finds, shapes, and rasterizes fonts, `dartel-render`,
which draws the terminal state with the GPU, and the `dartel` binary, which
owns the windows, the tabs, and the input. Only `dartel-render` and the binary
depend on the window or the GPU.
The directory of a crate carries its name without the `dartel-` prefix, so
`dartel-vt` is `crates/terminal/vt` and `dartel-png` is
`crates/image/codec/png`, except `dartel-image`, which is
`crates/image/core`.

## Crates and modules

An arrow points from a crate to a crate it depends on. Each of the five
decoder crates under `crates/image/codec` depends on `dartel-image`, and the
graph shows that once, from the box around them.

```mermaid
flowchart TD
    dartel["dartel, the binary"]
    render["dartel-render"]
    font["dartel-font"]
    config["dartel-config"]
    toml["dartel-toml"]
    control["dartel-control"]
    palette["dartel-palette"]
    remote["dartel-remote"]
    keys["dartel-keys"]
    color["dartel-color"]
    pty["dartel-pty"]
    term["dartel-term"]
    search["dartel-search"]
    width["dartel-width"]
    icat["dartel-icat"]
    showkey["dartel-showkey"]
    record["dartel-record"]
    clipboard["dartel-clipboard"]
    grep["dartel-grep"]
    mux["dartel-mux"]
    find["dartel-find"]
    tty["dartel-tty"]
    image["dartel-image"]
    subgraph codec["crates/image/codec"]
        gif["dartel-gif"]
        jpeg["dartel-jpeg"]
        png["dartel-png"]
        sixel["dartel-sixel"]
        webp["dartel-webp"]
    end
    vt["dartel-vt"]
    dartel --> render
    dartel --> config
    dartel --> control
    dartel --> palette
    dartel --> remote
    dartel --> pty
    dartel --> term
    dartel --> search
    dartel --> icat
    dartel --> showkey
    dartel --> record
    dartel --> clipboard
    dartel --> grep
    dartel --> mux
    dartel --> find
    dartel --> tty
    dartel --> keys
    dartel --> vt
    dartel --> png
    render --> term
    render --> font
    render --> width
    render --> image
    font --> width
    font --> png
    config --> color
    config --> toml
    control --> config
    palette --> config
    remote --> pty
    remote --> term
    remote --> vt
    term --> search
    term --> width
    term --> image
    term --> gif
    term --> jpeg
    term --> png
    term --> sixel
    term --> webp
    term --> vt
    term --> color
    icat --> image
    icat --> gif
    icat --> jpeg
    icat --> png
    icat --> webp
    showkey --> tty
    record --> pty
    record --> tty
    clipboard --> tty
    clipboard --> vt
    mux --> pty
    mux --> term
    mux --> tty
    mux --> vt
    mux --> width
    codec --> image
```

| Crate | Modules | Responsibility |
| --- | --- | --- |
| `dartel-vt` | `lib`, `ground`, `machine`, `strings`, `params`, `scan` | VT state machine that calls a `Perform` implementation, and the length of the leading run of printable ASCII with NEON, SSE2, and scalar implementations |
| `dartel-search` | `lib` | Literal and regex search over a byte buffer or the pieces of a text, and the URL around a byte offset |
| `dartel-width` | `lib`, `tables` | The cell width of a character, with the characters of ambiguous East Asian Width as one cell or as two |
| `dartel-image` | `lib`, `scale` | RGBA pixels of an image, the frames of an animation, and scaling into premultiplied pixels or pixels with straight alpha, on several threads for a large image |
| `dartel-gif` | `lib`, `draw`, `lzw`, `reader` | GIF decoding into RGBA pixels, and the frames of an animated GIF |
| `dartel-jpeg` | `lib`, `coefficients`, `decoder`, `frame`, `huffman`, `idct`, `orient`, `output`, `reader`, `tables`, `upsample` | JPEG decoding into RGBA pixels |
| `dartel-png` | `lib` | PNG decoding into RGBA pixels, and PNG encoding of RGBA pixels |
| `dartel-sixel` | `lib` | Sixel decoding into RGBA pixels |
| `dartel-webp` | `lib`, `alpha`, `filter`, `lossless`, `lossy`, `predict`, `tables`, `yuv` | WebP decoding into RGBA pixels, and the frames of an animated WebP |
| `dartel-icat` | `lib`, `spool` | The kitty graphics commands that show an image file, the temporary files that pass a large image to Dartel, the width of the terminal window in columns and pixels, and the shrinking of an image the terminal would refuse |
| `dartel-tty` | `lib` | The controlling terminal, its raw mode behind a guard that restores the saved attributes when dropped, reads with an optional timeout, and a file of the keys whose reads end after a given time and that may outlive the guard |
| `dartel-showkey` | `lib` | The `show-key` subcommand, the readable form of the bytes of one read, the end on a lone Ctrl+C or Ctrl+D, and the push and pop of the kitty keyboard flags |
| `dartel-record` | `lib`, `cast`, `reader`, `play`, `relay` | The `record` and `replay` subcommands, the asciicast v2 header and event lines with their JSON strings, the reader of a recording, which parses each line with `hc-internal`, and its refusals, the pauses of a replay, and the relay between the terminal, the pseudo terminal of the shell, and the recording with its resize events, which ends with the output of the shell and leaves its thread for the keys behind |
| `dartel-clipboard` | `lib` | The `clipboard copy` and `clipboard paste` subcommands, the OSC 52 sequence of standard input with its limit and its check for UTF-8, the query, and the scan of the answer with its timeout, its limit, and the bytes around it |
| `dartel-grep` | `lib` | The `grep` subcommand, a recursive search through the walker, searcher, and printer of `hc-internal` that links each match to its file with OSC 8 on a terminal |
| `dartel-mux` | `lib`, `main`, `client`, `control`, `help`, `keys`, `layout`, `mouse`, `pane`, `screen`, `server`, `wire` | The `mux` subcommand with its arguments, help, and errors, the messages between a terminal and the server with their limit, the server in a session of its own on `mux.sock` with its accept, connection, pane, and send threads and its event loop, sessions with windows, the tree of panes with the share of each split and their borders, the prefix key and scroll mode, the mouse that selects panes, moves borders, and scrolls or goes to a program, the status line, the painter that sends the changed cells of a frame, the terminal that shows a session in raw mode on the alternate screen, and the `open`, `read`, `send`, and `wait` commands that need no terminal with the rule that tells when a command ended |
| `dartel-find` | `lib` | The `find` subcommand, which runs the find and fd command lines of `hfd` through `hc-internal` under the name `dartel find`, with a bare first word as the pattern |
| `dartel-term` | `lib`, `cell`, `commands`, `grid`, `row`, `screen`, `perform`, `sgr`, `osc`, `style`, `find`, `graphics`, `placeholder`, `modes`, `charset`, `json`, `links`, `replay`, `request`, `snapshot`, `trace` | Screen, scrollback, styles, OSC 8 links, modes, images, Unicode placeholders, the stack of kitty keyboard flags, the `Perform` implementation, the answers to XTGETTCAP and DECRQSS, the screen as JSON, the text written after a position, the list of the commands that ran, the output of a watched command, the text of an output from its bytes, and the snapshot that rebuilds the state in a new `Term` |
| `dartel-color` | `lib` | `Rgb` and its color specifications, the packed `Color` of a style, and `Palette` with the xterm 256-color table |
| `dartel-keys` | `lib` | The kitty keyboard protocol encoding of one key stroke |
| `dartel-pty` | `lib`, `starter` | PTY allocation, the start of a login shell or a program in a start directory with the Dartel environment variables, the `dartel-start` or the helper mode of the executable that waits for the next start, the error of a program that cannot start, the shell named by `SHELL`, the window size of a terminal, resize, hangup, the check of the foreground job on the PTY and on a copy of its master, the check for a program that reads the PTY without `ICANON`, the process id of the shell, and the host name |
| `dartel-config` | `lib`, `edit`, `features`, `files`, `from_toml`, `hosts`, `keys`, `state`, `to_toml`, `warnings` | Settings, the language, the saved hosts and the split of a host and a port, the one-key edits that check a shortcut, every error of a file with suggestions, the warnings about alpha, contrast, fonts, and font features, the saved state, and the file locations |
| `dartel-toml` | `lib`, `parser` | TOML parser |
| `dartel-control` | `lib`, `wire`, `remote` | Requests and replies of the control socket, their wire format, and the `list`, `stats`, `read`, `history`, `screenshot`, `send`, `open`, `split`, `run`, `wait`, `focus`, `close`, `title`, and `connect` subcommands with their argument parsing, the host and port of `connect`, and socket discovery |
| `dartel-palette` | `lib` | The record of use of the command palette, the filtering and ranking of its actions, and the filter of output lines |
| `dartel-remote` | `lib`, `autostart`, `client`, `frame`, `identity`, `keys`, `serve`, `server`, `transport` | The frames of the remote mode with their wire format and limit, the public and secret keys with their base64 text, the identity, authorized-keys, and known-hosts files in the directory of the state file with their atomic writes, the generation of an identity, the Noise XX handshake with its deadline and verdict and the encrypted channel that splits into a reader and a writer, the Alive period and the silence timeout that both sides use, the guest steps that connect, check the key of the host, list and choose a session, read its output with Alive skipped, write Alive, and notice a silent host, the `key` subcommand that prints the public key of the identity and creates the identity on first use, the server of the host with its connection threads, handshake limit, Alive frames and silence timeout, session table, PTY reader and writer threads, attach with a snapshot, and stop, and the `serve` subcommand with its control socket `serve.sock`, the foreground host, the start in the background, stop, allow, and the LaunchAgent and systemd user unit of `serve install` |
| `dartel-font` | `lib`, `database`, `sfnt`, `fontconfig`, `xml`, `coverage`, `fallback`, `families`, `features`, `be`, `face`, `fixed`, `outline`, `glyf`, `gvar`, `cff`, `variation`, `mask`, `color`, `bitmap`, `raster`, `cluster`, `glyphs`, `gsub`, `morx`, `shape`, `typeset` | The scan of the system fonts with the fontconfig files of Linux, the tables of font files that give the names, weight, width, style, and pitch, the choice of a face, font discovery and fallback, the table of the faces that hold each character, the character map, metrics, and advances, the outlines of `glyf`, `CFF`, and `CFF2` glyphs, the weights of variable fonts, the coverage masks of outlines, the layers of `COLR` glyphs, the color bitmaps of `sbix` and `CBDT` and their scaling, ligature shaping with its character clusters, `GSUB` lookups, and `morx` subtables, the OpenType features of a family and the ones that the settings choose, joined emoji sequences, rasterization, and the font list and fonts of the settings window |
| `dartel-render` | `scene`, `gpu`, `atlas`, `form` | Conversion of terminal rows into quads, the tab bar, the context menu of Linux, the glyph cache, ligatures, emoji sequences, the wgpu surface, the picture textures, the draw calls, the drawing of one pane into a texture that is read back, and the painter of the settings window |
| `dartel` | `main`, `app`, `session`, `control`, `reload`, `input`, `clipboard`, `opener`, `crash`, `menu`, `settings`, `words`, `help`, `hosting`, `load`, `output`, `processes`, `secure`, `skill`, `bin/dartel-start` | The `config`, `shell`, `icat`, `show-key`, `record`, `replay`, `clipboard`, `grep`, `mux`, `find`, `key`, and `serve` subcommands, the overview and the help texts, the embedded shell integration scripts, winit event handling, windows, tabs, panes, selection, prompts, the command palette, the context menu, the settings window, the export of the Claude Code skill, the English and Japanese words, shortcuts, the threads around each PTY and each remote session, the file that keeps the output of a command, the times that `dartel stats` prints and the CPU and memory of the processes, the start and stop of the remote host from a window, the control socket with its listener and request threads, the reload socket with its listener thread and the connections after a load or a settings change, key events, dropped files, the clipboard, the primary selection of Linux, the launch of links, the crash log, and the macOS menu bar and Secure Keyboard Entry |

## Topics

Each topic has its own file in `docs/architecture/`.

- [Threads and data flow](architecture/threads-and-data-flow.md) covers the reader, writer, and UI threads of a session, the font scan thread, the thread that lists the faces of each character, the reload socket and notify threads, and the panic hook.
- [Control socket](architecture/control-socket.md) covers the socket, its request threads, the calls they send to `App`, and the client subcommands.
- [Remote mode](architecture/remote.md) covers the frames between a guest and a host, the identity, authorized-keys, and known-hosts files, the encrypted transport, `dartel key`, the `dartel connect` tab of the guest with its threads, the server of the host with its threads and sessions, and the `dartel serve` process with its control socket and the files that start it at login.
- [Terminal multiplexer](architecture/mux.md) covers `dartel mux`, its server process and socket, the messages, the threads of the server, sessions, windows, and panes, the prefix key, the mouse, the commands without a terminal and the rule that ends a wait, the painter, and the terminal that shows a session.
- [Windows](architecture/windows.md) covers `App` and its `View`s, how events reach a window, and the macOS menu bar.
- [Settings window](architecture/settings-window.md) covers the window that edits the settings and the controls it draws.
- [Tabs](architecture/tabs.md) covers the tabs of a window, background wake-ups, tab states, progress, the tab bar and its buttons, renaming a tab, and moving a tab.
- [Panes](architecture/panes.md) covers the panes of a split tab, their layout, the focus, the borders and their drag, enlarging a pane, making the panes equal, swapping two panes, moving a pane to another tab, and closing one.
- [Settings](architecture/settings.md) covers `dartel-config`, the TOML parser, shortcuts, the state file, and the file locations.
- [The start of a shell](architecture/shell-start.md) covers the `fork` of the first shell, `dartel-start` and the helper mode of `dartel` and `dartel-mux`, one of which waits for the next shell with its session and its terminal, the request that it reads, and where the error of a program that cannot start goes.
- [Parsing](architecture/parsing.md) covers the VT state machine, its bulk paths, UTF-8 decoding, and the limits.
- [Terminal state](architecture/terminal-state.md) covers cells, rows, the grid ring, styles, damage, and resizing.
- [Shell marks, links, and the working directory](architecture/shell-marks-links-and-the-working-directory.md) covers OSC 133, OSC 7, OSC 8, the shell integration scripts, link targets, and text extraction.
- [Keyboard protocol](architecture/keyboard-protocol.md) covers the kitty keyboard flags and the key encoder.
- [Images](architecture/images.md) covers Sixel, the kitty graphics protocol, and the iTerm2 inline image protocol, pictures, and tiles.
  - [Unicode placeholders](architecture/unicode-placeholders.md) covers virtual placements and the cells that show them.
  - [Animation](architecture/animation.md) covers the frames of a kitty image and their playback.
  - [The icat subcommand](architecture/the-icat-subcommand.md) covers `dartel icat`, the sending side of the kitty graphics protocol.
- [Search](architecture/search.md) covers the scrollback search and its parallel scan.
- [Command palette](architecture/command-palette.md) covers the palette, its record of use, and the output line filter.
- [Context menu](architecture/context-menu.md) covers the menu of the right button, the native menu of macOS, and the menu that `Scene` draws on Linux.
- [Rendering](architecture/rendering.md) covers `Scene`, quads, the glyph atlas, drawn box and block characters, ligatures, emoji sequences, fonts, and picture textures.
- [Input](architecture/input.md) covers key encoding, shortcuts, selection, the mouse, paste, the IME, and dropped files.
- [Platform differences](architecture/platform-differences.md) covers what differs between macOS and Linux.
- [Code taken from happy-cracking](architecture/code-taken-from-happy-cracking.md) covers what comes from `hc-internal`.
- [Fuzzing](architecture/fuzzing.md) covers the fuzz targets of the parser, the terminal state, the image decoders, and the frames of the remote mode, their seed inputs, the ClusterFuzzLite build, the workflows that run it, and the merge gate.
