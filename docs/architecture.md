# Architecture

Dartel is a terminal emulator split into eight crates. Six library crates
turn the bytes a shell writes into terminal state and have no window or GPU
dependency. `dartel-render` draws that state with the GPU, and the `dartel`
binary owns the windows, the tabs, and the input.

## Crates and modules

An arrow points from a crate to a crate it depends on.

```mermaid
flowchart TD
    dartel["dartel, the binary"]
    render["dartel-render"]
    config["dartel-config"]
    pty["dartel-pty"]
    term["dartel-term"]
    search["dartel-search"]
    icat["dartel-icat"]
    image["dartel-image"]
    vt["dartel-vt"]
    dartel --> render
    dartel --> config
    dartel --> pty
    dartel --> term
    dartel --> search
    dartel --> icat
    dartel --> vt
    render --> term
    config --> term
    term --> search
    term --> image
    term --> vt
    icat --> image
```

| Crate | Modules | Responsibility |
| --- | --- | --- |
| `dartel-vt` | `lib`, `params`, `scan` | VT state machine that calls a `Perform` implementation, and the length of the leading run of printable ASCII with NEON, SSE2, and scalar implementations |
| `dartel-search` | `lib` | Literal and regex search over a byte buffer, and the URL around a byte offset |
| `dartel-image` | `lib`, `base64`, `inflate`, `png`, `sixel`, `scale` | Base64 decoding and encoding, zlib, PNG, and Sixel decoding into RGBA pixels, and scaling into premultiplied pixels or pixels with straight alpha |
| `dartel-icat` | `lib` | The kitty graphics commands that show an image file, the width of the terminal window in columns and pixels, and the shrinking of an image the terminal would refuse |
| `dartel-term` | `lib`, `cell`, `grid`, `row`, `screen`, `perform`, `sgr`, `osc`, `style`, `color`, `find`, `graphics`, `placeholder`, `keys`, `modes`, `charset` | Screen, scrollback, styles, modes, images, Unicode placeholders, the kitty keyboard encoding, and the `Perform` implementation |
| `dartel-pty` | `lib` | PTY allocation, login shell spawn in a start directory with the Dartel environment variables, resize, hangup, and the host name |
| `dartel-config` | `lib`, `toml` | Settings, the language, the TOML parser, the one-key edits that check a shortcut, the saved state, and the file locations |
| `dartel-render` | `scene`, `font`, `gpu`, `form` | Conversion of terminal rows into quads, the tab bar, the glyph cache, ligatures, emoji sequences, font discovery, shaping, and rasterization, the wgpu surface, the picture textures, the draw calls, the font list and fonts of the settings window, and the egui painter of the settings window |
| `dartel` | `main`, `app`, `session`, `control`, `remote`, `input`, `clipboard`, `opener`, `crash`, `menu`, `palette`, `settings`, `words` | The `config`, `shell`, and `icat` subcommands, the embedded shell integration scripts, winit event handling, windows, tabs, selection, prompts, the command palette and its record of use, the settings window, the English and Japanese words, shortcuts, the threads around each PTY, the control socket and its wire format, the `list`, `read`, `send`, `open`, and `wait` subcommands, key events, dropped files, the clipboard, the launch of links, the crash log, and the macOS menu bar |

## Threads and data flow

Each tab owns one session, and one session runs three threads. The reader
thread parses output straight into the shared `Term`, so no byte is copied into
a channel between the PTY and the parser.

```mermaid
sequenceDiagram
    participant Shell as Shell process
    participant Read as dartel-read thread
    participant Term as Term behind a Mutex
    participant UI as UI thread
    participant Write as dartel-write thread

    Shell->>Read: output bytes from the PTY
    Read->>Term: lock and run Parser advance
    Read->>Write: replies to queries
    Read->>UI: Signal Wake
    UI->>Term: lock, compose the scene, reset damage
    UI->>UI: draw
    UI->>Write: key, mouse, and paste bytes
    Write->>Shell: input bytes to the PTY
```

`Session` holds the state the threads share.

- `term` is the `Mutex<Term>`. The reader thread locks it for one read buffer
  at a time. The read buffer is 1 MiB. An image is decoded under this lock,
  when the last byte of its sequence arrives.
- `frame_waiting` is set by the UI thread while it waits for the lock. The
  reader thread yields while the flag is set, so a flood of output cannot
  starve a frame.
- `wake_pending` collapses wake-ups. The reader thread sends `Signal::Wake`
  only when the flag was clear, and the UI thread clears it when it starts a
  frame.
- `ended` is set by the reader thread when the PTY closes, before it sends
  `Signal::Exit`, so the threads of the control socket can tell a tab whose
  shell is gone from a live one before the UI thread has removed it.

The UI thread sleeps in `ControlFlow::Wait`. It switches to
`ControlFlow::WaitUntil` only while a cursor blink, a synchronized-update
timeout, a notice, the next frame of a running animation on the screen, or the
next scroll of a selecting drag past the text is pending. A frame is skipped
while the application holds synchronized update mode, for at most 150 ms.

A key press that is sent to the shell requests no frame by itself. The echo
comes back through the reader thread, and its `Signal::Wake` draws the one
frame that shows it. The key press requests a frame only when it changes
something on the UI thread: it clears a selection, returns a scrolled view to
the bottom, or restarts the blink while the cursor is hidden.

One more thread, `dartel-fonts`, scans the system fonts. `main` starts it
before it builds the event loop, and `View::new` joins it after the window
exists, so the scan runs while winit connects to the display and creates the
window.

```mermaid
sequenceDiagram
    participant Main as UI thread
    participant Fonts as dartel-fonts thread

    Main->>Fonts: app scan
    Fonts->>Fonts: Library load
    Main->>Main: read the state file, build the event loop, create the window
    Fonts-->>Main: Library on join
    Main->>Main: Scene new, Gpu new, first frame
```

`App` keeps the handle of that thread for the first window. A later window
starts the thread again before it creates its window. A settings load that
changes `font.family` or `font.fallback` scans on the UI thread, where
`View::apply` builds the new `Scene`. Any other change keeps the `Scene`, and a
new font size or padding goes through `Scene::rescale`, so a color or a
shortcut changed in the settings window costs no scan.

`run` calls `crash::install` before it starts the font scan, so the panic hook
covers every thread above. A panic appends a report to `crash.log` next to the
state file, with the version, the platform, the Unix time, the thread name,
the panic message and location, and a backtrace, and then the previous hook
prints the message to standard error. A panic on the reader thread leaves the
tab without output while the window keeps running, and the report still
names the thread.

## Control socket

While `Config::control` is set, `App` holds a `Control`, which owns the
socket file `control-PID.sock` in the directory of the state file and a
`dartel-control` thread that accepts connections on it. Each connection gets
a short-lived `dartel-request` thread. The `list`, `read`, `send`, `open`,
and `wait` subcommands of the same binary are the clients, in `remote`.

```mermaid
sequenceDiagram
    participant CLI as dartel subcommand
    participant Request as dartel-request thread
    participant UI as UI thread
    participant Term as Term behind a Mutex
    participant Write as dartel-write thread

    CLI->>Request: NUL-separated fields, then shutdown of the write side
    Request->>UI: Call Tabs on the channel, then Signal Control
    UI-->>Request: one Entry per tab with a Handle
    Request->>Term: lock, take the text, the title, or the state, unlock
    Request->>Write: typed bytes through the Handle
    Request-->>CLI: ok, timeout, or error line, then the payload until EOF
```

- `Signal` stays `Copy`. A request that needs the windows sends a `Call` on
  an mpsc channel that `App` drains when `Signal::Control` arrives, and the
  `Call` carries the sender of its own reply. `Call::Tabs` returns an `Entry`
  for every tab, with its window number, tab number, whether it is active,
  and a `Handle`, and the id the next session will take, so an id below it
  names a closed tab. `Call::Open` opens a tab through `View::open` and
  returns its id. The UI thread only clones handles and opens tabs, so a slow
  or silent client never holds it.
- A `Handle` is a clone of the `Arc` that the threads of a session share and
  of the sender of its writer thread. A request thread locks the `Term`
  through it, copies what it needs, and unlocks before it writes to the
  socket. It does not set `frame_waiting`, which belongs to the UI thread.
- `read` takes the span of `Term::tail`, the last lines up to the last row
  with text, and copies it with `Term::text`. `read --output` copies
  `Term::last_output`. `send` puts the bytes on the channel of the writer
  thread, as a key press does. `open` writes the command line to the new
  session right after `Session::spawn`, and the PTY keeps it until the shell
  reads it.
- `wait` locks the `Term` every 100 ms to read `Term::running`,
  `Term::last_status`, and `Term::finished`, the count of `OSC 133 ; D`
  marks, and stops when the command ends, the timeout passes, the shell
  exits, or the socket closes. `Handle::send` keeps the count at the time of
  the input, and `Handle::settled` holds a `wait` until the count has moved
  past it, so a `wait` right after `send` or `open` does not end before the
  shell starts the command.
- The socket opens in `App::new` and after every `App::apply`, the path of a
  load and of a change in the settings window, when the setting is on and no
  `Control` exists, and closes when the setting is off. Dropping `Control`
  sets its stop flag, connects to the socket once so that the blocked accept
  returns, and removes the file. `App::finish` drops it before the event loop
  exits.
- The socket file is created with mode 0600 after a leftover file at the same
  path is removed, and the directory is created with mode 0700 when it is
  missing. The path of the open socket is kept in `Common` beside the session
  counter, and `View::open` passes it to `dartel_pty::login_shell` with the
  session id, which sets `DARTEL_SOCKET` and `DARTEL_SESSION`.
- A request is read with a timeout of 10 seconds and a limit of 16 MiB. A
  reply starts with `ok`, `timeout`, or `error` and a message on one line,
  and the payload of `ok` and `timeout` follows until the end of the stream.

```mermaid
flowchart TD
    cli["dartel list, read, send, open, or wait"] --> parse["Parse the arguments into a Request"]
    parse --> find{"--socket, DARTEL_SOCKET, or one control-*.sock in the state directory"}
    find -- none or several --> fail["One line on standard error, exit 1"]
    find -- found --> connect["Connect, write the Request, shut down the write side"]
    connect --> reply{"First line of the reply"}
    reply -- ok --> out["Payload to standard output, exit 0"]
    reply -- timeout --> late["Payload to standard output, exit 2"]
    reply -- error --> fail
```

## Windows

`App` holds a list of `View`s, one per window. A `View` owns its window, its
`Gpu`, its `Scene`, its tabs, and the state of its prompts, notices, IME
preedit, pointer, and font size, so nothing of one window changes another.

```mermaid
flowchart TD
    event["WindowEvent with a WindowId"] --> find["Find the View whose window has the id"]
    find --> handle["The View handles the event"]
    signal["Signal Wake or Exit with a session id"] --> locate["Find the View and the tab that hold the session"]
    locate --> handle
    menu["Signal Menu with an action, macOS only"] --> focused["Find the focused View"]
    focused --> handle
    handle --> request{"View request set"}
    request -- "Window" --> create["App creates a View from App config"]
    request -- "Apply" --> apply["App applies the config to every View and keeps it"]
    request -- "Settings" --> open["App opens or focuses the settings window"]
    form["WindowEvent for the settings window"] --> settings["Settings runs egui"]
    settings -- "a changed Config" --> keep["App keeps the state file and applies the config"]
    handle --> empty{"Tabs left in the View"}
    empty -- no --> remove["Remove the View"]
    remove --> last{"Views left"}
    last -- no --> quit["Exit the event loop"]
```

- Session ids come from one counter in the `Rc<Common>` that `App` hands to
  every `View`, so an id names one session in the whole process, and `App`
  finds the tab of a signal by its id across all windows. `Common` also holds
  the path of the open control socket for the shells of new tabs.
- `View::seen` is the time the window was created or last gained the focus,
  and `dartel open` without a known session picks the window where it is
  latest.
- A `View` cannot reach the event loop or the other windows. A shortcut or a
  prompt that needs them sets `View::request`, and `App` takes it after the
  key event.
- The new-window shortcut requests a window that starts in the directory
  `View::directory` gives for the active tab, the rule a new tab uses. `App`
  builds the `View` from its own `Config`, so the window has the size in cells
  of the settings and the font size of the settings.
- A settings load requests `Apply` with the loaded `Config`, and a change in
  the settings window returns its `Config` to `App`, which first writes it to
  the state file through `dartel_config::keep`. Both end in `App::apply`, which
  runs `View::apply` on every window, gives the `Config` to the settings
  window, and replaces its own `Config`, which later windows start from.
- `View::apply` keeps the font size that a zoom shortcut set in the window
  while the font size of the settings stays the same, so a color or a shortcut
  change leaves every zoom alone.
- The close request of a window calls `Session::close` for each of its tabs.
  A window whose last tab closed is removed, and the event loop exits after
  the last window.
- Each `Gpu` creates its own wgpu instance, adapter, and device. `Gpu::new`
  picks the adapter for the surface of its window and builds the pipeline for
  the format of that surface, and the atlas and the uniform buffer hold the
  glyphs of one `Scene` and the size of one window.
- While any window waits for a timer, the event loop wakes at the earliest
  deadline of all windows and requests a frame from each window that has one.
- On macOS, `menu::Bar` builds the menu bar with `muda` when `App` resumes,
  with one item for each `Action` whose id is the name of the action. The
  handler of `muda` sends `Signal::Menu` with the action through the event loop
  proxy, and `App::command` runs `View::perform` on the focused window and then
  serves its request, as after a key event. `View::shortcut` calls the same
  `View::perform`, so a menu item and a shortcut do the same thing.
- `Bar::bind` turns each `Shortcut` of `Config::keys` into the key equivalent
  of its item, at start and after every settings load. AppKit matches key
  equivalents before the key reaches the input method and the window, so a
  shortcut on a menu item works while an IME is composing, and its key press
  never reaches `View::key`.
- `App::about_to_wait` gives the Allow Mouse Reporting item the state of
  `Tab::mouse` of the active tab of the focused window. `Bar::check` keeps the
  last state and calls into AppKit only when it changes.
- `Bar::install` takes the language and labels the items from `words` and
  the menu titles in `menu.rs`. A change of `Config::language` builds the
  menu bar again, with the check mark it had.
- While the settings window has focus, `App::command` gives Paste and Copy to
  its text fields as egui events, Close Tab closes it, and Settings does
  nothing. Key equivalents never reach that window, so without this a
  Command+V there would paste into a terminal.

## Settings window

`App` holds at most one `Settings`, which owns a second winit window, a
`Form`, an egui `Context`, and an `egui_winit::State`.

- `Form` is the painter. `gpu::Link` creates the wgpu instance, surface,
  device, and queue for a window, and both `Gpu::new` and `Form::new` use it.
  `Form::draw` applies the texture deltas of egui, draws the tessellated
  primitives with `egui_wgpu::Renderer`, and frees the textures egui released.
  It drains the deltas on every path, because egui panics when a delta with
  entries is dropped.
- The window opens from the `Scene` of the window that asked. `Scene::families`
  lists every installed family with whether it is monospaced, and
  `Scene::interface_fonts` gives egui the faces it draws with: the interface
  fonts of the platform, the font of the terminal, and the fallback fonts for
  Japanese. egui has no font of its own here, because its default fonts are
  turned off.
- `Settings::draft` is the `Config` the controls edit. After a frame,
  `Settings::redraw` returns the draft as soon as it differs from the applied
  `Config` and no control is being dragged, so dragging a number or a color
  applies once, at the release.
- A shortcut field is checked on focus loss through `Config::with`, so the
  window accepts the shortcuts a load accepts, with the same message.
- egui runs only on an event of the settings window or at the repaint
  deadline that egui returns, which `App::about_to_wait` adds to the deadlines
  of the terminal windows.
- egui-winit is built without its clipboard. On Linux, a paste key fills its
  clipboard from `clipboard::read` before the event reaches it, and a copy in
  egui goes to `clipboard::write`.

## Tabs

One window holds a list of tabs and draws the active one. A tab is a session
with its own title, selection, and search state. The window, the `Gpu`, and
the `Scene` are shared by all tabs of the window.

```mermaid
flowchart TD
    key["Command+T or Ctrl+Shift+T"] --> spawn["Spawn a session with the next id"]
    spawn --> active["The new tab becomes the active tab"]
    click["Click on a tab"] --> active
    digit["Command or Ctrl+Shift with a digit"] --> active
    cycle["Command or Ctrl+Shift with Left or Right"] --> active
    shut["Command+W or Ctrl+Shift+W"] --> close
    active --> stale["Scene drops its cached rows"]
    wake["Signal Wake with a session id"] --> which{"Session of the active tab"}
    which -- yes --> frame["Request a frame"]
    which -- no --> drain["Take the title, the clipboard text, the bell, and the running state"]
    exit["Signal Exit with a session id"] --> close["Remove the tab and reap the shell"]
    close --> left{"Tabs left"}
    left -- yes --> active
    left -- no --> quit["Close the window"]
```

- Every session has an id, and `Signal::Wake` and `Signal::Exit` carry it, so
  a signal finds its window and its tab after other tabs and windows have
  closed.
- A wake-up from a background tab draws no terminal content. The UI thread
  takes the title change, the clipboard request, the bell, the progress
  change, and `Term::running` from that `Term` and redraws only when the tab
  label, the tab state, or the progress changed.
- `Term::take_progress_change` reports every `OSC 9 ; 4`, a repeated value
  included, and the clearing at `OSC 133 ; A` and at a full reset.
  `Tab::progress` keeps the reported `Progress` with the time it arrived, and
  `View::progress` holds the shown one of each tab for the `Overlay`. `Term`
  has no clock, so the 15 second timeout lives in `View`: `View::deadline`
  includes the earliest expiry, and `redraw` drops every expired progress
  before it composes.
- `Tab::running` copies `Term::running`, and `Tab::attention` is set by a bell
  that rings while the tab is in the background or its window has no focus.
  Selecting the tab in a focused window, or focusing the window of the active
  tab, clears it. `View::states` holds one `TabState` per tab for the
  `Overlay`, with `Attention` ahead of `Running`. `redraw` reads the active
  tab before it composes, and `wake` reads a background tab.
- The previous-tab and next-tab actions step the active index by one and wrap
  around at the ends, and do nothing with one tab.
- The tab bar is drawn while two or more tabs are open. It takes one cell
  height plus the padding at the top of the window, so opening the second tab
  and closing it resize every session.
- `View::arrange` calls `Scene::balance` with the window height after
  `Scene::show_tabs`. The height that the padding, the tab bar, and the whole
  lines leave over is split by `slack`, half of it above the grid in
  `Scene::lift` and the rest below, so the last line never sits on the full
  leftover. `Scene::top` adds the lift, and every vertical position of the
  grid, the overlays, and `Scene::cell_at` goes through `Scene::top`. A change
  of the lift marks the scene stale.
- Every session is resized with the window, so a background tab has the right
  size when it becomes active.
- Closing a tab calls `Session::close`. The shell is reaped at once when it has
  exited. Otherwise its process group gets `SIGHUP`, and a `dartel-reap`
  thread waits for it.
- A new session starts in the directory that the shell of the active tab
  reported with OSC 7, when the host in the report is empty, `localhost`, or
  the name of this machine. `Term::directory` holds the report.
- `Session::spawn` and `Session::resize` pass the cell size in pixels to
  `Term::set_cell_size`, and the PTY window size carries the pixel size of the
  text area, so applications can size images.

## Settings

`dartel-config` holds the settings. The TOML file is read only when the user
asks for it, and the result is kept in a binary state file that start-up
decodes without parsing text.

```mermaid
flowchart LR
    file["TOML file"] -- "load" --> parse["toml parse and Config from_toml"]
    parse --> state["State file, written by Config encode"]
    parse --> live["Every running window, through View apply"]
    state -- "start-up, Config decode" --> config["Config"]
    config -- "save, Config to_toml" --> file
    config --> window["Settings window"]
    window -- "keep" --> state
    window --> live
```

- `Config::settings` parses the output of `Config::to_toml` and flattens it
  into one `Setting` per key in file order, with the value as the user types
  it: text without quotes, numbers as written, and the fallback fonts joined
  by commas. `Config::with` writes a TOML document of one table and one key
  from a typed value, in the form the key had in that output, and applies it
  to a copy of the `Config` through the same section functions that
  `Config::from_toml` uses. The settings window checks shortcuts with it.
- `dartel_config::keep` writes the state file, and both `load` and the
  settings window go through it. The settings window never writes the TOML
  file.
- `Config::language` is `[interface] language`, `"en"` or `"ja"`, and one byte
  of the state file after the shortcuts. `words::words` gives the strings of
  the settings window, the prompts, and the notices for it, and error
  messages stay in English.
- `Config::control` is `[control] enabled`, a boolean, and one byte of the
  state file after the language, `0` or `1`. `Config::settings` shows it as
  `true` or `false`, and `Config::with` accepts only those two words for it.

- `toml::parse` is a single pass over the bytes of the input. Keys and
  unescaped strings borrow from the input. A table is a vector of entries in
  file order, and each entry records its line for error messages.
- The parser follows TOML 1.0 and reads tables, arrays of tables, dotted keys,
  inline tables, arrays, the four string forms, integers in four bases, floats,
  booleans, and date-times. A date-time is checked for its shape and the range
  of each field and is kept as text. Nesting is limited to 64 levels.
- The parser was run over the TOML 1.0 file list of toml-test, as packaged in
  `toml-test-data` 2.14.1. It accepts the 208 valid cases with the expected
  values and rejects the 501 invalid cases. The cases with invalid UTF-8 are
  rejected when the file is read as a string, before the parser runs. The
  corpus is not a dependency of this repository.
- `Config::from_toml` starts from the defaults and rejects an unknown key, a
  wrong type, and a value outside its range, each with the line number.
- `Config::keys` holds parsed shortcuts, one `Option<Shortcut>` for each
  `Action`. A `Shortcut` is a `Modifiers` bit set and a `Key`, which is a
  lowercase ASCII character or a `Named` key. `dartel-config` has no window
  dependency, so these types are its own, and the binary maps them to winit
  keys. The defaults differ only in the primary modifier, `PRIMARY`, which is
  `cmd` on macOS and `ctrl+shift` on Linux.
- The `[keys]` table is applied entry by entry, and then every entry of the
  table is checked against the shortcuts of all actions, so two actions can
  swap shortcuts in one file. A clash is reported at the later entry with the
  names of both actions.
- `Config::font_fallback` holds the names of `font.fallback` in file order, at
  most 16 names of 1 to 255 bytes each, so the count and each length fit in
  one byte of the state file.
- `Config::encode` writes a magic that includes a format number, the fixed
  width fields in little-endian order, two bytes for each action, the fallback
  fonts, and the font family. The two bytes are the modifier bits and the key,
  which is the ASCII byte of a character or `0x80` plus the index of a named
  key, and two zero bytes mean no shortcut. The fallback fonts are one byte for
  the count, then a length byte and the UTF-8 bytes of each name. The font
  family takes the rest of the file. `Config::decode` returns `None` for
  another magic, a short input, a value outside its range, a byte that names
  no key, two actions with one shortcut, more than 16 fallback fonts, an empty
  fallback name, or a name that is not UTF-8, and start-up then uses the
  defaults.
- `Locations::resolve` places the TOML file under `XDG_CONFIG_HOME` and the
  state file under `XDG_STATE_HOME`, with `~/.config` and `~/.local/state` as
  fallbacks on both platforms.
- `save` and `load` are the only writers. The `dartel config save` and
  `dartel config load` subcommands and the two prompts in the window call the
  same functions.
- A load in a window is applied to every window. Each one rebuilds its
  `Scene` for the font, the fallback fonts, and the padding, sets the palette
  of every `Term` through `Term::set_palette`, and resizes every session. It
  replaces `View::config`, and the next key event reads the new shortcuts from
  it. `App` keeps the loaded `Config` too, so windows opened later use it.
  The scrollback limit applies to tabs opened after the load, and the window
  size in cells applies to windows opened after the load.

## Parsing

`vt::Parser` is a byte-driven state machine. Most output is plain text, so the
`Ground` state has a bulk path. `scan::printable_run` returns the length of the
leading run of bytes in `0x20..=0x7E`, and the parser hands that whole run to
`Perform::print_ascii` in one call. `Ground` stays in one loop over the read
buffer while it sees text, C0 controls, and complete CSI sequences. A run of
multibyte characters is decoded into batches of up to 32 characters for
`Perform::print_chars`. `CsiEntry` and `CsiParam` read digits and separators
in one loop and leave every other byte to the single-byte step. Three string
states take their bytes in bulk too. `OscString` and `ApcString` copy their
payload into one buffer, and `DcsPassthrough` hands each run of data to
`Perform::put`. An application program command ends in `Perform::apc_dispatch`
with its whole payload. Every other state consumes one byte per step.

```mermaid
stateDiagram-v2
    [*] --> Ground
    Ground --> Escape: ESC
    Escape --> Ground: final byte
    Escape --> EscapeIntermediate: intermediate byte
    EscapeIntermediate --> Ground: final byte
    Escape --> CsiEntry: CSI introducer
    CsiEntry --> CsiParam: parameter byte
    CsiEntry --> CsiIntermediate: intermediate byte
    CsiParam --> CsiIntermediate: intermediate byte
    CsiEntry --> Ground: final byte
    CsiParam --> Ground: final byte
    CsiIntermediate --> Ground: final byte
    CsiParam --> CsiIgnore: misplaced private marker
    CsiIntermediate --> CsiIgnore: parameter byte
    CsiIgnore --> Ground: final byte
    Escape --> OscString: OSC introducer
    OscString --> Ground: BEL
    OscString --> Escape: ESC
    Escape --> DcsEntry: DCS introducer
    DcsEntry --> DcsParam: parameter byte
    DcsEntry --> DcsIntermediate: intermediate byte
    DcsParam --> DcsIntermediate: intermediate byte
    DcsEntry --> DcsPassthrough: final byte
    DcsParam --> DcsPassthrough: final byte
    DcsIntermediate --> DcsPassthrough: final byte
    DcsEntry --> DcsIgnore: colon
    DcsParam --> DcsIgnore: colon or private marker
    DcsIntermediate --> DcsIgnore: parameter byte
    DcsPassthrough --> Escape: ESC
    DcsIgnore --> Escape: ESC
    Escape --> ApcString: APC introducer
    ApcString --> Escape: ESC
    Escape --> SosPmString: SOS or PM introducer
    SosPmString --> Escape: ESC
```

`CAN` and `SUB` return any state to `Ground`. `ESC` restarts a sequence from
any state.

UTF-8 is decoded by `hc_internal::grep::bytes::decode`. An invalid sequence
becomes one U+FFFD per maximal subpart. A sequence cut by the end of a read
buffer comes back as `Decoded::Incomplete`, and it is kept in a four-byte
`pending` array and completed by the next `advance` call.

Limits keep hostile input bounded. A CSI sequence keeps 32 parameters and 2
intermediates. An OSC string keeps 16 parameters, and an OSC or APC string
keeps 16 MiB of payload.

## Terminal state

```mermaid
classDiagram
    class Term {
        Grid grid
        Grid inactive
        StyleTable styles
        Pen pen
        Palette palette
        Modes modes
        Graphics graphics
        Damage damage
        usize display_offset
    }
    class Grid {
        Vec~Row~ rows
        usize head
        usize lines
        usize cols
        usize history_limit
    }
    class Row {
        Vec~Cell~ cells
        Box~Extras~ extras
        u16 used
        bool wide
        bool wrapped
        u8 tags
    }
    class Extras {
        Vec marks
        Vec~Tile~ tiles
    }
    class Cell {
        u64 bits
    }
    class StyleTable {
        Vec~Style~ styles
        HashMap ids
        Array recent
    }
    class Damage {
        Vec~bool~ lines
        bool full
        usize shift
    }
    Term *-- Grid
    Term *-- StyleTable
    Term *-- Damage
    Grid *-- Row
    Row *-- Cell
    Row o-- Extras
    Cell ..> StyleTable : StyleId is an index
```

- `Cell` is one `u64`. The low 32 bits hold the code point, the next 16 hold
  the `StyleId`, and the bits above them are the flags for wide characters,
  the spacer cell after a wide character, and attached combining marks. The
  default cell is zero.
- `Row` stores combining marks outside the cells, as `(column, char)` pairs,
  with at most 8 marks per cell, and `tiles` holds the parts of images that
  the row shows. Both live in `Extras`. A row allocates it for its first mark
  or tile and frees it when both are empty, so `Row::extras` is `None` for a
  row of plain text and a `Row` is 40 bytes. `Row::marks` gives the marks of
  one cell, and `Row::mark_entries` gives all pairs of the row in the order
  they were added. `wrapped` records that the row
  continues on the next row, and `tags` holds the shell marks of the row.
- `Row::used` counts the leading cells that may differ from the default cell,
  so clearing a row and erasing to the end of a line write only those cells.
  `Row::wide` records that the row may hold a wide character. A write looks
  for a wide character to split only when `wide` is set and the write starts
  inside the used cells, and it looks at marks and tiles only when the row has
  `Extras`.
- `Grid` is a ring of rows, a `Vec<Row>` and the index `head` of its oldest
  row. The last `lines` rows are the screen and the rows before them are
  scrollback. When scrollback is full, a line feed at the bottom clears the
  oldest row and advances `head`, so that row becomes the last row without a
  move. Scrolling inside a region rotates that part of the `Vec`. A change to
  the number of rows first rotates the ring until `head` is zero.
- `Term` owns two grids, one for the primary screen and one for the alternate
  screen. `grid` is whichever is active and `inactive` is the other, and
  switching screens swaps them. The alternate grid keeps no scrollback.
- A `Color` is one `u32`. The top byte tells the default color, a palette
  index, and a direct color apart, and the low bytes hold the index or the
  three channels.
- `StyleTable` interns each distinct `Style`. The key joins the three colors,
  the attributes, and the link id into a `u128` without converting them. A
  `StyleId` is a `u16`, and when the table is full, `Term` rebuilds it from
  the styles that cells still reference. A direct-mapped array of 16 recent
  keys answers a repeated lookup before the hash map.
- `Pen` defers interning. SGR sequences only change `pen.style` and mark the
  pen as stale, and the style is interned when the next character is written.
- `Damage` marks the lines a frame has to rebuild. Scrolling the view or
  resizing sets `full`.
- A linefeed that scrolls the whole screen keeps `full` clear. The marks move
  up with their rows, the rows that came in at the bottom are marked, and
  `shift` counts the rows the screen moved since the last frame. `full` is set
  instead when the screen moved by its whole height, when a scroll region is
  set, or while the view shows history. While `full` is set, a scroll only
  reads the flag.

Printable ASCII takes a short path through `Term::write_ascii`. While insert
mode is off and the active character set is ASCII, a run is copied into the
row in one loop per line without a width lookup. Other characters arrive in
runs through `Term::write_chars`. Under the same two conditions it writes the
characters that end before the last column into the cursor row in one loop. A
character that needs a wrap, reaches the last column, or has no width goes
through `Term::write_char`, which handles width, wide characters at the right
margin, and combining marks. A range check decides the width of the common
CJK, Latin, Greek, Cyrillic, and box drawing characters before the
`unicode-width` table is read.

Resizing rewraps the primary screen when the column count changes. Rows joined
by `wrapped` are merged into logical lines and split again at the new width,
and the cursor follows its cell. The alternate screen is truncated or padded
instead, because full-screen applications redraw it themselves.

## Shell marks, links, and the working directory

- OSC 133 writes shell marks into `Row::tags`. `A` tags the cursor row as a
  prompt and `C` tags it as the start of output. `D` with an exit code other
  than 0 tags the nearest prompt row at or above the cursor as failed. A
  reflow moves the tags of a logical line to its first row, and the marks are
  ignored on the alternate screen.
- `C` sets `Term::running`, and `A` and `D` clear it. A full-screen
  application that a command started keeps it set, because the marks are
  ignored on the alternate screen.
- `D` sets `Term::last_status` to its exit code when the code is a number
  that fits in an `i32`, and to nothing otherwise, and `C` clears it. The
  field is an `Option<i32>` because an `Option<i64>` took the first place in
  the layout of `Term`, ahead of the `StyleTable`, and `Term::intern` paid
  one more instruction per call to reach the table.
- OSC 9 with a message and OSC 777 with `notify` set the same flag as the
  bell. OSC 9 with `4` as its first parameter reports progress instead:
  `Term::progress_command` sets `Term::progress` from the state and the
  value, keeps the previous value for an error, a pause, or an indeterminate
  state without one, caps the value at 100, and ignores an unknown state. `A`
  clears the progress.
- `Term::prompt_before`, `Term::prompt_after`, and `Term::last_output` read
  the tags for the prompt shortcuts and the copy of the last output. `Scene`
  draws a bar in palette color 9 in the left padding of a failed prompt row.
- `C` with a `cmdline_url` parameter of at most 4096 decoded bytes keeps the
  command line in the `Extras` of the output row, beside the marks and the
  tiles. A reflow moves it with the tags to the first row of the logical
  line, `Row::clear` and `Row::reset` drop it with the tags, and
  `Row::prune` keeps `Extras` while it is set.
- `Term::focused_command` names the output row of the command that the
  command actions work on: the last one at or above the cursor while the view
  is at the bottom, and otherwise the first output row after the prompt at or
  above the first visible line, up to the next prompt. `Term::output_of`
  gives the span of its output, `Term::command_line` its command line, and
  `Term::sticky_line` the row above it while that row is above the screen
  and the first visible line is still in the output.
- OSC 7 stores the host and the percent-decoded path of a `file` URL, and
  `Term::directory` returns them.
- The scripts in `crates/dartel/shell` print these marks for zsh, bash, and
  fish. `include_str!` embeds them in the binary, and `dartel shell NAME`
  prints one. `Session::spawn` passes `std::env::current_exe` to
  `dartel_pty::login_shell`, which sets `DARTEL_BIN` to that path when it is
  absolute and removes the variable otherwise, so the line in a startup file
  finds the executable inside `Dartel.app`. It also sets `DARTEL_SESSION` to
  the session id, and `DARTEL_SOCKET` to the path of the control socket
  while it is open, and removes `DARTEL_SOCKET` otherwise.
- Each script prints `A` from the hook that runs before the prompt and `C`
  from the hook that runs before a command: `precmd` and `preexec` in zsh,
  `PROMPT_COMMAND` and `PS0` in bash, and the `fish_prompt` and
  `fish_preexec` events in fish. The command hook sets a flag, and the
  prompt hook prints `D` with the exit status only while the flag is set, so
  an empty command line and the first prompt print no `D`. The prompt hook
  prints OSC 7 when `PWD` differs from the last reported directory. The path
  keeps ASCII letters, digits, and `/ . _ ~ -`, and every other byte becomes
  `%XX`. The host is `$HOST`, `$HOSTNAME`, or `$hostname`, which Dartel
  compares with the `uname` node name. bash prepends its hook to
  `PROMPT_COMMAND` so that `$?` is still the status of the command, and its
  `PS0` sets the flag through an arithmetic expression in a substring length
  that expands to nothing. A bash without `PS0` prints neither `C` nor `D`.
- OSC 8 interns the URI in a table of `Term` and stores its id in the `Style`,
  so a link adds no bytes to a cell. The table holds 65535 URIs of at most
  4096 bytes each, and `Scene` underlines the cells that carry a link id.
- `Term::target_at` resolves a point for a modified click. A cell with an OSC
  8 link gives that link when its scheme is `http`, `https`, `ftp`, `file`, or
  `mailto`, and nothing otherwise. Without a link, `dartel_search::url_at`
  looks for a URL around the point in the logical line, and the word under
  the point is the last candidate, as a path. `opener` runs `open` or
  `xdg-open` and waits for it on a `dartel-open` thread.
- `Term::link_at` gives the same target with its span, and `Term::target_at`
  is that target alone. An OSC 8 link covers the run of cells around the
  point with the same link id, through `Term::run_at`, which also finds the
  word of `Term::word_at`. A URL covers the cells of its byte range in the
  logical line, and a path covers the cells of the path that `path_candidate`
  keeps, both mapped back by `Term::reach`. While the modifier of a link
  click is held and the pointer is in the window, `View::redraw` asks
  `View::hovered` for the span, which keeps a path only when
  `opener::resolve` finds it on disk, and passes it as `Overlay::link`.
  `View::hovered` locks the terminal only for `Term::link_at` and checks the
  disk after the lock is released. `Scene::compose_link` shades the span and
  underlines it in palette color 12 after the search matches. A change of the
  modifiers, a pointer move with the modifier held, and the pointer leaving
  the window request a frame.
- `Term::tail` gives the span of the last lines up to the last row with an
  occupied cell, so the blank rows at the bottom of the screen are left out,
  and `dartel read` copies it with `Term::text`.
- `Term::text` copies a `Stream` selection and ends a row with `\n` unless it
  is `wrapped`. `Term::block_text` copies a `Block` selection, takes the
  columns of `Term::block_columns` from every row, and puts `\n` between rows.
  Both stop a row at its last occupied cell and keep combining marks with
  their cell.
- `Term::word_at` and `Term::line_at` give the spans of a double click and a
  triple click. A word ends at a space, a tab, or one of
  `` " ' ` ( ) [ ] { } < > | ; , ``.

## Keyboard protocol

`Term` keeps a stack of kitty keyboard flags for each screen, with at most 16
entries, and `Term::keyboard` returns the flags on top. `CSI > u` pushes,
`CSI < u` pops, `CSI = u` changes the top entry, and `CSI ? u` reports it.

`keys::encode` is the encoder and has no window dependency. It takes a
`Stroke`, which names the key, its shifted and base-layout forms, the text it
types, the modifiers, and whether it was pressed, repeated, or released, and
it returns bytes, `Legacy`, or `Nothing`. `input` in the binary builds the
`Stroke` from a winit event, and on `Legacy` it falls back to the encoding
used without the protocol. Caps Lock and Num Lock are not reported as
modifiers.

## Images

Sixel and the kitty graphics protocol end in the same structure. `dartel-image`
decodes the data into RGBA pixels, `Term` turns one placement into one
`Picture` and cuts it into tiles, one per row, and `Scene` turns each tile into
a quad.

```mermaid
flowchart TD
    apc["APC that starts with G, through Perform apc_dispatch"] --> keys["Parse the control keys"]
    keys --> more{"More chunks follow"}
    more -- yes --> keep["Decode the base64 of the chunk and keep the bytes"]
    keep --> keys
    more -- no --> load["Inflate, then read RGB, RGBA, or PNG"]
    load --> store["Keep the image under its id"]
    store --> place["Crop, scale, and premultiply into a Picture"]
    dcs["DCS with final byte q, through Perform hook, put, and unhook"] --> sixel["Decode the Sixel data"]
    sixel --> place
    place --> tiles["One Tile on each Row the picture covers"]
    tiles --> quads["Scene builds one quad per tile"]
    quads --> draw["Gpu draws each Picture from its own texture"]
```

- `dartel-image` has no dependency. `inflate` reads stored, fixed, and dynamic
  blocks and stops at an output limit. `png` checks the checksum of every
  chunk and reads every color type and bit depth, the five filters, and Adam7
  interlacing, and it keeps the high byte of 16-bit samples. `sixel` paints
  into rows that grow as the data moves right and down.
- A `Picture` is the premultiplied RGBA pixels of one placement at its display
  size, with a serial number that orders the pictures of one `Term`.
  `Image::premultiplied` crops the source rectangle and scales it by averaging
  the source pixels under each output pixel.
- A `Tile` is the part of a `Picture` that one row shows. It holds the first
  column, the offset inside the cell, the source rectangle, and the cell size
  at placement. Tiles live in `Row`, so scrolling, the scrollback limit, and
  reflow move and drop them with their row.
- Tiles of the kitty protocol stay when cells are written or erased, and
  `Row::clear`, which the partial forms of erase display use, keeps them.
  Sixel tiles are fragile. `Row::release` cuts the written columns out of
  them, and `Row::clear` drops them. `Row::reset`, which runs when a row is
  recycled or the whole screen is cleared, drops every tile.
- A kitty placement moves the cursor as kitty does, right by the columns of
  the placement and down to its last row. The protocol text says down by the
  number of rows. A Sixel image leaves the cursor on the row below the image,
  in the column where the image started.
- Each chunk of a kitty transfer is decoded from base64 on its own, because
  chafa pads every chunk. A transfer keeps at most the bytes of one image of
  4096 by 4096 pixels.
- `Term` keeps the transmitted images by id, the newest id for each image
  number, and a weak reference to every placed `Picture`. Both sets are held
  to 256 MiB by dropping the oldest entries. The frames of animations count
  toward the images.
- Replies to graphics commands and to `CSI 14 t` and `CSI 16 t` go through the
  reply buffer that other queries use. The window sets the cell size with
  `Term::set_cell_size`.
- Relative placements, the indexed formats, feature queries, and transmission
  through files or shared memory are refused, with an `EINVAL` reply when the
  command names an image. `umt_from_base64` returns a UTF-8 string, so image
  payloads are decoded by `dartel_image::base64` instead.

### Unicode placeholders

A virtual placement holds a `Picture` and puts no tile on any row. The cells
that show it are ordinary text, the character U+10EEEE with its colors and
combining marks, so the edits, the erases, the scrolling, and the reflow of
text move and drop them without any graphics code. `Scene` asks `Term` for
the tiles of those cells when it rebuilds a line.

```mermaid
flowchart TD
    create["a=p or a=T with U=1"] --> fit["Scale the image into c by r cells"]
    fit --> keep["Keep a Virtual with the image id, the placement id, the Picture, and the cell size"]
    text["U+10EEEE and its marks, written as text"] --> row["Cells and marks of a Row"]
    compose["Scene compose, after compose_rows"] --> any{"Term has a virtual placement"}
    any -- no --> done["Return"]
    any -- yes --> lines["Each line that compose_rows rebuilt"]
    lines --> walk["placeholder seats walks the cells from left to right"]
    row --> walk
    walk --> find["Newest Virtual with the image id and the placement id"]
    keep --> find
    find --> tile["One Tile of one cell from its Picture"]
    tile --> quads["Picture quads of the line in Scene"]
```

- `Graphics::virtuals` holds the virtual placements in the order they were
  made. A `Virtual` keeps a strong reference to its `Picture`, which counts
  toward the 256 MiB of displayed pictures and records a `Showing`, so the
  frames of an animation and the quota reach it as they reach a placement on
  the rows.
- `Row::combine` keeps the marks of a placeholder cell in `Extras` and leaves
  the marked flag of the cell clear. `Scene::compose_row` draws marks only for
  a marked cell, and `Term::text` and `Term::search` read them only for a
  marked cell, so the marks of a placeholder are neither drawn nor copied.
  `Scene::rasterize` gives U+10EEEE an empty glyph without a font lookup, and
  the glyph cache keeps it like any other.
- `placeholder::seats` reads the cells up to `Row::used` once. It collects
  the first three marks of every cell from `Extras`, maps each through the
  diacritic table to a number, and keeps the row, the column, the most
  significant byte, and the foreground and underline colors of the previous
  placeholder cell. A cell that is not a placeholder clears that state. The
  low 24 bits of the foreground color and the most significant byte make the
  image id, and the low 24 bits of the underline color are the placement id.
- A cell without marks takes the row, the next column, and the high byte of a
  previous cell with the same two colors. A cell with a row alone takes the
  next column and the high byte when the row matches too, and a cell with a
  row and a column takes the high byte when the column follows the previous
  one. Otherwise the missing values are zero.
- A cell whose rectangle lies outside the `Picture` of its placement, or whose
  image has no virtual placement, gives no tile.
- `Term::placeholder_tiles` returns at once when there is no virtual
  placement, so `Scene::compose` pays one check for terminals without them.
  Creating, replacing, and deleting a virtual placement set `damage.full`, and
  a frame change of its image sets it too, because any line can hold its
  cells.
- `a=d` removes virtual placements only for `i`, `n`, and `r` and their
  uppercase forms. An uppercase delete keeps the image data while a virtual
  placement of the image remains. Sending the image again, a placement with
  the same image and placement ids, dropping the image at the quota, and
  dropping its `Picture` at the quota of displayed pictures remove it.
- `Term::animate` counts an image as visible when a placeholder cell on the
  screen shows it, so an animation seen only through placeholders plays.

### Animation

The image stored under an id is the root frame. `a=f` adds the other frames,
`a=a` controls playback, and `a=c` copies rectangles between frames. `Term`
has no clock. The UI thread passes the time to `Term::animate`, which shows
the frames that are due and returns the time of the next change.

```mermaid
flowchart TD
    frame["a=f, chunks joined as for a=t"] --> canvas["Canvas: frame c, frame r, or the color Y"]
    canvas --> paint["Blend or replace the data at x, y"]
    paint --> keep["Keep the frame beside the root frame"]
    control["a=a"] --> state["State, loop count, current frame, gaps"]
    compose["a=c"] --> copy["Blend or replace a rectangle of frame r onto frame c"]
    redraw["UI thread draws a frame"] --> animate["Term animate with the time"]
    animate --> visible{"Running animation with a tile on the screen"}
    visible -- no --> none["No deadline"]
    visible -- yes --> due{"Gap of the current frame passed"}
    due -- yes --> next["Next frame, then swap the Picture of every placement"]
    due -- no --> deadline["Deadline at the end of the gap"]
    next --> deadline
    deadline --> wait["ControlFlow WaitUntil the earliest deadline"]
```

- An `Animation` holds the frames after the root frame as full-size straight
  RGBA `Image`s with their gaps, the current frame, the state, the loop count,
  the number of passes played, and the time the current frame was first shown.
  `Graphics::animations` keys it by image id. A new frame is drawn once, when
  its command arrives, so a frame never refers to another one later.
- Each placement of a kitty image with an id records a `Showing`, which holds
  a weak reference to its `Picture` and the source rectangle and sizes that
  scaled it. Showing another frame builds a new `Picture` from that frame with
  the same serial number and size, swaps it into the tiles that held the old
  one, and marks the visible rows that changed through `Damage`. The scaling
  runs under the lock of the `Term`, once per placement and frame change.
- `Term::animate` returns at once when no image has animation state. Otherwise
  it looks only at the images with a tile on a visible row. A stopped
  animation or one that waits for frames at the end gives no deadline, and a
  frame with a gap of zero or less is passed over in the same call. The root
  frame has a gap of zero until `a=a` sets one, and a new frame has 40 ms.
- The state starts stopped. `s=3` loops, `s=2` waits at the last frame for
  more frames, and `s=1` stops and resets the passes played. `v=1` loops
  forever, and `v=n` plays `n - 1` passes and stops on the last frame. The
  first call after a start shows the current frame from that time on.
- `a=a` gets a reply only when it fails. kitty answers it only when the image
  is missing, and `kitten icat` sends its control commands without `q` and
  reads no reply, so an `OK` would reach the shell as typed input.
- An animation off the screen or in a background tab does not move. When it
  comes back into view, it moves on by at most one pass and counts its gap
  again from that call.
- A frame that would make the root frame and the frames of one image larger
  than the quota is refused with `ENOSPC`. A new frame moves its image to the
  newest end of the order that the quota drops from.
- `a=d` with `d=f` or `d=F` and an image id or number removes every frame
  except the root frame and shows the root frame. Sending the image again or
  freeing its data drops its animation state.
- The window keeps the deadline that `Term::animate` returned for its active
  tab. It is one of the deadlines of `View::deadline`, so the event loop wakes
  for it and requests a frame, and a window without a running animation on
  the screen wakes no more often than before. The wake clears the kept
  deadline and the frame it requested sets the next one, so a window whose
  frame is not drawn does not wake for the animation again.

### The icat subcommand

`dartel icat FILE...` is the sending side of the kitty graphics protocol. It
runs in a shell inside a terminal, writes escape codes to standard output, and
never opens a window. `dartel-icat` builds the bytes, and `main` reads the
files and writes them.

```mermaid
flowchart TD
    file["Bytes of one file"] --> size{"png size reads a header"}
    size -- no --> format["Error Format"]
    size -- yes --> small{"Both sides at most MAX_SIDE"}
    small -- yes --> wide{"Wider than the window"}
    wide -- yes --> columns["PNG as it is, f=100 with c set to the columns"]
    wide -- no --> plain["PNG as it is, f=100"]
    small -- no --> huge{"A side past LARGEST"}
    huge -- yes --> large["Error Large"]
    huge -- no --> decode["png decode_within, then Image scaled"]
    decode --> pixels["RGBA pixels, f=32 with s and v"]
    columns --> chunks["Base64 in chunks of 4096 characters, m=1 on all but the last"]
    plain --> chunks
    pixels --> chunks
```

- `Window::of` reads the columns and the pixel width of the terminal from the
  window size of standard output. A `Window` keeps the columns and the width
  of one cell. Without one, as when the output is a pipe, an image keeps its
  size.
- A PNG that the terminal can decode is sent as it is, so the command does
  not inflate it. When it is wider than the window, `c` names the columns of
  the window and the terminal computes the rows from the aspect ratio.
- `MAX_SIDE` is the limit of the terminal, so an image past it is decoded by
  the command. `png::decode_within` takes the side limit, 16384 pixels here,
  and `Image::scaled` shrinks the image to the width of the window and
  `MAX_SIDE` on each side by averaging the covered pixels, weighted by alpha.
- Every command carries `q=2`, because the command reads no reply and a reply
  would reach the shell as typed input.
- The image starts with a carriage return. A newline follows only when the
  image stops short of the last column, because a placement that reaches it
  moves the cursor to the next line.

## Search

`Term::search` flattens scrollback and screen into one byte buffer. A row that
is not `wrapped` ends with `\n`, so a match can cross a soft wrap and cannot
cross a hard line break. Byte offsets of matches are mapped back to line and
column, which accounts for wide characters and combining marks.

```mermaid
flowchart LR
    rows["Rows of scrollback and screen"] --> flat["One byte buffer with row start offsets"]
    flat --> big{"1 MiB or more and two or more workers"}
    big -- no --> single["Scan on the calling thread"]
    big -- yes --> split["Split at line terminators"]
    split --> workers["Scoped threads, one per chunk"]
    single --> map["Map byte offsets to line and column"]
    workers --> map
    map --> spans["Spans"]
```

`search::Query` wraps the `RegexMatcher` of `hc-internal`, built in multi-line
mode with `\n` as the line terminator. A query that is one plain string,
matched case-sensitively or under smart case with an uppercase letter, runs
`memchr::memmem::Finder`. Everything else runs `regex::bytes::Regex`. Smart
case folds only when the literal characters of the query have no uppercase
letter, so an uppercase letter inside an escape such as `\S` does not count.
The chunks of a parallel search come from `split_chunks` of `hc-internal`, and
the number of workers from its `tree_threads`.

## Command palette

```mermaid
flowchart LR
    open["command-palette action"] --> load["Usage::load reads palette.txt"]
    load --> filter["Usage::choices filters and ranks Action::ALL"]
    type["Typed text or IME commit"] --> filter
    filter --> picker["Overlay::picker"]
    enter["Enter"] --> record["Usage::record, Usage::save"]
    record --> perform["View::perform"]
```

- `View::palette` holds the open palette of a window: its `Source`, the
  query, the `Pick` and the `Choice` row of each match, and the selected row.
  `Source::Actions` carries the `Usage`, and its rows show the label from
  `Words::actions` and the shortcut from `Config::keys`. `Source::Lines`
  carries the output lines of a command, read once when Filter Output opens
  it, and its rows show each matching line with its number in the output.
  Keys go to the palette before the settings prompts and the search prompt,
  and the shortcut that opened it closes it again.
- Enter runs a `Pick::Action` through `View::perform` and records it, and
  scrolls a `Pick::Line` to the middle of the screen and selects it.
  `palette::lines` keeps the lines that contain every word of the query, at
  most 1000 of them.
- `Usage` keeps the actions that ran from the palette, the most recent first,
  each with its count. `Usage::choices` keeps the actions whose label or
  `[keys]` name contains every word of the query, ignoring case, and sorts the
  five most recent first in their order, then the other used actions by count,
  then the rest by their index in `Action::ALL`. The palette reads
  `palette.txt` next to the state file when it opens and writes it after each
  run, so windows share the record through the file.
- An action from the palette runs through `View::perform`, the same path as
  its shortcut, so actions that need `App` reach it through `View::request`.
- `Scene::compose_picker` draws the palette after the cursor and before the
  tab bar: a box of at most 64 columns centered on the first line, the query
  with a bar caret, a faint rule under it, and up to 12 rows with the
  selected row in the selection color and the shortcut aligned right. While
  the palette is open, the IME preedit joins the query, the terminal caret is
  hidden, and the IME cursor area follows `picker_caret`.
- Run Command Again reads `Term::command_line` of the focused command and
  types it with the same bracketed paste as Paste, then a carriage return,
  after it moves the view to the bottom. It refuses while `Term::running` is
  set or the alternate screen is active.
- `Scene::compose_sticky` draws the text of `Term::sticky_line` on the first
  line, on the tinted band of the palette with a faint rule under it, before
  the scroll position bar. `redraw` reads it only while the view is scrolled
  back, so a frame at the bottom pays one comparison.

## Rendering

`Scene` converts rows into `Quad` instances. A `Quad` is 20 bytes and holds a
pixel rectangle, a texture rectangle, and a color. A frame without images is
one instanced draw call over a four-vertex triangle strip. A frame with images
draws the text, each picture from its own texture, and the overlays in
separate calls over ranges of the same instance buffer.

```mermaid
flowchart TD
    damage["Damaged lines in Term"] --> rebuild["Rebuild the cached quads of those lines"]
    rebuild --> cached{"Glyph in the cache"}
    cached -- yes --> frame["Concatenate backgrounds, glyphs, pictures, and overlays"]
    cached -- no --> drawn{"Box drawing, block element, or Powerline arrow"}
    drawn -- yes --> mask["Draw a mask of one cell and keep it for the atlas"]
    drawn -- no --> raster["Rasterize with swash and keep it for the atlas"]
    mask --> ligatures{"Font with ligatures"}
    raster --> ligatures
    ligatures -- yes --> shape["Shape the runs of those lines and swap in the ligature glyphs"]
    ligatures -- no --> sequences{"Joiner, emoji presentation selector, skin tone modifier, or regional indicator rasterized since the glyph cache was cleared"}
    shape --> sequences
    sequences -- yes --> unite["Shape the emoji sequences of those lines and swap in the joined glyphs"]
    sequences -- no --> frame
    unite --> frame
    frame --> upload["Upload the kept glyphs to the atlas"]
    upload --> buffer["Write the instance buffer"]
    buffer --> draw["One instanced draw call per layer"]
```

- `Scene` caches the background quads and glyph quads of each line. A frame
  rebuilds only the lines that `Damage` reports.
- Before it rebuilds lines, `Scene::compose` rotates the cached lines up by
  `Damage::shift` and moves their quads by that many cell heights, so a frame
  after a scroll rebuilds only the lines that came in at the bottom and the
  lines that changed.
- `Scene::compose_row` reads a row up to `Row::used`, because the cells after
  it are default cells. Inside that range it stops before the run of equal
  blank cells that ends the row and covers the run with one background quad.
  A run whose style draws an underline or a strikethrough is read cell by
  cell, because each of its cells gets a quad.
- The selection is drawn on every frame in opaque `#264F78`, after the
  background quads of the rows and before their glyph quads, so the text stays
  on top of it.
- Overlays are appended after the cached quads on every frame. They are search
  matches, the scroll position bar, the cursor, the banner on the last line,
  the IME preedit text, and the tab bar. The banner shows the search prompt, a
  settings prompt, or a notice, and keeps the end of a text that is wider than
  the window.
- The scroll position bar is one quad on the right edge of the window, drawn
  only while the view is scrolled back. Its length is the share of all rows
  that the screen shows, at least one cell, and its position follows the first
  visible row.
- The cached quads of the lines start below the tab bar. Showing or hiding the
  bar marks every line stale.
- A tab whose `TabState` is `Running` or `Attention` gets one textured quad of
  a disc, colored with palette color 4 or 3 and centered one cell from the
  right end of the tab. `Scene::dot` rasterizes the disc once into the atlas
  with a diameter of three eighths of the cell height, and
  `Scene::forget_glyphs` drops it with the glyphs. The title stops two cells
  before the right end, so the dot never covers it.
- `Scene::compose_progress` draws a progress as two solid quads two strokes
  thick, a track in the foreground color at low opacity and the filled share
  in palette color 4, 1, or 3 for progress, error, and pause. An
  indeterminate progress fills the whole track in palette color 4 at half
  opacity. The line runs along the bottom of each tab in the tab bar, and
  along the top of the window for the active tab while the bar is hidden.
- `Scene` keeps the picture quads of each line beside its background and glyph
  quads. A frame appends them after the glyphs, ordered by serial number, and
  lists the quads as layers: the text, one layer for each run of quads that
  share a `Picture`, and the overlays. `Gpu::draw` binds the atlas or the
  texture of the picture for each layer and draws its range of instances. A
  frame without quads, such as a cleared screen with a hidden cursor, only
  clears the surface, because wgpu panics on an empty vertex buffer slice.
- `Gpu` creates the texture of a `Picture` when a frame first uses it. The key
  is the address of the `Arc<Picture>`, because serial numbers repeat across
  tabs. A texture is dropped when its `Picture` is gone, or when the textures
  pass 256 MiB and the frame does not use it. A picture larger than the
  texture limit of the device is not drawn. A frame change of an animation
  replaces the `Picture` of each placement, so the next draw drops the texture
  of the old frame and uploads the new one. The weak reference in the texture
  entry keeps the old allocation, so the new `Picture` cannot take its
  address before the entry is dropped.
- The texture rectangle of a quad has an origin and a size, and a size of zero
  marks a solid quad. A tile placed at another cell size is drawn scaled, from
  the nearest texel.
- The glyph atlas is one 2048 by 2048 RGBA texture filled shelf by shelf.
  `Scene` picks the place of a new glyph and keeps its pixels until
  `Scene::flush` uploads them, so `Scene::compose` takes no `Gpu`, and the
  upload runs after the UI thread has released the `Term`. When the atlas is
  full, the glyph cache and the kept pixels are dropped and the visible lines
  are rasterized again.
- `cargo bench -p dartel-render --bench compose` times `Scene::compose`
  without a window. It fills a `Term` with generated lines and measures a
  frame that rebuilds every line, a frame after one new line, and a frame
  after no change.
- Straight and double underlines are solid quads. Curly, dotted, and dashed
  underlines are masks one cell wide that `Scene` draws into the atlas on
  first use, one per pattern, and every underlined cell gets one textured quad
  tinted with the underline color. The curly mask holds one period of a
  cosine wave and the dotted and dashed masks repeat a whole number of times,
  so neighboring cells join without a seam. The mask starts at the underline
  position and moves up when it would pass the bottom of the cell. The masks
  are dropped with the glyph cache, so a full atlas or a new font size draws
  them again.
- Box drawing characters from U+2500 to U+257F, block elements from U+2580
  to U+259F, and the Powerline arrows from U+E0B0 to U+E0B3 are not taken
  from the font. When such a character is first rasterized, `Scene` draws a
  mask the size of one cell into the atlas and caches it as a glyph whose
  left edge, top, and advance put it on the top left corner of the cell. From
  then on it goes through the glyph cache and `Scene::compose_row` like any
  other glyph, so the check costs nothing per cell. The masks come from a pure
  function of the code point, the cell size, and `Metrics::stroke`.
- A box drawing character is described by the weight of its four arms, none,
  light, heavy, or double, read from a table of four digits per character.
  A light line is `Metrics::stroke` thick, a heavy line is twice that or a
  fifth of the cell width, and the gap of a double line is the light stroke or
  an eighth of the cell width. Horizontal lines are centered on the height of
  the cell and vertical lines on its width, with the same integer rounding for
  every character, so an arm meets the edge of the cell on the same pixels as
  the straight line of its weight in the next cell. Each arm runs from the
  edge into the perpendicular lines, and the lines of a double arm stop at
  the near or far line of a double crossing depending on which arms exist, so
  double corners and tees keep their inner gaps. Dashed lines clear a whole
  number of gaps that split evenly at the cell edges. Rounded corners are a
  quarter circle that ends one pixel before the edge and continues as a
  straight line, and diagonals run from corner to corner. Curves and slopes
  are antialiased by their distance to the line.
- Block elements fill rectangles in eighths of the cell, with at least one
  pixel, and the shades are the whole cell at a quarter, a half, and three
  quarters of full alpha. The Powerline arrows are a filled triangle and its
  outline one light stroke wide, mirrored for the left-pointing pair.
- Glyphs for ASCII are cached in an array indexed by face and byte. Other
  glyphs are cached in a `HashMap` keyed by character and face.
- `font::Library` is the list of the installed fonts, and `Library::load`
  builds it by scanning the system font directories. `Fonts::new` takes a
  `Library` and keeps it, so the caller chooses the thread of the scan. Each
  `Scene` has a `Library` of its own, because loading a face changes its entry
  in the list.
- `Fonts::new` reads the writing systems of the regular face once and sets
  `Fonts::ligatures` when the default or Latin script has the `calt`, `liga`,
  or `clig` feature. Without it, `Scene::compose` does no ligature work, and
  `Scene::compose_row` is the same code for every font.
- With ligatures, `Scene::ligate_rows` runs after `Scene::compose_rows` over
  the same rebuilt lines. `Scene::ligate` splits the cells of a line into
  runs of at least two cells of one style, and a run ends at a default cell, a
  wide character, its spacer, a cell with combining marks, and a character
  that `Scene` draws itself. `Fonts::shape` shapes each run with swash and
  keeps a `Ligature` for every cluster whose first glyph differs from the
  glyph of its character, or that covers more than one character. The result
  is cached per face in a `HashMap` keyed by the text of the run, which is
  cleared when it reaches 4096 entries.
- `Scene::join_glyphs` edits the glyph quads that `Scene::compose_row` built.
  For each cell of a ligature it rebuilds the quad of the cell's own glyph,
  finds it after the previous edit, and replaces it with the ligature glyph
  on the first cell or removes it on the others. A ligature glyph is placed
  like a character glyph across the cells of the ligature, so the columns
  around it do not move, and a glyph that reaches into the previous cell draws
  there. Ligature glyphs are cached in a `HashMap` keyed by glyph id and the
  index of the loaded face, so a glyph of a fallback face never shares a key
  with a glyph of the font family. They go through `Scene::place` and
  `Scene::flush` like other glyphs, and are dropped with the glyph cache. The
  cursor, selection, and search read the cells and ignore ligatures.
- Emoji sequences are joined by `Scene::unite_rows`, which runs after
  `Scene::ligate_rows` over the same rebuilt lines while a flag of
  `Scene::seen` is set. `Scene::rasterize` sets `joiner` when it rasterizes a
  zero width joiner U+200D or the emoji presentation selector U+FE0F, and
  `linker` when it rasterizes a skin tone modifier from U+1F3FB to U+1F3FF or
  a regional indicator. `Scene::rasterize` is `#[cold]`, so `Scene::glyph`
  inlined into `Scene::compose_rows` keeps only the cache lookup.
  `Scene::forget_glyphs` clears both, so a frame of text without them pays
  one check in `Scene::compose`. `Scene::compose` tests the flags, and
  `Fonts::ligatures` for the ligatures, before it calls `Scene::unite_rows`
  and `Scene::ligate_rows`, so a frame that needs neither makes neither call.
  A frame that rebuilds every line and finds
  no line that can hold a sequence clears both flags as well, and drops the
  glyphs of those characters from the glyph cache, so the next one of them is
  rasterized again and sets its flag again.
- `Scene::unite` looks for sequences only in a line that can hold one. A line
  with a joiner or U+FE0F among its marks can, and while `linker` is set, so
  can a line
  where `candidates` finds a character from U+1F1E6 to U+1F3FF, the range
  that holds the regional indicators and the skin tone modifiers.
  `candidates` reads `Cell::code` of every cell without an early exit, so the
  compiler turns it into vector instructions.
- `sequences` walks the cells of such a line once. A cell whose last combining mark
  is a joiner continues into the next cell, a skin tone modifier continues the
  cell before it, and regional indicators pair from the left. A cell with
  U+FE0F among its marks is a sequence even when nothing links it to the next
  cell, so a character that asks for its emoji form, a keycap included, goes
  through the same shaping. A sequence keeps the cells that the characters
  took, one or two per character.
- `Fonts::unite` shapes the text of a sequence, its characters with their
  marks, with the first color face that has its first character, found by
  `Fonts::colorful` and cached per character, or with the face that draws the
  first character when no color face has it. It keeps the glyph only when
  shaping returns exactly one. The result is cached per style in a `HashMap`
  keyed by the text, which is cleared when it reaches 4096 entries. A glyph
  whose advance rounds to more cells than the sequence covers is not used,
  except that a sequence of one cell may take two, so an emoji after its
  presentation selector in a cell of one column reaches into the next column.
- `Scene::unite_glyphs` swaps the quad of the first character for the joined
  glyph, centered on the cells the glyph takes from the first cell of the
  sequence, and removes the quads of the other characters and their marks
  with `swap`, as `Scene::join_glyphs` does. Joined glyphs share the cache of
  ligature glyphs. The cells do not change, so the cursor, selection, search,
  copy, and the columns after a sequence are the same as without it.
- `font::Fonts` loads four faces of one family and finds a fallback face per
  character on first use. The family is the one in the settings when it is
  installed, and the platform list otherwise. Color glyphs are stored
  premultiplied.
- `Fonts::new` takes the names of `font.fallback` and keeps the face ids of
  the installed ones in `Fonts::preferred`, so a name that is not installed is
  dropped once. `Fonts::discover` runs only for a character that is missing
  from the face of its style and from the regular face and that
  `Fonts::fallbacks` has not seen. It tries the preferred faces in order, then
  `FALLBACKS`, the monospaced faces, and every face, and caches the result for
  the character. For a character that takes one cell, it skips a face with a
  `COLR`, `sbix`, or `CBDT` table while a later face without them has the
  character, and takes the first color face only when none does, so a symbol
  with a text default such as U+23FA keeps its text form beside Apple Color
  Emoji or Noto Color Emoji in the list. A character that takes two cells
  takes the first face that has it. The variation selectors U+FE00 to U+FE0F
  rasterize to nothing. A cached glyph never reaches this lookup. A load in the
  window builds a new `Scene`, whose empty glyph cache and stale lines draw
  the text on the screen and later text with the new fallback fonts.
- The fragment shader reads the bound texture with `textureLoad`, so no
  sampler is bound. The surface uses a non-sRGB format and premultiplied alpha
  blending.

## Input

- `input::encode` turns a key event into bytes. While kitty keyboard flags are
  set it asks `keys::encode` first, and otherwise it uses the terminal modes
  for application cursor keys. A key release is encoded only for that
  protocol.
- Shortcuts are handled before encoding. `View::action` tries the shortcut of
  every `Action` in `Config::keys`. A shortcut applies when the held modifiers
  contain its modifiers. A letter is compared with the logical key, ignoring
  case. A digit or a symbol matches through the physical key that carries it
  on a US layout, and a symbol that needs Shift there also matches through the
  logical key. A named key is compared with the logical key. The shortcut with
  the most modifiers wins, a physical match wins over a logical one, and the
  order of `Action::ALL` breaks the remaining ties. A press with Command on
  macOS, or Super on Linux, that matches no shortcut is not sent to the shell.
  A key release that matches a shortcut is not sent either.
- A press with Command on macOS, or Ctrl+Shift on Linux, opens the target
  under the pointer. The `[keys]` table does not change this modifier. Two
  and three presses on one cell within 500 ms select a word and a line.
- A selection is a `Selection`, either `Stream`, which follows the text from
  one point to another, or `Block`, a rectangle. A drag that starts with Alt
  held, which is Option on macOS, makes a `Block` whose `Span` comes from
  `Span::block` and holds the top left and the bottom right cells.
  `Term::block_columns` widens the columns of a row over a wide character that
  either side cuts, and `Scene` draws one quad per row from it.
- A selecting drag that moves the pointer above or below the text starts
  `View::glide`. It scrolls the view by the rows that `overshoot` counts, one
  plus one for each full line height between the pointer and the text,
  extends the selection to the cell under the pointer, and sets
  `View::drift` 50 ms ahead, which `View::deadline` returns, so the pointer
  may rest outside the window while the view keeps scrolling.
  `App::new_events` runs it again when the deadline passes. It stops when the
  view cannot scroll further, when the pointer comes back over the text, and
  when the button is released.
- A settings prompt takes keys before the search prompt, and the search prompt
  takes them before the shell.
- Mouse events are reported to the application when it enabled a mouse mode,
  in SGR or X10 encoding. Holding Shift keeps the event for local selection.
  `Tab::mouse` is true for a new tab, and `Action::MouseReporting` flips it.
  While it is false, `View::reporting` returns `None`, so clicks, drags, and
  the wheel act as if no mouse mode were enabled.
- A press on the tab bar selects a tab and is never reported or used for
  selection, and neither is its release.
- When the application enabled bracketed paste, paste removes `ESC` from the
  text and wraps it in the markers. Otherwise it converts line breaks to
  carriage returns.
- IME preedit text is drawn at the cursor and is never sent to the shell.
  Committed text is sent as is.
- winit sends one `WindowEvent::DroppedFile` for each file dropped on a
  window. `View::drop_file` hands the path to `View::enter`, the same function
  as an IME commit, so an open command palette, settings prompt, or search
  prompt takes it as typed. Without one, `input::dropped` puts a backslash
  before each space, tab, and shell metacharacter and a space after the path,
  and the text goes to the shell with the same bracketed paste as Paste. zsh,
  bash, and fish read the escaped path back unchanged, and Claude Code strips
  the backslashes and the space from a pasted image path and attaches the
  image.

## Platform differences

| Concern | Apple Silicon macOS | x86_64 Linux |
| --- | --- | --- |
| Printable ASCII scan | NEON | SSE2 |
| wgpu backend | Metal | Vulkan or GLES |
| Default font family | Menlo, then Monaco | DejaVu Sans Mono, then Liberation Mono |
| Clipboard | `pbpaste`, `pbcopy`, both with `LC_ALL=en_US.UTF-8` | `wl-paste` and `wl-copy`, then `xclip` |
| `LANG` of the shell without any locale variable | `en_US.UTF-8` | Left unset |
| Default shortcut modifier | Command | Ctrl+Shift |
| Link click modifier | Command | Ctrl+Shift |
| Opener for links | `open` | `xdg-open` |
| Meta key | Left Option | Alt |
| Rectangle selection modifier | Option | Alt |
| Default shell without `SHELL` | `/bin/zsh` | `/bin/sh` |
| Search workers | At most 6 | All available cores |

## Code taken from happy-cracking and umt_rust

`hc-internal` is the search foundation of happy-cracking, published as a
crate. `dartel-vt` and `dartel-search` depend on it for these items.

| `hc-internal` item | Dartel use |
| --- | --- |
| `grep::bytes::decode` | UTF-8 decoding in `dartel-vt` |
| `grep::regex::RegexMatcher` | `dartel_search::Query` |
| `grep::searcher::split_chunks` | Line-aligned chunks of `dartel_search::find_all` |
| `walker::tree_threads` | `dartel-search` worker count, at most 6 on macOS |

`decode` and the `memmem` path that `RegexMatcher` takes under smart case with
an uppercase letter came from Dartel. Both were faster than what `hc-internal`
had, so they were moved into happy-cracking, and `hrg` runs them too.

`hc-internal` exports no function for one design, so Dartel rewrote it.

| happy-cracking source under `crates/hc-internal/src/` | Dartel use |
| --- | --- |
| Bitmask scans in `grep/searcher/bitcount.rs` | `dartel_vt::scan::printable_run` |

`umt_rust` is a direct dependency of `dartel-term`. `umt_hexa_to_rgba` parses
OSC color specifications and the colors of the settings file, and
`umt_from_base64` decodes OSC 52 clipboard payloads.
