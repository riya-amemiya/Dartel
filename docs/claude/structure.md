# Codebase Structure

```tree
Dartel/
├── Cargo.toml                # Workspace manifest, pinned dependencies, lint table
├── rustfmt.toml              # Formatting options that stable rustfmt accepts
├── .cargo/
│   └── config.toml           # Builds x86_64-unknown-linux-gnu with target-cpu x86-64-v3, so AVX2 is on at compile time, and links aarch64-apple-darwin without unused frameworks and with chained fixups
├── .mergify.yml              # Merge protection and merge queue rules
├── .claude/
│   ├── settings.json         # Hooks of Claude Code for this repository
│   └── hooks/
│       ├── body-words.sh     # PreToolUse hook that blocks a commit message or a GitHub text holding a line of body-words.jq
│       ├── attribution.jq    # The pattern of the attribution lines that a commit message, a pull request, an issue, a comment, or a review never holds
│       ├── body-words.jq     # The first attribution line found in a text
│       ├── strip-attribution.jq # A pull request body without its attribution lines, for pr-body.yml
│       ├── reply-words.sh    # Stop hook that blocks a reply holding a word of reply-words.jq
│       └── reply-words.jq    # The words that CLAUDE.md keeps out of a reply, found outside parts fenced by three backticks
├── crates/
│   ├── app/                  # Settings, the control socket protocol, the command palette, the remote mode, fonts, the GPU renderer, and the binary
│   │   ├── config/               # dartel-config, the settings
│   │   │   ├── src/
│   │   │   │   ├── lib.rs        # Config and its defaults, the language, the Option keys that are Meta, the limits of the settings
│   │   │   │   ├── edit.rs       # One-key edits, the list of settings for the settings window, the record of its changes and the keys a load drops
│   │   │   │   ├── features.rs   # An OpenType feature with its value, its text in the settings file
│   │   │   │   ├── files.rs      # File locations, save, read, load, the atomic write and start-up rewrite of the state file, and the error type
│   │   │   │   ├── from_toml.rs  # Config from a TOML document, the checks of each entry, every error at once, suggestions of close names
│   │   │   │   ├── hosts.rs      # Saved remote hosts, the host and port of connect, the TOML of the list
│   │   │   │   ├── keys.rs       # Shortcuts and their parsing, actions, their names and defaults, the rule for typing keys, the two bytes of a shortcut in the state file
│   │   │   │   ├── state.rs      # State file records and their ids, the upgrade values, the layouts of released versions
│   │   │   │   ├── to_toml.rs    # Config as a TOML document
│   │   │   │   └── warnings.rs   # Warning, Issue and its English text, Parsed, contrast, installed font, and font feature checks
│   │   │   └── tests/
│   │   │       ├── config_test.rs
│   │   │       └── state_test.rs
│   │   ├── toml/                 # dartel-toml, no dependency
│   │   │   ├── src/
│   │   │   │   ├── lib.rs        # Error, values, entries, and tables
│   │   │   │   └── parser/       # TOML parser
│   │   │   │       ├── mod.rs    # Lines, keys, headers, pairs, arrays, inline tables, scalars
│   │   │   │       ├── date.rs   # Dates and times
│   │   │   │       ├── number.rs # Integers and floats
│   │   │   │       ├── strings.rs # The four kinds of string and their escapes
│   │   │   │       └── tables.rs # Tables that dotted keys and headers open
│   │   │   └── tests/
│   │   │       └── toml_test.rs
│   │   ├── control/              # dartel-control, the protocol and the clients of the control socket, depends on hc-internal, Unix only
│   │   │   ├── src/
│   │   │   │   ├── lib.rs        # Requests and replies
│   │   │   │   ├── remote/       # list, stats, read, history, screenshot, send, open, split, run, wait, focus, close, title, and connect subcommands
│   │   │   │   │   ├── mod.rs    # Run of a subcommand, its output, and the file of screenshot
│   │   │   │   │   ├── connection.rs # Socket discovery and the exchange with the socket
│   │   │   │   │   ├── help.rs   # Help of each subcommand
│   │   │   │   │   └── parse.rs  # Argument parsing on the Reader of hc_internal::args, connect through split_host of dartel-config, --help in the options
│   │   │   │   └── wire.rs       # Wire format of requests and replies
│   │   │   └── tests/
│   │   │       └── wire_test.rs
│   │   ├── palette/              # dartel-palette, the matching of the command palette
│   │   │   ├── src/
│   │   │   │   └── lib.rs        # Record of use, filtering, and ranking, output line filter
│   │   │   └── tests/
│   │   │       └── palette_test.rs
│   │   ├── remote/               # dartel-remote, the frames, the key files, the encrypted transport, the guest steps, the server of the remote mode, and the serve subcommand, depends on dartel-pty, dartel-term, dartel-vt, hc-internal, and rustix, Unix only
│   │   │   ├── src/
│   │   │   │   ├── lib.rs        # Modules
│   │   │   │   ├── autostart.rs  # The LaunchAgent plist and the systemd user unit of serve install, their paths, the launchctl and systemctl commands, and their run
│   │   │   │   ├── client.rs     # Guest steps, the connect with its deadline and silence timeout, the identity and the key check of the host, the list, the menu and the key of a choice, Open or Attach, the frames of a running session with Alive skipped, and the Alive of the guest
│   │   │   │   ├── frame.rs      # Frames, their wire format and limit, the errors of a read
│   │   │   │   ├── identity.rs   # Reading or creating identity.key for the key and connect subcommands, and the key subcommand, which prints its public key
│   │   │   │   ├── keys.rs       # Public and secret keys, identity, authorized-keys, and known-hosts files, the atomic write with modes 0700 and 0600
│   │   │   │   ├── serve.rs      # The serve subcommand, its argument parsing, the settings of the server, serve.sock with its requests, answers, and stale file, the foreground host, the background start, stop, allow, and the lines they print
│   │   │   │   ├── server.rs     # Host side, the accept loop with its handshake limit, the thread of each connection with its Alive keeper and silence timeout, the session table, the PTY threads of each session, attach with a snapshot, stop
│   │   │   │   └── transport.rs  # Generation of an identity, the Noise XX handshake with its deadline and verdict, the encrypted Channel and its Reader and Writer, the Alive period and the silence timeout of both sides
│   │   │   └── tests/
│   │   │       ├── autostart_test.rs
│   │   │       ├── client_test.rs
│   │   │       ├── frame_test.rs
│   │   │       ├── identity_test.rs
│   │   │       ├── keys_test.rs
│   │   │       ├── serve_test.rs
│   │   │       ├── server_test.rs
│   │   │       └── transport_test.rs
│   │   ├── font/                 # dartel-font, system fonts, fallback, shaping, and rasterization
│   │   │   └── src/
│   │   │       ├── lib.rs        # Library, Fonts, memory maps of font files, metrics
│   │   │       ├── database.rs   # System font scan, the list of faces, and the choice of a face
│   │   │       ├── sfnt.rs       # Names, weights, width, style, and pitch from the tables of a font file
│   │   │       ├── fontconfig.rs # Font directories and the monospace family from the fontconfig files of Linux
│   │   │       ├── xml.rs        # XML reader of the fontconfig files
│   │   │       ├── coverage.rs   # Table of the first text face and the first color face that hold each character
│   │   │       ├── fallback.rs   # Face that holds a character, text faces and color faces, and the bold or italic face of its family
│   │   │       ├── families.rs   # Font list, installed family names, and the fonts of the settings window
│   │   │       ├── features.rs   # GSUB features of a family with the names that the font gives them
│   │   │       ├── be.rs         # Big-endian reads of font tables
│   │   │       ├── face.rs       # Table directory, character map, metrics, advances, and side bearings of a face
│   │   │       ├── fixed.rs      # 16.16 fixed point arithmetic of the outline scalers
│   │   │       ├── outline.rs    # Path of verbs and points that the scalers build
│   │   │       ├── glyf.rs       # Outlines of TrueType glyphs, composites included, and their advances in a variable font without HVAR
│   │   │       ├── gvar.rs       # Movement of the points of a TrueType glyph in a variable font
│   │   │       ├── cff.rs        # Charstrings of CFF and CFF2 glyphs
│   │   │       ├── variation.rs  # Weight axis of a variable font, its coordinates, item variation stores, and the changes of advances and metrics
│   │   │       ├── mask.rs       # Coverage mask of a path and its placement
│   │   │       ├── color.rs      # Layers and palette colors of COLR glyphs
│   │   │       ├── bitmap.rs     # Strikes of sbix, CBLC, and CBDT, their images, and scaling to a size
│   │   │       ├── raster.rs     # Rasterization of a glyph
│   │   │       ├── cluster.rs    # Character clusters of shaping, their normal forms, and their nominal glyphs
│   │   │       ├── glyphs.rs     # Glyph buffer of shaping, its substitutions, ligatures, insertions, and clusters
│   │   │       ├── gsub.rs       # Lookups of GSUB, the chosen features, the replacement of a single glyph, the list of features, and the writing systems that ligate
│   │   │       ├── morx.rs       # Subtables of the AAT morx table and its ligature features
│   │   │       ├── shape.rs      # Ligature shaping, the glyph of a character with the chosen features, and joined emoji sequences
│   │   │       └── typeset.rs    # Faces, line height, advances, and glyphs of the two families of the settings window
│   │   ├── render/               # dartel-render, the GPU renderer
│   │   │   ├── benches/
│   │   │   │   └── compose.rs    # Time of one Scene::compose call over generated screens, and the bytes it writes
│   │   │   ├── src/
│   │   │   │   ├── lib.rs        # Exports
│   │   │   │   ├── atlas.rs      # Shelf packers of the mask atlas and the color atlas that all windows share, their growth, generation, and the pixels they keep until an upload
│   │   │   │   ├── form.rs       # Painter of the settings window, its glyph cache, clipping, and line breaks
│   │   │   │   ├── gpu.rs        # Hardware, the wgpu device opened before the first window, Graphics, the device, pipelines, and atlas textures that all windows share, Painter, the picture textures and draw calls of one window or of a picture without a window, Gpu, the surface and the Painter of one window, and Shot, a drawing into a texture that is read back
│   │   │   │   ├── scene/        # Terminal state to quads
│   │   │   │   │   ├── mod.rs    # Scene, its shared types, cell geometry
│   │   │   │   │   ├── drawn.rs  # Masks of box drawing characters, block elements, and Powerline arrows
│   │   │   │   │   ├── emoji.rs  # Emoji sequences
│   │   │   │   │   ├── frame.rs  # Scene::compose, Scene::portray, which composes one pane alone, pictures, selection, search matches, links, cursor, scroll thumb
│   │   │   │   │   ├── glyphs.rs # Glyph cache, atlas placement, underline masks, tab state dot, cross and rounded square of the tab bar buttons
│   │   │   │   │   ├── ligature.rs # Ligatures
│   │   │   │   │   ├── paint.rs  # Colors of a style, quads
│   │   │   │   │   ├── popup.rs  # Context menu of Linux, its place in the window, the box and the row under a pixel
│   │   │   │   │   ├── preedit.rs # Preedit, the text an input method composes, its rows, the clause and its underline, the rise of the pane, the cell for the candidates
│   │   │   │   │   ├── rows.rs   # Scene::compose_rows and Scene::compose_row
│   │   │   │   │   ├── slots.rs  # Copy of the instance buffer, slots of the rows, the ranges a frame writes, selection ink
│   │   │   │   │   ├── tabs.rs   # Tab bar, its close and new tab buttons, the part under a pixel, progress lines, the mark of input through the control socket
│   │   │   │   │   └── text.rs   # Labels, banner and the wrapping of a notice, sticky line, command palette
│   │   │   │   └── shader.wgsl   # Vertex and fragment shader
│   │   │   └── tests/
│   │   │       ├── fonts/        # Subsets of JetBrains Mono, Noto Sans CJK JP, and Noto Color Emoji with their license
│   │   │       ├── images/       # Expected pictures of scene_test.rs
│   │   │       └── scene_test.rs # Scenes drawn without a window and compared with the expected pictures
│   │   └── dartel/               # dartel, the binary crate
│   │       ├── macos/
│   │       │   ├── Dartel.entitlements  # Entitlements of the Developer ID signature
│   │       │   ├── Info.plist    # Bundle metadata for Dartel.app
│   │       │   ├── icon.png      # 1024 px rendering of icon.svg, source of Dartel.icns
│   │       │   └── icon.svg      # Application icon drawing
│   │       ├── shell/            # Shell integration scripts embedded in the binary
│   │       │   ├── dartel.bash   # PROMPT_COMMAND and PS0 hooks, completion of the subcommands
│   │       │   ├── dartel.fish   # fish_prompt and fish_preexec handlers, command line in OSC 133 C, completion of the subcommands
│   │       │   └── dartel.zsh    # precmd and preexec hooks, command line in OSC 133 C, completion of the subcommands
│   │       ├── skill/
│   │       │   └── SKILL.md      # Claude Code skill on the dartel subcommands, embedded in the binary
│   │       └── src/
│   │           ├── bin/
│   │           │   └── dartel-start.rs # The dartel-start command, which gives a shell its session and its terminal and becomes it
│   │           ├── main.rs       # config, shell, icat, show-key, record, replay, clipboard, grep, mux, find, key, serve, and control subcommands, GPU thread, font scan, and event loop start
│   │           ├── app/          # winit handler, windows, tabs, and panes
│   │           │   ├── mod.rs    # App, View, Tab, Pane, and the types of prompts and requests
│   │           │   ├── actions.rs # View::perform, one arm per action
│   │           │   ├── calls.rs  # Calls from the control socket, the outcome of the host thread, and the text of a paste from the clipboard thread
│   │           │   ├── command_palette.rs # Command palette and the filter of output lines
│   │           │   ├── context_menu.rs # Items of the context menu, its keys, clicks, and choices
│   │           │   ├── copy_mode.rs # Copy mode, its caret, keys, and selection
│   │           │   ├── draw.rs   # Redraw of a window, the picture of one of its panes, and the time of its next frame
│   │           │   ├── early.rs  # Shell of the first tab and control socket started before the event loop, cell.txt with the cell size of the last start
│   │           │   ├── handler.rs # ApplicationHandler of winit
│   │           │   ├── keyboard.rs # Key events, IME, the request for a paste of the clipboard or of the primary selection and its arrival, the check that asks before an unsafe paste, dropped files
│   │           │   ├── mouse.rs  # Pointer, its shape, and hiding it while typing, link hover, mouse reports, wheel, clicks on the tab bar, long press on a tab, middle click paste
│   │           │   ├── panes.rs  # Panes of a tab, their places and sizes, split, focus, enlarging, equal sizes, swapping, the move to another tab, closing, the move of a border with a key and its drag, the state and progress of a tab from its panes
│   │           │   ├── prompt.rs # Prompts that save and load the settings with a notice for each error or warning of a load, ask before a load drops changes of the settings window, rename a tab, ask before closing, and paste after the question
│   │           │   ├── search.rs # Search prompt and the place of a paste that is on its way
│   │           │   ├── selection.rs # Clicks, selection, scroll while dragging, copy, the primary selection on Linux, the text kept for dartel read --selection
│   │           │   ├── shortcuts.rs # Match of a key event with the shortcut of an action
│   │           │   ├── tabs.rs   # Tabs of a window, their order, labels, and states
│   │           │   ├── view.rs   # Creation of a window, resize, zoom, focus
│   │           │   └── windows.rs # App, its windows, the menu bar, the context menu of macOS, the settings window
│   │           ├── clipboard.rs  # Clipboard and the primary selection of Linux through the platform commands with their time limit, the thread that runs copies, pastes, and OSC 52 writes and queries in order
│   │           ├── control/      # Control socket
│   │           │   ├── mod.rs    # Calls, start and end of the socket
│   │           │   ├── gate.rs   # Check of every request against control.scope, the tabs that a scope shows
│   │           │   ├── history.rs # Lines of dartel history, the time of a command in UTC
│   │           │   ├── link.rs   # Listener and request threads, the lines of list, the visible rows, the selected text, the output of a command, the PNG of screenshot, the keys and the paste of send
│   │           │   ├── run.rs    # Link::run, the check of the input line, the typed bytes, and the report of the command
│   │           │   ├── stats.rs  # Link::stats, the lines of dartel stats for each second
│   │           │   └── wait.rs   # Link::wait, the end of a command, a text, a pause of the output, a password prompt, and the timeout
│   │           ├── crash.rs      # Panic hook that appends a report to crash.log, the path of that file
│   │           ├── help.rs       # Overview, the version line, and the help of config, shell, icat, show-key, record, clipboard, mux, key, and serve
│   │           ├── hosting.rs    # Start and stop of the remote host from the window on the dartel-host thread, the outcome and its notice
│   │           ├── input/        # Key event to byte sequence encoding
│   │           │   ├── mod.rs    # Choice of the encoding, Meta of a key, bytes of a paste, escaped paths of dropped files
│   │           │   ├── kitty.rs  # Stroke of the kitty keyboard protocol from a key event
│   │           │   ├── legacy.rs # Encoding without the protocol
│   │           │   └── press.rs  # Bytes of a key named by a Shortcut, for dartel send --keys and the arrow keys of a click on a prompt, the symbols of a US keyboard
│   │           ├── load.rs       # Times of the reader threads, the frames, the keys, and the event loop for each second, measured only while dartel stats runs
│   │           ├── menu.rs       # macOS menu bar, one item per action, and the context menu at the pointer
│   │           ├── opener.rs     # Links and paths through the platform opener, local paths of file URLs
│   │           ├── output.rs     # Bytes of the last output, their file without a name, the dartel-output thread that writes it, and the text of a request
│   │           ├── processes.rs  # CPU time and memory of every process from /proc on Linux and ps on macOS, their sums for Dartel, each tab, and the rest
│   │           ├── reload.rs     # Reload socket and its listener thread, the connections after a load or a settings change
│   │           ├── secure.rs     # Secure Input of macOS through Carbon, held while Dartel is active, macOS only
│   │           ├── session.rs    # Reader and writer threads around the PTY or the connection of a remote session, the choice of a remote session, the Alive of a remote session, handles for the control socket, the marks of a session that the socket opened or typed into, the check of a running command that sessions and handles share, OSC 52 jobs sent after each read, the end of a session whose reader thread panics, the end of the command that runs when a session ends
│   │           ├── settings/     # Settings window
│   │           │   ├── mod.rs    # Window, events, redraw
│   │           │   ├── sections.rs # Controls of each section, the error and warnings at the bottom
│   │           │   ├── text.rs   # Caret of a text field, its moves over characters and words, pasted lines
│   │           │   └── ui.rs     # Layout, input, focus, popups, and the controls of the settings window
│   │           ├── skill.rs      # Export of the embedded Claude Code skill to the home directory
│   │           └── words.rs      # English and Japanese strings, the text of a warning in either language
│   ├── image/                # Image types, one crate per format, and the sender of the icat subcommand
│   │   ├── core/                 # dartel-image, the image and animation types, scaling on the threads of hc_internal::par
│   │   │   ├── src/
│   │   │   │   ├── lib.rs        # Image and its constructors, the frame and animation types
│   │   │   │   └── scale.rs      # Crop, scale, and premultiply, scale with straight alpha, both a line at a time on several threads
│   │   │   └── tests/
│   │   │       ├── image_test.rs
│   │   │       └── scale_test.rs
│   │   ├── codec/                # Decoders and the PNG encoder, one crate per format, each depends on dartel-image
│   │   │   ├── gif/                  # dartel-gif
│   │   │   │   ├── src/
│   │   │   │   │   ├── lib.rs        # Size from the header, extensions, the frames of an animation one screen at a time
│   │   │   │   │   ├── draw.rs       # One frame onto the screen, interlacing, palette lookup
│   │   │   │   │   ├── lzw.rs        # LZW expansion
│   │   │   │   │   └── reader.rs     # Sub-blocks and color tables
│   │   │   │   └── tests/
│   │   │   │       └── gif_test.rs
│   │   │   ├── jpeg/                 # dartel-jpeg
│   │   │   │   ├── src/
│   │   │   │   │   ├── lib.rs        # Marker loop, size from the headers, decode with a side limit
│   │   │   │   │   ├── coefficients.rs # Zigzag order, the sequential scan and the four progressive scans of a block
│   │   │   │   │   ├── decoder.rs    # Scans of a frame, MCU rows, the coefficients kept for the last scan
│   │   │   │   │   ├── frame.rs      # Frame header, components, the walk over the blocks of a scan
│   │   │   │   │   ├── huffman.rs    # Huffman table with its lookahead and paired lookups
│   │   │   │   │   ├── idct.rs       # Inverse DCT
│   │   │   │   │   ├── orient.rs     # Exif orientation and the turn of the pixels
│   │   │   │   │   ├── output.rs     # Color spaces and the conversion of finished bands to RGBA
│   │   │   │   │   ├── reader.rs     # Bit reader over entropy-coded bytes without stuffed zeros
│   │   │   │   │   ├── tables.rs     # Huffman tables, quantization tables, and the restart interval of a file
│   │   │   │   │   └── upsample.rs   # Chroma upsampling with the triangle filter
│   │   │   │   └── tests/
│   │   │   │       └── jpeg_test.rs
│   │   │   ├── png/                  # dartel-png, depends on hc-internal
│   │   │   │   ├── src/
│   │   │   │   │   └── lib.rs        # PNG decoder with a side limit, size from the header, PNG encoder
│   │   │   │   └── tests/
│   │   │   │       └── png_test.rs
│   │   │   ├── sixel/                # dartel-sixel
│   │   │   │   ├── src/
│   │   │   │   │   └── lib.rs        # Sixel decoder
│   │   │   │   └── tests/
│   │   │   │       └── sixel_test.rs
│   │   │   └── webp/                 # dartel-webp, WebP decoder with a side limit
│   │   │       ├── src/
│   │   │       │   ├── lib.rs        # RIFF chunks, size from the headers, the frames of an animation one canvas at a time
│   │   │       │   ├── alpha.rs      # Alpha plane beside a lossy frame and its filters
│   │   │       │   ├── filter.rs     # Loop filters of a lossy frame
│   │   │       │   ├── lossless/     # Lossless frame
│   │   │       │   │   ├── mod.rs    # Image stream with its transforms and sub-images, size from the header
│   │   │       │   │   ├── bits.rs   # Bit reader
│   │   │       │   │   ├── code.rs   # Prefix code tables and code groups
│   │   │       │   │   ├── entropy.rs # Pixel loop, color cache, backward references
│   │   │       │   │   └── transform.rs # Predictor, color, subtract green, and palette transforms
│   │   │       │   ├── lossy/        # Lossy frame
│   │   │       │   │   ├── mod.rs    # Frame and its types, size from the header, the loop over the macroblocks
│   │   │       │   │   ├── boolean.rs # Boolean decoder
│   │   │       │   │   ├── header.rs # Frame header, quantizers, filter strengths
│   │   │       │   │   ├── modes.rs  # Prediction modes of a macroblock
│   │   │       │   │   ├── reconstruct.rs # Prediction and inverse transform of a macroblock
│   │   │       │   │   └── residuals.rs # Coefficients of a macroblock
│   │   │       │   ├── predict.rs    # Prediction of a block from its neighbors and the inverse transforms
│   │   │       │   ├── tables.rs     # Quantizer steps and probabilities of a lossy frame
│   │   │       │   └── yuv.rs        # Chroma upsampling and conversion to RGBA
│   │   │       └── tests/
│   │   │           └── webp_test.rs
│   │   └── icat/                 # dartel-icat, image files as kitty graphics commands, Unix only
│   │       ├── src/
│   │       │   ├── lib.rs        # Window size of a terminal, choice between the PNG as it is and RGBA pixels, animation commands, chunked escape codes
│   │       │   └── spool.rs      # Large images in temporary files, and the probe file that tells whether the terminal opens them
│   │       └── tests/
│   │           ├── icat_test.rs
│   │           └── spool_test.rs
│   ├── terminal/             # Parser, terminal state, colors, search, character widths, and the PTY
│   │   ├── vt/                   # dartel-vt, the VT parser, depends on hc-internal
│   │   │   ├── src/
│   │   │   │   ├── lib.rs        # Perform trait, Parser, Parser::advance, and Parser::advance_until_paused
│   │   │   │   ├── ground.rs     # Fast paths for printable runs, CSI sequences, and UTF-8
│   │   │   │   ├── machine.rs    # State machine that takes one byte at a time, ESC, CSI, and DCS dispatch
│   │   │   │   ├── strings.rs    # OSC, DCS, and APC strings
│   │   │   │   ├── params.rs     # CSI parameters and subparameters
│   │   │   │   └── scan/         # Length of the leading printable ASCII run
│   │   │   │       ├── mod.rs    # Picks the implementation by target feature
│   │   │   │       ├── neon.rs   # aarch64
│   │   │   │       ├── scalar.rs # Fallback and reference behavior
│   │   │   │       └── sse2.rs   # x86_64
│   │   │   └── tests/
│   │   │       ├── scan_test.rs
│   │   │       └── vt_test.rs
│   │   ├── search/               # dartel-search, search over the pieces of a text, depends on hc-internal
│   │   │   ├── src/
│   │   │   │   └── lib.rs        # Literal and regex queries, parallel scan, URL detection
│   │   │   └── tests/
│   │   │       └── search_test.rs
│   │   ├── term/                 # dartel-term, the terminal state
│   │   │   ├── benches/
│   │   │   │   └── throughput.rs # Parser and grid throughput over generated input
│   │   │   ├── src/
│   │   │   │   ├── lib.rs        # Term, cursor view, damage, public accessors
│   │   │   │   ├── cell.rs       # 8-byte cell
│   │   │   │   ├── charset.rs    # DEC special graphics
│   │   │   │   ├── commands.rs   # Command and Term::commands, the list of the commands that ran, Term::end_command
│   │   │   │   ├── find/         # Reading of the screen and the scrollback
│   │   │   │   │   ├── mod.rs    # Point, Span, Fresh, Selection, Target
│   │   │   │   │   ├── finder.rs # Finder, the matches of a search and the current one, Term::follow
│   │   │   │   │   ├── fresh.rs  # Term::position and Term::since, the lines written after a position for dartel read --since
│   │   │   │   │   ├── link.rs   # Words, lines, link targets, path candidates
│   │   │   │   │   ├── prompt.rs # Prompt rows, command output, command lines
│   │   │   │   │   ├── stream.rs # The text that Finder searches, the shared text of packed blocks and a copy of the rows after them
│   │   │   │   │   ├── text.rs   # Term::search, text extraction, the output of a command by its number
│   │   │   │   │   └── watch.rs  # Seen, Term::seen and Term::watch, the text that dartel wait --text looks for
│   │   │   │   ├── graphics/     # Images
│   │   │   │   │   ├── mod.rs    # Picture, Tile, Command, Animation, Graphics, and their limits
│   │   │   │   │   ├── animation.rs # Animation control and the frame that is due
│   │   │   │   │   ├── command.rs # Kitty graphics command parsing, chunks, replies
│   │   │   │   │   ├── decode.rs # Decode and Decoded, the image work that runs without the Term lock
│   │   │   │   │   ├── delete.rs # Deletion of images and placements
│   │   │   │   │   ├── frames.rs # Animation frames and their composition
│   │   │   │   │   ├── inline.rs # iTerm2 inline images, their arguments and size, multipart files
│   │   │   │   │   ├── place.rs  # Placements, virtual placements, Sixel placement, tiles on rows
│   │   │   │   │   ├── relative.rs # Relative placements, their parents, and their tiles on the screen
│   │   │   │   │   ├── store.rs  # Stored images, their ids, and the quota
│   │   │   │   │   └── transmit.rs # Image data of a transmission
│   │   │   │   ├── grid.rs       # Rows, scrollback, scrolling, resize, reflow of the view and later of the older rows, scrolled rows since a stamp, epochs of the rows
│   │   │   │   ├── history/      # Packed rows of a scrollback over 10,000 lines or without output
│   │   │   │   │   ├── mod.rs    # History, its blocks, the rows that leave it, the rewrap of packed rows
│   │   │   │   │   ├── block.rs  # Block and Open, text and style runs of up to 512 rows, the packing of a row
│   │   │   │   │   ├── line.rs   # Line, a row of the ring or a packed one, and the cells of a packed row
│   │   │   │   │   └── strip.rs  # Strip, a logical line that is cut at a new width without cells
│   │   │   │   ├── json.rs       # Term::screen_json, the screen as JSON for dartel read --json
│   │   │   │   ├── links.rs      # URIs of OSC 8 links, their ids, and the ids that a release keeps
│   │   │   │   ├── modes.rs      # Terminal mode flags
│   │   │   │   ├── osc.rs        # OSC title, palette, clipboard write and query, directory, link, notification, progress, shell mark, and iTerm2 image sequences
│   │   │   │   ├── perform.rs    # Perform implementation, CSI, ESC, DCS, and APC dispatch
│   │   │   │   ├── placeholder.rs # Unicode placeholder character, row and column diacritics, cell resolution
│   │   │   │   ├── replay.rs     # Marks of the start and end of an output, Replay that turns its bytes into text, the cut
│   │   │   │   ├── request.rs    # Answers to XTGETTCAP and DECRQSS, the table of capabilities
│   │   │   │   ├── row/          # One row of cells
│   │   │   │   │   ├── mod.rs    # Row, Extras, flags, cells, shell marks
│   │   │   │   │   ├── edit.rs   # Row edits, wide characters, release of a range
│   │   │   │   │   └── extras.rs # Combining marks, image tiles, the number and the command line of an output row
│   │   │   │   ├── screen/       # Term methods that change the screen
│   │   │   │   │   ├── mod.rs    # Pen style, style interning, damage of a line
│   │   │   │   │   ├── cursor.rs # Linefeed, tabs, cursor movement, saved cursor
│   │   │   │   │   ├── edit.rs   # Scrolling, insert, delete, erase, scroll region
│   │   │   │   │   ├── reset.rs  # Alternate screen, soft reset, reset
│   │   │   │   │   └── write.rs  # Writing of ASCII runs and characters, wrap, repeat
│   │   │   │   ├── sgr.rs        # SGR attributes and colors, the SGR code of each attribute
│   │   │   │   ├── snapshot.rs   # Term::snapshot, the bytes that rebuild the state in a new Term
│   │   │   │   ├── style.rs      # Style interning
│   │   │   │   └── trace.rs      # Term::input_line and the trace that captures the output of one command for dartel run
│   │   │   └── tests/
│   │   │       ├── commands_test.rs # Term::commands, their command lines, durations, and output
│   │   │       ├── find_test.rs  # Term::search, Finder, words, link targets, prompt rows
│   │   │       ├── fresh_test.rs # Term::position and Term::since
│   │   │       ├── graphics_test.rs
│   │   │       ├── history_test.rs # Rows, search, rewrap, and snapshot of a packed scrollback
│   │   │       ├── json_test.rs  # Term::screen_json, its cursor, rows, runs, and colors
│   │   │       ├── replay_test.rs # Term::take_mark, Replay, Term::output_after_cut
│   │   │       ├── snapshot_test.rs # Term::snapshot fed into a new Term
│   │   │       ├── term_test.rs
│   │   │       ├── trace_test.rs # Term::input_line and the trace, with the bytes that zsh, bash, and fish print
│   │   │       └── watch_test.rs # Term::seen and Term::watch
│   │   ├── color/                # dartel-color, the colors of the terminal and the settings, no dependency
│   │   │   └── src/
│   │   │       └── lib.rs        # Rgb, its hex and rgb: parsing and contrast ratio, Color, Palette, xterm 256-color table
│   │   ├── keys/                 # dartel-keys, no dependency
│   │   │   ├── src/
│   │   │   │   └── lib.rs        # Kitty keyboard protocol encoder
│   │   │   └── tests/
│   │   │       └── keys_test.rs
│   │   ├── width/                # dartel-width, the cell width of a character, no dependency
│   │   │   ├── src/
│   │   │   │   ├── lib.rs        # width and width_cjk, the lookup through the tables
│   │   │   │   └── tables.rs     # Leaf index of each block of 128 code points for both widths, and the leaves of 2-bit widths
│   │   │   └── tests/
│   │   │       └── width_test.rs
│   │   └── pty/                  # dartel-pty, Unix only
│   │       ├── src/
│   │       │   ├── lib.rs        # PTY allocation, login shell or program and its DARTEL_BIN, DARTEL_SESSION, DARTEL_SOCKET, and the LANG of the language or a UTF-8 LANG on macOS, spawn with a fork, the /bin/sh that reports a program that cannot start, the shell named by SHELL, window size of a terminal and its change, resize, hangup, foreground job check and kill, Foreground that checks the job through a copy of the master, exit status of the shell without reaping it, host name
│   │       │   └── starter.rs    # Starter, which hands a program to the dartel-start or the mode of the executable that waits, starts a dartel-start of its own on Linux, or falls back to the fork of spawn, prepare and prepare_next, which keep a helper waiting for the next program, the PTY that is opened while the helper loads and passed to it over the socket, start, which takes the terminal, sets the session, reads the request, and becomes the program, or /bin/sh for a script without an interpreter line, spawn that returns the error of a program and begin that leaves it in the PTY
│   │       └── tests/
│   │           ├── pty_test.rs
│   │           └── starter_test.rs
│   └── tools/                # Crates of subcommands that talk to the terminal they run in
│       ├── tty/                  # dartel-tty, Unix only
│       │   ├── src/
│       │   │   └── lib.rs        # Controlling terminal, raw mode guard that restores the saved attributes, reads with an optional timeout
│       │   └── tests/
│       │       └── tty_test.rs
│       ├── showkey/              # dartel-showkey, the show-key subcommand, depends on dartel-tty, Unix only
│       │   ├── src/
│       │   │   └── lib.rs        # Readable form of the bytes of one read, exit keys, kitty keyboard flags, the loop and its start
│       │   └── tests/
│       │       └── showkey_test.rs
│       ├── clipboard/            # dartel-clipboard, the clipboard subcommand, depends on dartel-tty, dartel-vt, and hc-internal, Unix only
│       │   ├── src/
│       │   │   └── lib.rs        # OSC 52 sequence of standard input, its limit and UTF-8 check, the query, the scan of the answer, the copy and paste runs
│       │   └── tests/
│       │       └── clipboard_test.rs
│       ├── grep/                 # dartel-grep, the grep subcommand, recursive search with file links, depends on hc-internal
│       │   ├── src/
│       │   │   └── lib.rs        # Arguments, help, parallel walk, search, output with OSC 8 links on a terminal, exit status
│       │   └── tests/
│       │       └── grep_test.rs
│       ├── mux/                  # dartel-mux, the mux subcommand, depends on dartel-pty, dartel-term, dartel-tty, dartel-vt, dartel-width, and hc-internal, Unix only
│       │   ├── src/
│       │   │   ├── lib.rs        # Arguments, errors, the socket in the directory of the state file, the probe and the start of the server, the commands that ask the server once, and the session that a terminal shows
│       │   │   ├── main.rs       # The dartel-mux command of cargo install dartel-mux, with the state directory from the environment, a fixed scrollback, and its own name in the help and the errors
│       │   │   ├── client.rs     # Raw mode and the alternate screen of the terminal that shows a session, the thread that sends keys and size changes, the screen writes, and the end
│       │   │   ├── control.rs    # Options of open, read, send, and wait, and the choice of the help text
│       │   │   ├── help.rs       # Help texts of the mux subcommand and of open, read, send, and wait
│       │   │   ├── keys.rs       # Ctrl+B and the next key as a command, kitty Ctrl+B, the border keys that repeat, bracketed paste, mouse reports between keys, and the keys of scroll mode
│       │   │   ├── layout.rs     # Tree of panes split side by side or top and bottom with a share for each split, their areas and borders, the move of a border, equal shares, the swap of two panes, and the pane across a border or at a position
│       │   │   ├── mouse.rs      # SGR mouse reports of the terminal, what each one does, and the report for a program in a pane
│       │   │   ├── pane.rs       # Shell in a pseudo terminal with its Term, Parser, and reader and writer threads, its text, and the rule that ends a wait
│       │   │   ├── screen.rs     # Frame of glyphs, links, and the cursor, the copy of a Term into an area, and the painter that sends the changed cells with synchronized output
│       │   │   ├── server.rs     # Socket, accept and connection threads, the event loop with sessions, windows, panes, and terminals, the status line, the borders, the mouse, the commands without a terminal, the waits, and the end with the last session
│       │   │   └── wire.rs       # Messages between a terminal and the server, their encoding and limit
│       │   └── tests/
│       │       ├── keys_test.rs
│       │       ├── layout_test.rs
│       │       ├── mouse_test.rs
│       │       ├── mux_test.rs
│       │       ├── screen_test.rs
│       │       ├── server_test.rs
│       │       └── wire_test.rs
│       ├── find/                 # dartel-find, the find subcommand, the find and fd command lines of hfd, depends on hc-internal
│       │   ├── src/
│       │   │   └── lib.rs        # The run of the hfd command lines under the name dartel find, with a bare first word as the pattern
│       │   └── tests/
│       │       └── find_test.rs
│       └── record/               # dartel-record, the record and replay subcommands, depends on dartel-pty, dartel-tty, and hc-internal, Unix only
│           ├── src/
│           │   ├── lib.rs        # Errors, arguments, helps of record and replay, start and end of a recording, the exit status, replay of a file
│           │   ├── cast.rs       # asciicast v2 header and event lines, JSON string encoding, characters split between reads
│           │   ├── play.rs       # Pauses of a replay with the speed and the idle limit
│           │   ├── reader.rs     # Recording from asciicast v2 lines, skipped events, refusals with the line number
│           │   └── relay.rs      # Relay between the terminal, the pseudo terminal, and the recording, resize events, the thread for the keys that the end does not wait for
│           └── tests/
│               ├── cast_test.rs
│               ├── play_test.rs
│               ├── reader_test.rs
│               ├── record_test.rs
│               └── relay_test.rs
├── docs/
│   ├── architecture.md       # Crates and modules, index of the design notes
│   ├── architecture/         # Design notes with diagrams, one file per topic
│   ├── claude/               # Parts of CLAUDE.md, each read for one kind of work
│   └── readme/               # User documentation, one file per topic
├── fuzz/                     # dartel-fuzz, a Cargo workspace of its own with the cargo-fuzz targets
│   ├── Cargo.toml            # The package, libfuzzer-sys, the crates the targets reach by path, one [[bin]] per target
│   ├── Cargo.lock            # Lock file of the fuzz workspace, with the versions of the root Cargo.lock
│   ├── corpus/               # Seed inputs, one directory per target
│   └── fuzz_targets/
│       ├── vt_term.rs        # Parser::advance into a Term, a resize between the two halves of the stream
│       ├── png_decode.rs     # size and decode_within of dartel-png
│       ├── gif_decode.rs     # size, decode, and the first 16 frames of dartel-gif
│       ├── jpeg_decode.rs    # size and decode of dartel-jpeg
│       ├── webp_decode.rs    # size, decode, and the first 16 frames of dartel-webp
│       ├── sixel_decode.rs   # decode of dartel-sixel with or without a backdrop
│       └── remote_frame.rs   # read and write of the frames of dartel-remote
├── .clusterfuzzlite/
│   ├── Dockerfile            # Build image of ClusterFuzzLite with the repository in $SRC/dartel
│   ├── build.sh              # cargo fuzz build, the binaries and the seed corpus zips in $OUT
│   └── project.yaml          # Language and project of ClusterFuzzLite
└── .github/
    ├── bench/
    │   ├── compare.py        # Runs a benchmark of the base and of the head in turn and prints the best of each
    │   └── remote/           # remote-bench, a program outside the workspace that times the transport of dartel-remote over loopback TCP
    ├── dependabot.yml        # Weekly cargo and GitHub Actions updates
    ├── ISSUE_TEMPLATE/       # Bug report and feature request forms
    ├── PULL_REQUEST_TEMPLATE.md
    └── workflows/
        ├── bench.yml         # Timings of the parser, the grid, Scene::compose, and the transport of dartel-remote on macOS when the benchmark label is put on a pull request
        ├── cflite_batch.yml  # ClusterFuzzLite batch fuzzing every 6 hours
        ├── cflite_cron.yml   # ClusterFuzzLite pruning and coverage once a day
        ├── cflite_pr.yml     # ClusterFuzzLite fuzzing of the code a pull request changes
        ├── codeql.yml        # CodeQL for Rust and workflow files
        ├── pr-body.yml       # Removes the attribution lines from the body of a pull request
        ├── publish.yml       # Uploads dartel-mux and the 13 crates it depends on to crates.io on a version tag
        ├── release.yml       # Packaged builds, the signed Dartel.app, and release notes on a version tag
        └── static-check.yml  # Build, test, format check, clippy
```
