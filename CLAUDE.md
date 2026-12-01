# CLAUDE.md - AI Assistant Guide for Dartel

## Project Overview

Dartel is a terminal emulator written in Rust. Apple Silicon macOS is the
first target and x86_64 Linux is the second. Windows is out of scope.
Throughput is the main design goal, and the parser, the grid, and the renderer
are written for it.

`docs/architecture.md` explains the threads, the data structures, and the
rendering path with diagrams. Read it before changing how data flows, and
update it in the same change.

## Codebase Structure

```tree
Dartel/
├── Cargo.toml                # Workspace manifest, pinned dependencies, lint table
├── rustfmt.toml              # Formatting options that stable rustfmt accepts
├── .mergify.yml              # Merge protection and merge queue rules
├── crates/
│   ├── dartel-vt/            # VT parser, depends on memchr and hc-internal
│   │   ├── src/
│   │   │   ├── lib.rs        # Parser state machine and the Perform trait
│   │   │   ├── params.rs     # CSI parameters and subparameters
│   │   │   └── scan/         # Length of the leading printable ASCII run
│   │   │       ├── mod.rs    # Picks the implementation by target feature
│   │   │       ├── neon.rs   # aarch64
│   │   │       ├── scalar.rs # Fallback and reference behavior
│   │   │       └── sse2.rs   # x86_64
│   │   └── tests/
│   │       ├── scan_test.rs
│   │       └── vt_test.rs
│   ├── dartel-search/        # Search over a byte buffer, depends on hc-internal
│   │   ├── src/
│   │   │   └── lib.rs        # Literal and regex queries, parallel scan, URL detection
│   │   └── tests/
│   │       └── search_test.rs
│   ├── dartel-icat/          # Image files as kitty graphics commands, Unix only
│   │   ├── src/
│   │   │   └── lib.rs        # Window size of a terminal, choice between the PNG as it is and shrunk RGBA pixels, chunked escape codes
│   │   └── tests/
│   │       └── icat_test.rs
│   ├── dartel-image/         # Image decoders, no dependency
│   │   ├── src/
│   │   │   ├── lib.rs        # Image and its constructors
│   │   │   ├── base64.rs     # Base64 decoder and encoder
│   │   │   ├── inflate.rs    # Deflate and zlib decoder
│   │   │   ├── png.rs        # PNG decoder with a side limit, size from the header
│   │   │   ├── scale.rs      # Crop, scale, and premultiply, scale with straight alpha
│   │   │   └── sixel.rs      # Sixel decoder
│   │   └── tests/
│   │       ├── base64_test.rs
│   │       ├── image_test.rs
│   │       ├── inflate_test.rs
│   │       ├── png_test.rs
│   │       ├── scale_test.rs
│   │       └── sixel_test.rs
│   ├── dartel-term/          # Terminal state
│   │   ├── benches/
│   │   │   └── throughput.rs # Parser and grid throughput over generated input
│   │   ├── src/
│   │   │   ├── lib.rs        # Term, cursor view, damage, public accessors
│   │   │   ├── cell.rs       # 8-byte cell
│   │   │   ├── charset.rs    # DEC special graphics
│   │   │   ├── color.rs      # Rgb, Color, Palette, xterm 256-color table
│   │   │   ├── find.rs       # Scrollback search, text extraction, words, link targets, prompt rows
│   │   │   ├── graphics.rs   # Kitty graphics commands, animation, and virtual placements, Sixel placement, pictures and tiles
│   │   │   ├── grid.rs       # Rows, scrollback, scrolling, resize, reflow
│   │   │   ├── keys.rs       # Kitty keyboard protocol encoder
│   │   │   ├── modes.rs      # Terminal mode flags
│   │   │   ├── osc.rs        # OSC title, palette, clipboard, directory, link, notification, progress, and shell mark sequences
│   │   │   ├── perform.rs    # Perform implementation, CSI, ESC, DCS, and APC dispatch
│   │   │   ├── placeholder.rs # Unicode placeholder character, row and column diacritics, cell resolution
│   │   │   ├── row.rs        # Row edits, wide characters, combining marks, shell marks, image tiles
│   │   │   ├── screen.rs     # Writing, cursor movement, erase, alternate screen
│   │   │   ├── sgr.rs        # SGR attributes and colors
│   │   │   └── style.rs      # Style interning
│   │   └── tests/
│   │       ├── find_test.rs  # Term::search, words, link targets, prompt rows
│   │       ├── graphics_test.rs
│   │       ├── keys_test.rs
│   │       └── term_test.rs
│   ├── dartel-pty/           # Unix only
│   │   ├── src/
│   │   │   └── lib.rs        # PTY allocation, login shell spawn with DARTEL_BIN, DARTEL_SESSION, DARTEL_SOCKET, and a UTF-8 LANG on macOS, resize, hangup, host name
│   │   └── tests/
│   │       └── pty_test.rs
│   ├── dartel-config/        # Settings
│   │   ├── src/
│   │   │   ├── lib.rs        # Config, language, shortcuts, TOML and state codecs, one-key edits, locations, save, load
│   │   │   └── toml.rs       # TOML parser
│   │   └── tests/
│   │       ├── config_test.rs
│   │       └── toml_test.rs
│   ├── dartel-render/        # GPU renderer
│   │   ├── benches/
│   │   │   └── compose.rs    # Time of one Scene::compose call over generated screens
│   │   └── src/
│   │       ├── lib.rs        # Exports
│   │       ├── font.rs       # System font scan, font discovery, fallback, shaping, rasterization, font list
│   │       ├── form.rs       # egui painter and fonts of the settings window
│   │       ├── gpu.rs        # wgpu surface, glyph atlas, picture textures, draw calls
│   │       ├── scene.rs      # Rows to quads, glyph cache, ligatures, emoji sequences, drawn box and block glyphs, pictures, overlays, command palette, tab bar, tab state dots, progress lines
│   │       └── shader.wgsl   # Vertex and fragment shader
│   └── dartel/               # Binary crate
│       ├── macos/
│       │   ├── Info.plist    # Bundle metadata for Dartel.app
│       │   ├── icon.png      # 1024 px rendering of icon.svg, source of Dartel.icns
│       │   └── icon.svg      # Application icon drawing
│       ├── shell/            # Shell integration scripts embedded in the binary
│       │   ├── dartel.bash   # PROMPT_COMMAND and PS0 hooks
│       │   ├── dartel.fish   # fish_prompt and fish_preexec handlers, command line in OSC 133 C
│       │   └── dartel.zsh    # precmd and preexec hooks, command line in OSC 133 C
│       └── src/
│           ├── main.rs       # config, shell, icat, and control subcommands, font scan and event loop start
│           ├── app.rs        # winit handler, windows, tabs, selection, prompts, shortcuts, control calls
│           ├── clipboard.rs  # Clipboard through the platform commands
│           ├── control.rs    # Control socket, its listener and request threads, wire format
│           ├── crash.rs      # Panic hook that appends a report to crash.log
│           ├── input.rs      # Key event to byte sequence encoding, escaped paths of dropped files
│           ├── menu.rs       # macOS menu bar, one item per action
│           ├── opener.rs     # Links and paths through the platform opener
│           ├── palette.rs    # Command palette record of use, filtering, and ranking, output line filter
│           ├── remote.rs     # list, read, send, open, and wait subcommands, socket discovery
│           ├── session.rs    # Reader and writer threads around the PTY, handles for the control socket
│           ├── settings.rs   # Settings window built with egui
│           └── words.rs      # English and Japanese strings
├── docs/
│   └── architecture.md       # Design notes with diagrams
└── .github/
    ├── dependabot.yml        # Weekly cargo and GitHub Actions updates
    ├── ISSUE_TEMPLATE/       # Bug report and feature request forms
    ├── PULL_REQUEST_TEMPLATE.md
    └── workflows/
        ├── codeql.yml        # CodeQL for Rust and workflow files
        ├── release.yml       # Release notes and packaged builds on a version tag
        └── static-check.yml  # Build, test, format check, clippy
```

## Development Commands

Build and test the workspace:

```sh
cargo build
cargo test
```

Format and lint. Clippy must pass with no warnings:

```sh
cargo fmt
cargo clippy --workspace --all-targets -- -D warnings
```

Run the terminal, or build the optimized binary:

```sh
cargo run -p dartel
cargo build --release -p dartel
```

Measure the throughput of the parser and the grid. The benchmark prints the
best and the median rate of each input in MiB/s. Arguments are optional and
take the form `key=value`: `size` is the MiB of each input, `lines` and `cols`
are the grid, `piece` is the bytes of one `Parser::advance` call, `runs` is the
number of repetitions, and `only` keeps the inputs whose name contains it:

```sh
cargo bench -p dartel-term --bench throughput
cargo bench -p dartel-term --bench throughput -- size=16 runs=3 only=sgr
```

Measure the time of one `Scene::compose` call. The benchmark fills a screen
with each input and prints the best and the median time in microseconds for
three frames: `full` rebuilds every line, `scroll` follows one new line, and
`idle` follows no change. It opens no window. `lines`, `cols`, `runs`, and
`only` work as above, and `frames` is the number of frames in one run:

```sh
cargo bench -p dartel-render --bench compose
cargo bench -p dartel-render --bench compose -- lines=50 cols=200 only=seq
```

Write the settings in use to a TOML file, or load a TOML file and keep it for
later starts:

```sh
cargo run -p dartel -- config save [FILE]
cargo run -p dartel -- config load [FILE]
```

Print the shell integration script for zsh, bash, or fish. A shell that
Dartel starts has `DARTEL_BIN` set to the Dartel executable, and the line in
its startup file runs this subcommand through that variable:

```sh
cargo run -p dartel -- shell zsh
cargo run -p dartel -- shell bash
cargo run -p dartel -- shell fish
```

Show PNG files in the terminal that runs the command. The command writes
kitty graphics commands to standard output and reads no reply:

```sh
cargo run -p dartel -- icat FILE...
```

Drive the tabs of a running Dartel through its control socket, which opens
only while `control.enabled` is on. A shell that Dartel starts has
`DARTEL_SESSION` set to its tab id and, while the socket is open,
`DARTEL_SOCKET` set to the socket path:

```sh
cargo run -p dartel -- list
cargo run -p dartel -- read ID [--lines N | --output]
cargo run -p dartel -- send ID [--enter] TEXT...
cargo run -p dartel -- open [--cwd DIR] [COMMAND...]
cargo run -p dartel -- wait ID [--timeout SECONDS]
```

## Toolchain

CI installs the newest stable toolchain on every run. A new stable release can
add clippy lints that fail the lint job, so update the local toolchain before
linting:

```sh
rustup update stable
```

Clippy can check the macOS target from Linux:

```sh
rustup target add aarch64-apple-darwin
cargo clippy --workspace --all-targets --target aarch64-apple-darwin -- -D warnings
```

Build and test for that target run on the macOS CI job.

## Code Conventions

- Source files carry no comments and no doc comments. Add one only when the
  maintainer asks for it.
- Do not suppress lints with `#[allow]` or `#[expect]`. Restructure the code
  until clippy pedantic passes. The workspace allow list lives in `Cargo.toml`.
- Pin every dependency to an exact version in `[workspace.dependencies]` and
  reference it from the crates with `workspace = true`.
- Pin every GitHub Action to a commit hash and write the release tag in a
  trailing comment, for example `actions/checkout@<hash> # v7.0.1`.
- Express platform differences with `cfg`, and keep the macOS and Linux
  variants of a constant or function next to each other.
- `unsafe` appears in five files: `scan/neon.rs` and `scan/sse2.rs` in
  `dartel-vt`, `lib.rs` in `dartel-pty`, and `gpu.rs` and `font.rs` in
  `dartel-render`. Keep new code safe.
- A library crate has no dependency on the window. `dartel-render` is the only
  library crate that depends on `wgpu` and `winit`.
- Code, tests, commit messages, and documentation are written in English.
- Commit messages follow Conventional Commits and are a single title line.

## Invariants

- `Cell` is 8 bytes, one `u64` whose zero value is the default cell. Do not
  add a field without measuring throughput.
- `Row::used` is an upper bound on the leading cells that differ from the
  default cell, and `Row::wide` is set once a wide character was written.
  Every method of `Row` that writes cells keeps both, because clearing a row,
  the check for a split wide character, and `Scene::compose_row` rely on
  them. `Scene::compose_row` reads no cell past `Row::used`.
- `Row` is 40 bytes. Combining marks, image tiles, and the command line of an
  output row live in `Extras` behind `Row::extras`, which is `None` unless
  the row holds one of them. A method that can empty them calls
  `Row::prune`, because `Row::release` takes the slow path for every row
  whose `extras` is set. Do not add a field without measuring throughput.
- `Grid` is a ring. `Grid::slot` maps a row index to its place in the `Vec`,
  and a method that changes the number of rows calls `Grid::settle` first.
- A change to `pen.style` is followed by `Term::restyle`, which makes the next
  character intern the style again.
- A wide character is a wide cell followed by a spacer cell. Row edits go
  through `Row::release`, which blanks the other half of a split wide
  character and drops combining marks in the edited range.
- Every change to visible content marks damage through `Term::touch` or
  `damage.full`. `Scene` rebuilds only damaged lines, so a missed mark leaves
  stale pixels.
- A linefeed that scrolls the whole screen moves the damage marks up with the
  rows and counts the rows in `Damage::shift` instead of setting
  `damage.full`, and `Scene` moves its cached lines by that count.
  `Term::reset_damage` follows every `Scene::compose`, because a shift that
  stays would move the cached lines twice. `Term::scroll_up` only reads
  `damage.full` while it is set, so measure throughput after changing it.
- A `StyleId` is an index into `StyleTable`, and ids change when the table is
  compacted. Nothing outside `Term` keeps a `StyleId` between frames.
- The reader thread parses into `Term` while it holds the mutex. Keep the work
  under that lock short and never block on I/O there. The request threads of
  the control socket lock it through a `Handle`, copy what they need, and
  unlock before they write to the socket.
- The UI thread never waits on the control socket. A request thread reaches
  `App` only by sending a `Call` on the channel and `Signal::Control`
  through the event loop proxy, and the `Call` carries the sender of its
  reply. `App::answer` clones handles and opens tabs and does nothing that
  waits. `Signal` stays `Copy`, so a new request that needs the windows adds
  a `Call` variant, not data in `Signal`.
- `App` holds a `Control` exactly while `Config::control` is on and the socket
  could be opened, and `App::steer` runs in `App::new` and after every
  `App::apply`. Dropping a `Control` connects to its own socket to wake the
  accept and then removes the file, so a `Control` is never replaced while
  another one lives at the same path. `App::finish` drops it before the event
  loop exits. `Common::socket` holds its path, which every new shell gets as
  `DARTEL_SOCKET`.
- `Term::intern` reaches `StyleTable` at offset 0 of `Term`. A new field of
  `Term` that rustc places first costs an instruction per call there, so
  compare the instruction counts of the parser benchmark in callgrind after
  adding one. That is why `Term::last_status` keeps an `Option<i32>`, which
  sorts after the table, and not an `Option<i64>`.
- The NEON and SSE2 implementations of `scan::printable_run` return the same
  value as the scalar one for every input.
- Every tab is resized with the window, and `Scene::invalidate` runs when the
  active tab changes, because `Scene` caches the rows of one `Term`.
- `View::labels` and `View::states` hold one entry per tab, and
  `View::arrange` rebuilds both after a tab opens or closes, because
  `View::wake` indexes them by the position of the tab.
- `App` holds one `View` per window, and each `View` owns its window, `Gpu`,
  `Scene`, and tabs. Session ids come from one counter in the `Common` that
  `App` shares with every `View`, so an id names one session in the whole
  process, and the control socket names tabs by these ids.
  `Signal::Wake` and `Signal::Exit` reach the `View` that holds the session,
  and a `WindowEvent` reaches the `View` whose window has its `WindowId`. A
  `View` asks `App` for work on other windows through `View::request`.
- An image is one `Picture` cut into `Tile`s that live in the rows it covers.
  `Row::reset` drops every tile, `Row::clear` keeps the tiles of the kitty
  protocol, and `Row::release` cuts the written cells out of Sixel tiles. A new
  way to blank a row picks one of the three.
- A `Picture` holds premultiplied RGBA. Its serial number orders the pictures
  of one `Term` and repeats across tabs, so `Gpu` keys textures by the address
  of the `Arc<Picture>`. The pixels of a `Picture` never change. A frame change
  of an animation builds a new `Picture` with the serial number of the old one
  and swaps it into the tiles, so `Gpu` uploads it as a new texture.
- `dartel_icat::render` reads no reply, so every command it writes carries
  `q=2`. It sends a PNG as it is while both sides are at most `MAX_SIDE`, with
  `c` set to the columns of the window when the image is wider, and otherwise
  decodes it with `png::decode_within`, shrinks it with `Image::scaled`, and
  sends RGBA pixels. It ends with a newline only when the image stops short
  of the last column, because the terminal moves the cursor to the next line
  itself when a placement reaches that column. A new format adds its size
  reader and its decoder to `dartel-image` and takes the RGBA path.
- A virtual placement of a Unicode placeholder holds its `Picture` in
  `Graphics::virtuals` and puts no tile on a row. The U+10EEEE cells that show
  it are text, and `Row::combine` stores their marks without setting the
  marked flag, so neither `Scene::compose_row` nor text extraction reads
  them. `Scene::compose` adds their tiles after `compose_rows` for the lines
  it rebuilt, through `Term::placeholder_tiles`, so a change to virtual
  placements sets `damage.full`. Keep placeholder checks out of
  `Scene::compose_row` and the write paths.
- `Term` has no clock. `Term::animate` takes the time, shows the frames that
  are due, and returns the next deadline only for a running animation with a
  tile on the screen. It returns at once when no image has animation state,
  and the window calls it for the active tab on every frame. The 15 second
  timeout of a progress line lives in `View` for the same reason, and
  `Term::take_progress_change` reports every `OSC 9 ; 4` so that a repeated
  value renews it.
- The counts in `Scene::layers` add up to the length of `Scene::quads`. The
  texture rectangle of a `Quad` has a size, and a size of zero means a solid
  quad. A frame can have no quad, such as a cleared screen with a hidden
  cursor, and `Gpu::draw` then only clears the surface, because wgpu panics
  when `set_vertex_buffer` gets an empty slice.
- `Scene::compose` takes no `Gpu`. The pixels of a new glyph wait in `Scene`,
  and `Scene::flush` uploads them to the atlas. The window calls it after
  `Scene::compose` and before `Gpu::draw`, because a glyph that was not
  uploaded draws as an empty rectangle.
- Box drawing characters, block elements, and Powerline arrows are drawn by
  `Scene::rasterize` as masks of one cell, and `Scene::compose_row` draws
  them as ordinary cached glyphs. A horizontal line of one weight sits on the
  same rows in every character, and a vertical line on the same columns, so a
  new character draws its arms through `draw_arms` and the `ARMS` table.
- The TOML file is parsed only by `dartel_config::load`. Start-up reads the
  state file through `Config::decode`. The settings window checks a shortcut
  through `Config::with`, which runs a one-key TOML document through the
  section functions of `from_toml`, so the window and a load reject the same
  shortcuts with the same message. A change to the fields of `Config` changes
  the layout of the state file, so change the last byte of `MAGIC` with it.
- The settings window edits `Settings::draft` and hands it to `App` only when
  no control is being dragged. `App::adopt` keeps the state file and runs
  `App::apply`, the path of a load, so every window, the menu bar, and the
  settings window get the same `Config`. A string that a window shows goes in
  `Words` in both languages, except error messages, which stay in English,
  and the titles of the macOS menus, which live in `menu.rs`. `Form::draw`
  drains the texture deltas of egui on every path, because egui panics on a
  dropped delta that still holds entries.
- `Config::font_fallback` holds at most 16 names of 1 to 255 bytes, because
  the state file stores the count and each length in one byte. `from_toml`
  and `decode` reject anything else.
- `Fonts::discover` runs only for a character that the glyph cache and
  `Fonts::fallbacks` do not hold, and `Fonts::preferred` holds the face ids of
  `font.fallback` resolved once in `Fonts::new`. Keep fallback work off the
  cached paths of `Scene::compose_row` and `Fonts::rasterize`. For a
  character that takes one cell, `Fonts::discover` takes a face without a
  `COLR`, `sbix`, or `CBDT` table when any candidate has the character, and a
  color face only when none does, because Claude Code and other programs print
  symbols such as U+23FA and U+26A0 for their text form. `Scene::rasterize` is
  `#[cold]`, so `Scene::glyph` inlines into `Scene::compose_rows` with only
  its cache lookup, and fallback and presentation work never costs the cached
  path.
- `Library::load` scans the system font directories. `main` starts it on the
  `dartel-fonts` thread before it builds the event loop, and `View::new` joins
  the thread after the window exists. Keep the scan off the UI thread between
  the start of the process and the first frame.
- `crash::install` runs before `run` starts any thread, so a panic on any
  thread of the window appends its message, location, thread name, and
  backtrace to `crash.log` next to the state file, and then the previous hook
  prints the message. The hook works only while a thread panics, so it costs
  nothing on the hot paths.
- On macOS, `App::resumed` installs the menu bar of `menu::Bar`, and
  `Bar::bind` gives each item the shortcut of its action from `Config::keys`,
  again after every load. A menu item sends `Signal::Menu` through the event
  loop proxy, and `App::command` runs `View::perform` on the focused window,
  the same function a key press reaches through `View::shortcut`. A key that
  matches a menu item never reaches `View::key`. `App::about_to_wait` sets the
  check mark of Allow Mouse Reporting from the active tab of the focused
  window, and `Bar::check` touches the menu only when the mark changes.
- `Fonts::ligatures` is decided once in `Fonts::new`. Ligatures are applied by
  `Scene::ligate_rows` after `Scene::compose_rows`, on the same rebuilt lines,
  by swapping glyph quads that `Scene::compose_row` built, so
  `Scene::compose_row` carries no ligature code. Keep it that way, and compare
  `Scene::compose_rows` in callgrind before and after a change near it,
  because a second caller of one of its inlined callees changes its
  instruction count. A ligature covers the cells of its characters and never
  crosses a style change, a wide character, a cell with combining marks, or a
  character that `Scene` draws itself.
- Emoji sequences are joined by `Scene::unite_rows` after
  `Scene::ligate_rows`, on the same rebuilt lines, by swapping glyph quads
  that `Scene::compose_row` built, and only while a flag of `Scene::seen` is
  set. `Scene::rasterize` sets `joiner` for a zero width joiner or the emoji
  presentation selector U+FE0F and `linker` for a skin tone modifier or a
  regional indicator, and
  `Scene::forget_glyphs` clears them, so a frame without these characters
  pays one check. `Scene::compose` makes that check and the check of
  `Fonts::ligatures` itself, before it calls `Scene::unite_rows` and
  `Scene::ligate_rows`, because a call that returns at once still costs every
  frame. A frame that rebuilds every line and finds no line with
  such a character clears them too, and drops the glyphs of those characters
  from the glyph cache, because a clear flag with such a glyph still cached
  would leave its sequences apart. While `linker` is set, every rebuilt line
  is scanned by `candidates`, so keep that scan free of branches.
  `Scene::unite_glyphs` reads
  the glyph cache through `Scene::cached` and the marks through
  `Row::mark_entries`, and `Fonts::unite` finds the face through
  `Fonts::colorful` and then `Fonts::drawing`, so `Scene::glyph`,
  `Row::marks`, and `Fonts::resolve` keep the callers they had and
  `Scene::compose_rows` keeps its instruction count. A cell with U+FE0F among
  its marks is a sequence of its own, so the emoji form it asks for comes from
  a color face while the same character without the selector keeps its text
  form. A joined glyph never changes the cells, and one wider than the cells
  of its sequence is not drawn, except that a sequence of one cell may take
  two.
- `Config::keys` holds parsed shortcuts, and no key event parses text. An
  `Action` has an entry in `ACTION_NAMES`, `Action::ALL`, and `DEFAULT_KEYS`
  at the same index, an arm in `View::perform`, an item in `menu.rs`, whose id
  is the name of the action, and a label at the same index in
  `Words::actions` of both languages. Adding one changes the layout of the
  state file, and the command palette lists it without other changes. No two
  actions share a shortcut after a load or a decode.
- The command palette runs an action through `View::perform`, never through a
  separate path, so the palette, the shortcut, and the menu item of an action
  do the same thing.

## Testing Conventions

- Integration tests live in the `tests/` directory of a library crate as
  `{module}_test.rs`. Unit tests inside a module are reserved for private
  helpers.
- Each test function checks one behavior and is named as a sentence, for
  example `csi_collects_semicolon_separated_parameters`.
- Non-ASCII test data uses `\u{...}` escapes.
- Terminal tests feed bytes through `Parser::advance` and assert on the grid,
  the cursor, or the reply bytes.
- Decoder tests in `dartel-image` read bytes that ImageMagick and gzip wrote,
  and build the error cases from parts in the test file.
- A test that depends on an environment variable calls a function that takes
  the value as an argument, such as `start_directory` and
  `Locations::resolve`, because `std::env::set_var` is unsafe.
- The `dartel-render` and `dartel` crates have no integration tests. Check
  them on a display. `scene.rs` unit-tests the private helpers that build the
  underline masks and the masks of box drawing characters, block elements,
  and Powerline arrows, the disc of the tab state dot, the filled length of a
  progress line, the layout of the command palette, and the helpers that
  split ligature runs, find emoji sequences, and swap glyph quads. `font.rs`
  unit-tests the check that picks the text form of a character.
  `palette.rs` unit-tests the matching, the ranking, the file format of the
  record of use, and the filter of output lines. `control.rs` unit-tests the
  encoding and decoding of requests and replies and the lines of `list`,
  `remote.rs` the argument parsing and the choice of the socket,
  `input.rs` the escaping of dropped paths, and `app.rs` the rows that a
  selecting drag past the text scrolls.

## Checking the Window on Linux Without a Display

These commands exercised the window in a headless Linux container. They
install a software Vulkan driver and X11 tools, start a virtual display, and
drive the window with `xdotool`. `Xvfb` and ImageMagick, which provides
`import`, were already installed there.

```sh
apt-get install -y -qq libegl1 libegl-mesa0 mesa-vulkan-drivers libxkbcommon-x11-0 libgles2 vulkan-tools
apt-get install -y -qq xdotool x11-utils xclip
Xvfb :99 -screen 0 1280x800x24 &
export DISPLAY=:99
cargo build -p dartel
./target/debug/dartel &
xdotool search --name Dartel
xdotool type --delay 20 'echo hello dartel'
xdotool key Return
import -window root shot.png
```

Without a window manager the window has no focus, so run
`xdotool windowfocus` with the id that `xdotool search` printed before typing.
`xdotool key ctrl+shift+f` opens the search prompt, `ctrl+shift+c` copies the
selection, `ctrl+shift+v` pastes, `ctrl+shift+t` opens a tab, and
`ctrl+shift+s` and `ctrl+shift+l` open the settings prompts.
`ctrl+shift+w` closes the tab, `ctrl+shift+n` opens a window, `ctrl+shift+1`
selects the first tab, `ctrl+shift+Left` and `ctrl+shift+Right` select the
previous and the next tab, `ctrl+shift+equal`, `ctrl+shift+minus`, and
`ctrl+shift+0` change the font size, `ctrl+shift+o` copies the last
output, `ctrl+shift+r` stops or resumes mouse reporting for the tab,
`ctrl+shift+p` opens the command palette, and `ctrl+shift+comma` opens the
settings window. The settings window opens at
the same place as the terminal window, so move it with `xdotool windowmove`
before clicking its controls. `xdotool search --name` does not match the
Japanese title, so list the windows with `xdotool search --name .` and take
the last id.
`xdotool search --name Dartel` prints one id for each window, and
`xdotool windowmove` puts them side by side. These are the default
shortcuts, and a loaded `[keys]` table replaces them. Set `HOME` to a
scratch directory and unset `XDG_CONFIG_HOME` and `XDG_STATE_HOME` for the
run, so the settings files stay out of the real home directory. Running on
macOS itself, with Metal, the system fonts, `pbcopy`, and the IME, cannot be
checked this way.

The control subcommands were checked against that window from a shell outside
it. A Unix socket path holds at most 108 bytes on Linux, so when `HOME` is a
long scratch path, set `XDG_STATE_HOME` to a short scratch directory instead
of unsetting it, or the socket does not open:

```sh
printf '[control]\nenabled = true\n' > on.toml
./target/debug/dartel config load on.toml
./target/debug/dartel &
./target/debug/dartel list
./target/debug/dartel open -- echo hello
./target/debug/dartel read 1
./target/debug/dartel send 1 --enter 'sleep 2; (exit 3)'
./target/debug/dartel wait 1
```

`wait` after `send` waits for a command that ends after the input, so it
needs shell integration in the tab and prints `3` here.

Images were checked in that window with these programs:

```sh
apt-get install -y -qq chafa libsixel-bin kitty
img2sixel image.png
chafa --format sixels image.png
chafa --format kitty image.png
kitten icat image.png
kitten icat animation.gif
"$DARTEL_BIN" icat image.png
```

## Application Icon

`crates/dartel/macos/icon.svg` is the drawing. `icon.png` is its 1024 px
rendering, and the release workflow builds `Dartel.icns` from it. After
editing the drawing, render it again with headless Chromium so the corners
stay transparent:

```sh
chromium --headless --no-sandbox --hide-scrollbars --default-background-color=00000000 --window-size=1024,1024 --screenshot=crates/dartel/macos/icon.png "file://$PWD/crates/dartel/macos/icon.svg"
```

## CI/CD Pipeline

- `static-check.yml` runs on pull requests and pushes to `main`. The `test`
  job builds and tests the workspace. The `lint` job runs
  `cargo fmt --all -- --check` and clippy. Both jobs run for
  `aarch64-apple-darwin` on `macos-latest` and for `x86_64-unknown-linux-gnu`
  on `ubuntu-latest`.
- `codeql.yml` runs CodeQL on the Rust sources and the workflow files.
- `release.yml` runs when a tag shaped like `1.2.3` is pushed. It packages
  `Dartel.app` for `aarch64-apple-darwin` and the `dartel` binary for
  `x86_64-unknown-linux-gnu`, then creates a GitHub Release with generated
  notes and both packages attached. A pull request that touches the workflow
  or `crates/dartel/macos/` runs the packaging jobs without creating a
  release.
- `dependabot.yml` opens weekly grouped updates for cargo and GitHub Actions.
- `.mergify.yml` protects `main` and queues squash merges. Both wait for the
  four `static-check.yml` jobs and the two CodeQL `Analyze` jobs. A CI job
  that should gate merging needs its check name added there. A pull request
  that someone other than `riya-amemiya` opened also waits for an approving
  review from `riya-amemiya`.

## Dependencies

| Crate | Purpose |
| ----- | ------- |
| `egui` | Controls of the settings window, built without its default fonts |
| `egui-wgpu` | Drawing of the settings window with wgpu, in `dartel-render` |
| `egui-winit` | Input of the settings window, built without its clipboard |
| `fontdb` | System font discovery and fallback lookup |
| `hc-internal` | UTF-8 decoding in the parser, and the matcher, chunk split, and worker count of scrollback search |
| `memchr` | Byte and substring search |
| `muda` | macOS menu bar, a dependency of the `dartel` crate on macOS only |
| `regex` | URL detection in scrollback |
| `rustix` | PTY, termios, and process calls |
| `swash` | Glyph rasterization and ligature shaping |
| `umt_rust` | Hex color parsing for OSC sequences and settings, base64 decoding for OSC 52 |
| `unicode-width` | Character cell width |
| `wgpu` | GPU rendering |
| `winit` | Window and input events |

## Notes for AI Assistants

- macOS is the first priority. A change keeps both CI targets passing.
- Measure throughput before and after touching the hot paths, which are
  `Parser::ground`, `Parser::csi`, `Term::write_ascii`, `Term::write_chars`,
  `Row::write_ascii`, `Grid::scroll_up`, and `Scene::compose_row`. Timing
  `seq 1 1000000` inside a release build of the window is a quick check. The
  PTY of the kernel limits that number, so compare the parser and the grid
  with `cargo bench -p dartel-term --bench throughput`, which feeds generated
  input to `Parser::advance` outside the window. Run it on the base commit and
  on the change, and compare the best rates. Compare `Scene::compose_row` the
  same way with `cargo bench -p dartel-render --bench compose`, by the best
  times.
- `hc-internal`, the search foundation of happy-cracking, is a dependency.
  Use what it exports instead of writing a copy. When Dartel has a faster
  version of something it exports, move that version into happy-cracking and
  take it from the next `hc-internal` release, so both projects run it.
  `docs/architecture.md` lists what comes from `hc-internal` and the one
  design that was ported instead.
- `umt_rust` already provides hex color parsing and base64 decoding. Prefer it
  over a new dependency when it has the function. `umt_from_base64` returns a
  UTF-8 string, so binary payloads go through `dartel_image::base64`.
- The settings file has no parser dependency. `dartel-config` parses TOML in
  `toml.rs`, and a new setting needs a field in `Config`, its key in
  `from_toml` and `to_toml`, its bytes in `encode` and `decode`, and a row in
  the README table.
- A new dependency needs the maintainer's approval, an exact version pin, and
  a stated purpose.
- Keep this file and `docs/architecture.md` current when the structure
  changes.
