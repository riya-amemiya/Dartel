# CLAUDE.md - AI Assistant Guide for Dartel

## Project Overview

Dartel is a terminal emulator written in Rust. Apple Silicon macOS is the
first target, and Linux on x86_64 and aarch64 is the second. Windows is out of
scope.
Throughput is the main design goal, and the parser, the grid, and the renderer
are written for it.

`docs/architecture.md` lists the crates and links to one file per topic under
`docs/architecture/`. Those files explain the threads, the data structures,
and the rendering path with diagrams. Read the files of the topics a change
touches before changing how data flows, and update them in the same change.

## Files to Read for a Task

This file holds what every change needs. The files below are not loaded with
it, so open the one whose work matches the change.

- Read [`docs/claude/structure.md`](docs/claude/structure.md) before looking
  for, adding, moving, or removing a crate, a module, a test file, or a
  workflow.
- Read [`docs/claude/commands.md`](docs/claude/commands.md) before building,
  testing, linting, or running the benchmarks, Dartel, or its subcommands.
- Read [`docs/claude/invariants-terminal.md`](docs/claude/invariants-terminal.md)
  before changing the parser, cells, rows, the grid, damage, or styles in
  `dartel-vt` or `dartel-term`.
- Read [`docs/claude/invariants-graphics.md`](docs/claude/invariants-graphics.md)
  before changing images, kitty graphics, Sixel, iTerm2 inline images,
  Unicode placeholders, animation, progress lines, or `dartel-icat`.
- Read [`docs/claude/invariants-rendering.md`](docs/claude/invariants-rendering.md)
  before changing `Scene`, `Gpu`, quads, glyphs, drawn box and block
  characters, fonts, ligatures, or emoji sequences in `dartel-render` or
  `dartel-font`.
- Read [`docs/claude/invariants-windows.md`](docs/claude/invariants-windows.md)
  before changing the reader thread, windows, tabs, `App`, `View`, or the
  crash hook in the `dartel` crate, or the control socket in it and in
  `dartel-control`.
- Read [`docs/claude/invariants-settings.md`](docs/claude/invariants-settings.md)
  before changing `Config`, the TOML file, the state file, the settings
  window, shortcuts, actions, the macOS menu bar, or the command palette.
- Read [`docs/claude/window-check.md`](docs/claude/window-check.md) before
  checking the window, the control subcommands, or images on Linux without a
  display.
- Read [`docs/claude/icon.md`](docs/claude/icon.md) before editing the
  application icon.
- Read [`docs/claude/signing.md`](docs/claude/signing.md) before changing how
  `Dartel.app` is signed or notarized, its entitlements, or its Apple secrets.
- Read [`docs/claude/fuzzing.md`](docs/claude/fuzzing.md) before adding or
  changing a fuzz target, its seed inputs, or the ClusterFuzzLite setup.
- Read [`docs/claude/ci.md`](docs/claude/ci.md) before changing a workflow,
  Dependabot, or the Mergify rules, or when a CI job fails.
- Read [`docs/claude/dependencies.md`](docs/claude/dependencies.md) before
  adding, removing, or updating a dependency.

## Code Conventions

- Source files carry no comments and no doc comments. Add one only when the
  maintainer asks for it.
- Do not suppress lints with `#[allow]` or `#[expect]`. Restructure the code
  until clippy pedantic passes. The workspace allow list lives in `Cargo.toml`.
- Pin every dependency to an exact version in `[workspace.dependencies]` and
  reference it from the crates with `workspace = true`.
- Pin every GitHub Action to a commit hash and write the release tag in a
  trailing comment, for example `actions/checkout@<hash> # v7.0.1`.
- A crate sits in one of the groups `crates/app`, `crates/image`,
  `crates/terminal`, and `crates/tools`, in a directory named after the crate
  without its `dartel-` prefix. `crates/tools` holds the crates of subcommands
  that talk to the terminal they run in. `dartel-image` is `crates/image/core`,
  the binary is `crates/app/dartel`, and the decoder of an image format sits
  one level deeper, as `dartel-png` in `crates/image/codec/png`.
- `dartel-mux` and the 13 crates it depends on are published to crates.io,
  so that `cargo install dartel-mux` works without Dartel: `dartel-color`,
  `dartel-gif`, `dartel-image`, `dartel-jpeg`, `dartel-png`, `dartel-pty`,
  `dartel-search`, `dartel-sixel`, `dartel-term`, `dartel-tty`, `dartel-vt`,
  `dartel-webp`, and `dartel-width`. Each of the 14 has `license.workspace = true`, a
  `description`, and a `README.md` in its directory, which Cargo packages as
  its readme on crates.io, and each of the 13 has `version = "=X.Y.Z"` next to its
  `path` in `[workspace.dependencies]`, which a version change updates
  together with `[workspace.package]`. Every other crate has
  `publish = false`. A published crate depends on no crate with
  `publish = false`, so a new dependency of one of the 14 on a workspace
  crate publishes that crate too.
- Express platform differences with `cfg`, and keep the macOS and Linux
  variants of a constant or function next to each other.
- `unsafe` appears in six files: `scan/neon.rs` and `scan/sse2.rs` in
  `dartel-vt`, which call their `#[target_feature]` function with it and load
  each chunk without it, `lib.rs` in `dartel-pty`, `lib.rs` in `dartel-font`,
  and `menu.rs` and `secure.rs` in the `dartel` crate. `gpu.rs` in
  `dartel-render` writes the fields of each `Quad` into a byte buffer of `Gpu`
  instead of reading the slice of quads as bytes. The context menu of macOS in
  `menu.rs` calls `show_context_menu_for_nsview` of `muda` with the `NSView`
  of the window, and `secure.rs`, which is built only on macOS, declares the
  Secure Input functions of Carbon as `safe fn` in an `unsafe extern` block.
  Keep new code safe.
- A library crate has no dependency on the window. `dartel-render` is the only
  library crate that depends on `wgpu` and `winit`.
- Code, tests, commit messages, and documentation are written in English.
- Commit messages and pull request titles follow Conventional Commits and
  are a single title line. The line names the file or the part that changes
  and what it does or says after the change, in words that read without the
  diff, the pull request body, or the conversation, and holds no phrase that
  the assistant coined.

## Testing Conventions

- Integration tests live in the `tests/` directory of a library crate as
  `{module}_test.rs`. Unit tests inside a module are reserved for private
  helpers.
- Each test function checks one behavior and is named as a sentence, for
  example `csi_collects_semicolon_separated_parameters`.
- Non-ASCII test data uses `\u{...}` escapes.
- Terminal tests feed bytes through `Parser::advance` and assert on the grid,
  the cursor, or the reply bytes.
- Decoder tests under `crates/image` read bytes that ImageMagick and gzip wrote,
  and build the error cases from parts in the test file. `gif_test.rs` packs
  its LZW streams with a small encoder in the test file, and `jpeg_test.rs`
  packs Huffman codes there for the cases ImageMagick does not write.
  `webp_test.rs` writes lossless streams bit by bit there, and compares the
  frames of an animation with digests of the frames that libwebp decodes.
  `png_test.rs` checks `encode` by its header and by decoding what it wrote,
  and filters rows of noise in the test file with each of the five filters
  for every number of bytes in a pixel.
- `state_test.rs` of `dartel-config` builds the state files of 0.2.0 to 0.7.2
  with an encoder of each released layout in the test file, which writes the
  same bytes as the `encode` of that release, and builds the cases of the
  records format by editing the records of an encoded `Config`.
- `lib.rs` of `dartel-icat` unit-tests the frame limit of `animate` with a
  small quota, because `render` reaches that limit only with frames of
  256 MiB. `spool_test.rs` gives `Spool` a scratch directory and a writer in
  the test file that acts as the terminal, which reads and deletes the files
  that the commands name, leaves them alone, or refuses every write.
- `lib.rs` of `dartel-tty` unit-tests `tenths`, which turns the time left
  before a timeout into the tenths of a second that one read waits.
  `tty_test.rs` and `showkey_test.rs` open a pseudo terminal with `rustix`
  and drive the raw mode, the reads, and `dartel_showkey::run` from its
  master side, so they need no real terminal.
- `relay_test.rs` of `dartel-record` starts
  `/bin/sh` in a pseudo terminal of `dartel-pty` and drives `relay` with it,
  and `record_test.rs` drives `dartel_record::record` from the master side of
  a pseudo terminal that it opens with `rustix`. `pty_test.rs` reads the
  window size of such a pseudo terminal through `Size::of`, and sets the echo
  and the canonical mode of the terminal with `stty` to check what
  `Foreground::hides_input`, `Pty::noncanonical`, and
  `Foreground::noncanonical` tell.
- `starter_test.rs` of `dartel-pty` and the tests of the host in
  `dartel-remote` build a `Starter` whose helper is `/bin/sh`, which runs the
  test binary with `--exact` and the name of the test
  `starts_the_program_of_another_test`. That test calls `dartel_pty::start`
  when the last argument is `dartel-start`, and passes without it. The tests of
  `dartel-mux` use the `dartel-mux` binary as the helper instead.
- `lib.rs` of `dartel-clipboard` unit-tests `Scan`, the private scanner of
  the OSC 52 answer, on what it keeps of bytes that start no answer.
  `clipboard_test.rs` feeds answers to `receive` through a reader, and opens
  a pseudo terminal with `rustix` to drive `copy` and `paste` from its master
  side.
- A test that depends on an environment variable calls a function that takes
  the value as an argument, such as `start_directory` and
  `Locations::resolve`, because `std::env::set_var` is unsafe.
- `scene_test.rs` of `dartel-render` composes a `Scene` from a `Term`, draws it
  with a `Painter` and without a window, and compares every pixel with the PNG
  file of the test in `tests/images/`, with a tolerance of 2 of 255 for each
  channel because GPUs round a blend differently. It takes its glyphs only
  from the font subsets in `tests/fonts/`, so a character that a new test draws
  must be in one of them, and it places pictures only at their own size. Its
  tests take turns through a `Mutex`, because the Vulkan loader frees a device
  while the lookup of a device on another thread still reads it. A machine
  without a GPU driver fails these tests instead of skipping them. A change
  that alters a picture on purpose replaces its file in the same pull request,
  after the new picture was looked at.
- The `dartel-font` and `dartel` crates have no integration tests, and the
  settings window has no test that draws it. Check them on a display. The
  files under `scene/` of `dartel-render` unit-test their private helpers:
  `glyphs.rs` the underline masks, the disc of the tab state dot, the cross and the rounded
  square of the tab bar buttons, and their sizes and line weight, `drawn.rs`
  the masks of box drawing characters, block elements, and Powerline arrows,
  `tabs.rs` the filled length of a progress line, the edges of the tabs, the
  tab, the close area, and the new tab button under a pixel, and the arms of
  the plus, `text.rs` the layout of the command palette and the lines that
  `wrap` breaks a notice into, `ligature.rs`
  the split of ligature runs and the swap of glyph quads, `emoji.rs` the
  search for emoji sequences, `frame.rs` the scroll thumb, the row that
  a dragged thumb shows, and the pixels that pick it up, the order in
  which text and pictures are layered over the ground of a pane, and the part
  of a border that shows the pane with the focus, `slots.rs` the
  joining of the byte ranges a frame writes and the rows that a selection
  covers, `popup.rs` the
  place of the context menu on each axis and its width in columns,
  `preedit.rs` the rows of a composed text, the range and the underline of its
  clause, the cell for the candidates, and the rows by which the pane rises, and
  `mod.rs` the leftover height of the grid. `form.rs` of `dartel-render`
  unit-tests the lines that `wrap` breaks the messages of the settings window
  into, and `gpu.rs` the clip rectangle of a batch at the edges of the window. `fixed.rs` of `dartel-font`
  unit-tests the rounding of its 16.16 multiplication and division and the
  scale of a size, `coverage.rs` the faces that its table lists for the
  characters of small fonts that the tests build, `fallback.rs` the check that
  picks the text form of a character, the bold and italic faces of a
  fallback font, and the weights at which a variable font is loaded, with font
  files that hold only a character map and that the
  tests write under the temporary directory, `database.rs` the choice
  of a face by width, style, and weight and of the styled faces of a family,
  `sfnt.rs` the families, weights, width, style, and pitch that it reads from
  font files that the tests write under the temporary directory and the name
  of a feature, `variation.rs` the coordinates of a weight, the scalar of a
  region, and the changes that small `HVAR` and `MVAR` tables of the tests
  give, `gvar.rs` the packed numbers of `gvar` and the movement of the points
  that a tuple names and leaves out, `glyf.rs` the points and the advance of a
  small variable font that the tests build, `cff.rs` the `blend` operator,
  `gsub.rs`
  the glyphs that chosen features give, the check for ligatures, and the
  list of features, with small `GSUB` tables that the tests build,
  `fontconfig.rs` the directories and
  the monospace family that it reads from fontconfig files that the tests
  write there, and `xml.rs` the tree that its reader builds and the
  documents that it refuses. In the `dartel` crate,
  `control/gate.rs` unit-tests what each value of `control.scope` admits, the
  tabs it shows, and the text of a refusal, `control/link.rs` the lines
  of `list`, the rows that a tab shows and their text, the text of a marked
  and of a kept selection, the lines that `read` prints without a count, the
  line of the position before the text of `read`, the message for an id that
  names no open tab, the messages for a command whose output is gone and for
  a number that no command has, the reason that `send` to an ended tab fails
  with, and the joined bytes of the keys of `send`, `control/history.rs` the
  time of a command in UTC and the line that `dartel history` prints for it,
  `control/run.rs` the bytes that `run` types, the commands and the tabs that it
  refuses, and the report it answers
  with, `control/wait.rs` the time that `--idle` has left and the reply to the
  end of a command with and without a condition, `control/stats.rs` the lines of
  `dartel stats` for Dartel, a window, a tab, and more than one second,
  `app/calls.rs`
  the title that `dartel title` sets, `input/mod.rs` the escaping of dropped
  paths, the bytes of a paste, and the arrow keys that a click on a prompt
  sends, `input/press.rs` the bytes of a named key with and without the kitty
  keyboard protocol, `app/selection.rs` the rows that a selecting drag past the text
  scrolls and the end of a selection that moves to a click with Shift held,
  `app/mouse.rs` the pixels and the rows that a wheel event moves, and
  the shape of the pointer over a link, the text,
  the parts of the tab bar, and a border between panes, `app/draw.rs` the wait
  of a frame for output to pause, which a pause without output and the limit
  end, and the next frame of two panes with an animation, `app/early.rs` the
  cell size that `cell.txt` gives for the font settings it was written with and
  for other ones, in a scratch directory, `app/panes.rs` the
  state and the progress that a tab shows for its panes, the pane that gets
  the focus when another closes, and the reach of a border for the pointer,
  `app/tabs.rs` the tab that leaves the
  foreground when another is selected, the tabs before the first and after the
  last one, the place where a new tab opens,
  the order of the tabs after one moves, and the line of a tab whose reader
  thread panicked and of a pane whose shell exited, `app/copy_mode.rs` the
  keys of copy mode, the moves of its caret, the offset that shows the
  caret, the selection it builds, and how it follows rows that arrive while
  it is open, `app/context_menu.rs` the groups of the context menu with and
  without a link and the moves of its highlight past separators and around
  the ends, `app/keyboard.rs` the line count and the control characters that
  make a paste ask first, `app/search.rs` the place in the query of a paste
  that arrives after more typing, `app/command_palette.rs` the tabs that
  offer Save
  This Host… and the list that the save writes, `settings/sections.rs` the
  split of the host rows into complete rows and rows that wait, the text of
  a chosen OpenType feature, and the features that the menu offers,
  `settings/text.rs` the moves of the caret of a text field over characters
  and words, the caret after a replacement, and the line breaks of a paste,
  `settings/ui.rs` the events that one frame of the settings window takes
  before and after a paste arrives,
  `reload.rs` the names of reload sockets and the connections of
  `notify` and `announce`, which skip the socket of their own process, remove
  a reload socket that refuses, and keep any other file, `words.rs` the text
  of each warning in both languages, whose English matches the line of
  `dartel config load`, `opener.rs` the local
  path that `local_file` takes from a `file://` URL, `clipboard.rs` the order
  of its jobs, the reply to a query, the text that a paste gets, the jobs of
  the primary selection, which leave the clipboard alone, and `take` and
  `put` with `/bin/sh -c` scripts in place of the platform commands, one of
  which never ends, and `session.rs` the keys that a paste on its way holds
  back, the
  check of a running command that the blue dot, `dartel list`, and
  `dartel wait` share, with a shell in a pseudo terminal of `dartel-pty` and
  without a foreground for a remote session, the text that a look of
  `dartel wait --text` finds after a `send`, after an earlier look, and after a
  resize, the end of a rest of `run` and `wait` by a shell mark, by output, and
  by the end of the session, how rarely steady output wakes one, the terminal
  that reads no keys, the hidden input of a password prompt, the key of an input that
  chooses a remote session, the `Alive` that `wait` writes when it is due
  into a `Vec<u8>` or a writer that fails, the marks that a `Handle` sets for
  input and for a tab that the control socket opened, the line that `report`
  starts, the reset of `recover` after a write that panics, the end of a
  session whose reader panics together with that of its running command, and the
  exit code of an exit status and of a signal. `hosting.rs` unit-tests the outcome that the start and the stop
  of the remote host read from a line, a starter, or `serve.sock` in a
  scratch directory, the thread that hands it over, and its notice in both
  languages. `output.rs` unit-tests the text of an output longer than the
  scrollback, also with a small limit and after a new size, the mode and the
  missing name of its file in a scratch directory, the end of the file with the
  next command and when keeping is turned off, and the reason of a file that
  cannot be created. `load.rs` unit-tests the sums of a `Meter` for one and for
  several seconds, the second that takes the place of an old one, the seconds
  that a late `dartel stats` still gets, and `now` without a `Watch`, which only
  its test starts. `processes.rs` unit-tests the CPU and the memory that
  processes give to Dartel, to the tab of a shell, and to the rest, with tables
  that the tests build, and the reading of one line of `/proc` on Linux and of
  `ps` on macOS.
  `skill.rs` unit-tests the path of the skill file under a
  home directory, the export into missing directories, over an existing
  file, and to a destination that cannot be created, the refusal of a
  missing or relative home directory, the front matter and the length of the
  skill text, and that the text names every subcommand of `USAGE`.
- `grep_test.rs` runs `dartel_grep::run` and `dartel_grep::search` against
  scratch directories under the temporary directory and a `Vec<u8>` writer.
  Only the test without a path searches the crate directory, the current
  directory of the test.
- `server_test.rs` of `dartel-mux` runs `Server::run` on a thread with a
  socket in a scratch directory under the temporary directory and `/bin/sh`
  as the shell, connects to it as a terminal would, and reads the `Output`
  messages into a `Term` to check the screen, or sends `Open`, `Read`,
  `Send`, and `Wait` as the commands without a terminal do. `mux_test.rs` drives
  `dartel_mux::run` with a `Tty` on the slave side of a pseudo terminal that
  it opens with `rustix`, types from the master side, and passes a start
  command and an opener of the terminal that the test chooses, so no test
  starts `dartel mux server` or calls `setsid`. It gives `open`, `read`,
  `send`, and `wait` an opener that fails, and also checks the directory
  that `directory` resolves from a home directory and a state home, and the
  help that `alone` rewrites for the `dartel-mux` command. `screen_test.rs` feeds what
  the painter writes into a `Term` and compares the cells. `keys_test.rs`
  gives `feed_at` the time of a key instead of waiting, and `server.rs`
  unit-tests the arrow keys that the wheel sends to a program.
- `find_test.rs` runs `dartel_find::run` against scratch directories under
  the temporary directory and checks the exit status alone, with `-q` or a
  pattern that matches nothing, because `hc-internal` writes the results to
  standard output.
- `keys_test.rs` of `dartel-remote` passes scratch directories under the
  temporary directory to the functions of the key files, never the directory
  of the state file, and reads the modes of the files and directories they
  create. `frame_test.rs` builds the refused frames byte by byte in the test
  file. `transport_test.rs` drives both ends of a connection over loopback TCP
  on `127.0.0.1` with a thread for the other end, and builds a peer that breaks
  the protocol from the `Handshake` and `Transport` of `hc_internal::noise` in
  the test file, or relays the bytes through a
  thread that flips a bit or cuts the stream. `identity_test.rs` runs
  `identity::load` and `identity::show` against scratch directories under the temporary directory
  and a `Vec<u8>` writer, refuses the write of `identity.key` by putting a
  directory where its temporary file goes, and refuses the output with a
  writer in the test file that fails. `server_test.rs` runs `Server::run` on a
  loopback listener on port 0 with `/bin/sh` as the shell, or `/bin/cat` in
  the test of `Kill`, and a scratch authorized-keys file, drives it with guests of `transport::connect`, and
  gates the shell with FIFOs that `mkfifo` makes, so a query or an exit
  happens only after the guest has detached. `serve_test.rs` runs
  `serve::foreground` on a thread with `127.0.0.1` port 0, `/bin/sh` as the
  shell, and a scratch directory, collects its line through a writer in the
  test file, and stops it with `serve::stop`. It drives `serve::start` with
  `/bin/sh -c` scripts in place of the `dartel` executable, which print a
  line, fail, or stay silent, and checks the process group of the script with
  `ps`. `autostart_test.rs` checks the plist and unit texts, their paths, and
  the chosen `launchctl` and `systemctl` commands, and drives `install` with a
  runner in the test file that records each step and returns a chosen exit
  status, so no test runs `launchctl` or `systemctl`.
- `dartel-color` has no test file. `term_test.rs` checks the palette and the
  color specifications of OSC sequences through `Term`, and `config_test.rs`
  the colors of the settings.
- `history_test.rs` of `dartel-term` feeds the same bytes to a `Term` with a
  history limit above 10,000, which packs its scrollback, and to one with
  10,000, which keeps cells, and compares their rows, text, and matches. It
  also packs the second one with `Term::pack` and compares it with itself
  before that or with one that keeps cells.
- `trace_test.rs` of `dartel-term` feeds the prompts, marks, and missing-newline
  marks that zsh 5.9, bash 5.2, and fish 3.7 were seen to print into a `Term`,
  and checks `Term::input_line`, the stages of a trace, and the captured output.
- In `dartel-control`, `remote/parse.rs` unit-tests the argument parsing,
  `remote/connection.rs` the choice of the socket and the reading of a reply,
  and `remote/mod.rs` the line and the exit status that `run` ends with, and
  `wire_test.rs` checks the encoding and decoding of requests and replies.
  `parse.rs` also unit-tests the host and the port of `connect`.
- `client_test.rs` of `dartel-remote` runs the steps of the guest against a
  host that the test builds from `transport::accept` on loopback TCP, keeps
  the key files in scratch directories under the temporary directory, and
  gives the deadline and the silence as arguments through `dial_within`.
  `lib.rs` of `dartel-palette` unit-tests the matching, the order of the
  record of use, and its file format, and `palette_test.rs` checks the
  ranking, the filter of output lines, and the filter of saved hosts.

## Notes for AI Assistants

- Do only the work the maintainer ordered. An idea found along the way, such
  as an optimization that a measurement suggests, a cleanup, or an experiment
  on a branch, is not started, measured, or committed until the maintainer
  orders it. A change that nobody ordered is reverted together with every
  worktree, branch, and pull request it made.
- When the maintainer orders the work to be done by a team of agents, the
  agents write the code. The session that leads them hands out the items,
  reviews what comes back, and opens the pull requests, and does not
  implement an item itself.
- Change only this repository. The assistant's own configuration, its rule
  files, and other repositories stay untouched unless the maintainer names
  them. A rule that must hold in later sessions goes into this file or a file
  under `docs/claude/` through a pull request, and a violation the maintainer
  points out gets that pull request in the same reply, without being asked
  twice.
- Write every reply, and the reasoning that the app shows, in plain Japanese
  that reads without the context of the conversation, also right after an
  English pull request, commit, file, or tool result was written or read.
  A reply that speaks of a pull request, a branch, a commit, a file, or a
  hook names it by its number, its name, or its path, and never as the pull
  request or the change, and every sentence says what does the thing or is
  in the state that it tells of.
  Name a technical thing by the katakana or English word that engineers use
  for it, such as key pair, window, daemon, frame, snapshot, attach, or enum,
  and never by a literal translation into native Japanese words, which no
  reader recognizes. Every other word of a reply is one that a Japanese
  speaker uses in conversation, so a phrase made up to fit a sentence
  ending, such as a noun put after a clause only to close it, is not
  written. A number in a reply is written in digits, such as 0 or 3, and
  never as a kanji numeral. The kanji U+96F6 and the word of U+5F53 and
  U+4EBA never appear in a reply, in any word, quote, or inline code, except
  in a part that starts with three backticks and ends at the next three
  backticks or at the end of the reply. `.claude/hooks/reply-words.sh`
  blocks a reply for exactly those, so every reply it blocks breaks this
  sentence. A hook that blocks a reply on a guess, such as whether a message
  asks something, is not kept. A design that leaves an item out of its scope states,
  for each item, why it is left out and what including it would take, so
  the maintainer can decide on it. A
  reply is written only when the last message of the maintainer holds a
  question or an order to explain, and each of its sentences answers one of
  those questions. Before sending, every sentence is matched to the question
  it answers, and a sentence that matches none is deleted, also when it is
  true, short, or about the work just done. A turn in which nothing was
  asked, such as an order to do work, a complaint, or a notification, has no
  reply text at all, whatever the work in it did, and it ends on the last
  tool call of that work. An order to stop or undo something is such a turn,
  so the tool calls that stop it are the whole reply, and no sentence says
  afterwards that it is stopped, also when the maintainer seems to believe
  that it still runs, because the output of those calls already shows it.
  An order that asks for something only on a condition, such as evidence if
  the assistant claims a thing or a reason if it disagrees, asks nothing
  while the condition does not hold, so it gets no reply text. A reply never
  claims that a prevention or an ordered change cannot be made, and the work
  for it is done in the same turn instead.
  Progress
  and completion reports,
  the state of CI or of a pull request and the news that one was opened or
  merged among them, its link included, even when it carries a rule, what
  was stopped, deleted, or left undone, what is still open or still exists,
  such as a pull request or a branch, whether a notification needs a fix,
  causes, motives, excuses, apologies,
  admissions of a mistake, agreement with a complaint and the complaint said
  back in other words, running commentary on work in progress, plans for the
  next steps, announcements of what the next replies will or will not say,
  and descriptions of a rule or of a change made to prevent a repeat, that
  nobody asked for, are left out. Before
  sending, every sentence of the reply is checked against this list, and a
  sentence that matches is deleted, never sent with a note that it is one. A
  prompt for visible output or for a word on what is being done, from the
  tool or in any other message that the maintainer did not write, or a hook
  that rejects a reply, does not make one asked for, and the
  reply to it is the next tool call of
  the ordered work or nothing, never a sentence that an earlier reply already
  said, and never the rejected reply translated or reworded, because a reply
  that nobody asked for is rewritten as an empty one. A notification about
  CI, the merge queue, or a watched pull request that needs no fix is read
  and answered with no text at all, however often the tool then prompts for
  visible output, because every such sentence is a report of the state of CI
  that nobody asked for. A reply to an order of
  silence is the work alone. An order to choose between doing the work in
  silence and anything else is answered the same way, by the work, with no
  sentence that names the choice, and the reply to it never ends before a
  tool call that changes a file of the ordered work. A sentence the
  maintainer rejected is not
  sent again in another language or in other words. A reply speaks to the
  maintainer directly and never names the maintainer in the third person by
  a role, as this file does. A question about why
  the assistant did something, written in anger or not, is answered once,
  in the first reply, with the reason that the record of that moment shows,
  such as the brief sent to an agent or the command that was run, read
  again before answering. A reason that the record does not show is not made
  up, and when the record shows that an alternative was never weighed, the
  answer says so. Nothing is added to it: no word on whether an instruction
  existed, no agreement with the maintainer, no hook or rule that blocked a
  later step, and no account of what happened afterwards.
- The list of work the maintainer handed over stays the instruction until
  every item is merged. A pull request that the maintainer closed or refused
  is not merged and takes no item off the list, so its work is opened again
  as a new pull request, at once or after the condition that the maintainer
  named for it. Pull requests are opened in parallel, and one that changes
  the same files as an open pull request is based on the branch of that pull
  request. A
  pull request of the assistant that conflicts with main is repaired on its
  own branch, with the commits moved onto main and pushed to that branch,
  by a force push when the branch needs one, and a second pull request with
  the same work is never opened beside one that is still open, because the
  one left behind is a leftover that nobody asked for. A pull request is
  opened as soon as its change is written and, for a hot path, measured. CI
  runs the tests, the lints, and the builds, so they are not run here first,
  and a check that fails is repaired by a push to the same pull request.
  Nothing else is pushed to it that the maintainer did not order. A rule of
  this file binds this repository only and is never given as the reason for
  work in another repository. A check, a hook, or a setting that the
  maintainer did
  not name is not put into a pull request that the maintainer ordered for
  something else. The prevention that the maintainer demands is one pull
  request that covers every violation named in the conversation so far, and
  is never split into one pull request for each violation. An operation
  that a hook or the permission check of the tool refused is not tried again
  in another form, and what the refusal left half done is not tidied by a
  commit, a revert, a branch switch, or any other step that nobody ordered.
  When the maintainer orders a refused operation again, the same operation
  is run again, and a refusal is never given in a reply as a reason, an
  excuse, or a state of the work. The assistant
  subscribes to the activity of every pull request it opens, in the same
  turn that opens it, and follows it until it merges or closes, so a merge,
  a review, or a failed check reaches the session without the maintainer
  telling it. It schedules no check-in for a pull request. Do
  not ask what to do next while an item remains. A matter
  that only the maintainer can decide is never left as a remark that it
  needs an instruction. It is checked against the live state first, and if it
  still stands it is put as one question that says what was found, what each
  choice does, and what the maintainer has to answer. Such a question asks
  only how an ordered piece of work is done. A choice that leaves the
  ordered work undone, or does less of it, is never among its choices and is
  never offered in a reply. A condition that the question or a reply names
  is one that the maintainer stated in this conversation, in the
  maintainer's words, and never a sentence that the assistant wrote, such as
  a rule of a pull request or a note. A way that the maintainer already
  refused in this conversation, such as another push to an open pull
  request, is never among the choices either, and when the words of the
  maintainer leave one way open, that way is taken without a question. A
  hook or a check is added only when it can be shown to block no reply that
  is allowed, and one that guesses, for example at whether a message asks
  something, is not added.
- macOS is the first priority. A change keeps the three CI targets
  passing.
- Measure throughput before and after touching the hot paths, which are
  `Parser::ground`, `Parser::csi`, `Term::write_ascii`, `Term::write_chars`,
  `Row::write_ascii`, `Grid::scroll_up`, and `Scene::compose_row`. Timing
  `seq 1 1000000` inside a release build of the window is a quick check. The
  PTY of the kernel limits that number, so compare the parser and the grid
  with `cargo bench -p dartel-term --bench throughput`, which feeds generated
  input to `Parser::advance` outside the window. Run it on the base commit and
  on the change, and compare the best rates. Compare `Scene::compose_row` the
  same way with `cargo bench -p dartel-render --bench compose`, by the best
  times. The `benchmark` label on a pull request runs both on macOS for its
  base and its head.
- `hc-internal`, the search foundation of happy-cracking, is a dependency.
  Use what it exports instead of writing a copy. When Dartel has a faster
  version of something it exports, move that version into happy-cracking and
  take it from the next `hc-internal` release, so both projects run it.
  `docs/architecture/code-taken-from-happy-cracking.md` lists what comes
  from `hc-internal` and the one design that was ported instead.
- `tomlstone` parses the settings file for `dartel-config`. It has its own
  repository, `riya-amemiya/tomlstone`, so a change to the parser is a pull
  request there and reaches Dartel with its next release. A new setting needs a
  field in `Config`, its key in `from_toml` and `to_toml`, a record with the
  next unused id of the `id` module in `state.rs`, which no other field ever
  takes, its default in `Config::default` and its upgrade value in
  `Config::upgraded`, and a row in the table of `docs/readme/settings.md`.
- A new dependency needs the maintainer's approval, an exact version pin, and
  a stated purpose.
- Keep `CLAUDE.md`, the files under `docs/claude/`, `docs/architecture.md`,
  and the files under `docs/architecture/` current when the structure
  changes.
