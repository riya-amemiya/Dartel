# Windows

`App` holds a list of `View`s, one per window. A `View` owns its window, its
`Gpu`, its `Scene`, its tabs, and the state of its prompts, notices, IME
preedit, and pointer, so nothing of one window changes another. The font size
and the wgpu device with its glyph atlases are what every window shares.

```mermaid
flowchart TD
    event["WindowEvent with a WindowId"] --> find["Find the View whose window has the id"]
    find --> handle["The View handles the event"]
    signal["Signal Wake or Exit with a session id"] --> locate["Find the View and the tab that hold the session"]
    locate --> handle
    menu["Signal Menu with an action, macOS only"] --> focused["Find the focused View"]
    focused --> handle
    context["Signal Context with a row, macOS only"] --> opened["Find the View the context menu opened in"]
    opened --> handle
    handle --> request{"View request set"}
    request -- "Window" --> create["App creates a View from App config"]
    request -- "Apply" --> apply["App applies the config to every View and keeps it"]
    request -- "Zoom" --> zoom["App sets the shared font size and rescales every View"]
    request -- "Settings" --> open["App opens or focuses the settings window"]
    request -- "Quit" --> exit["App::exit closes every tab and exits the event loop"]
    leave["Signal Quit from Quit Dartel, macOS only"] --> any{"A busy tab in any View"}
    any -- no --> exit
    any -- yes --> ask["Ask::Quit on the focused View"]
    ask -- Enter --> request
    form["WindowEvent for the settings window"] --> settings["Settings draws its controls"]
    settings -- "a changed Config" --> keep["App keeps the state file and applies the config"]
    handle --> empty{"Tabs left in the View"}
    empty -- no --> remove["Remove the View"]
    remove --> last{"Views left"}
    last -- no --> quit["Exit the event loop"]
```

- Session ids come from one counter in the `Rc<Common>` that `App` hands to
  every `View`, so an id names one session in the whole process, and `App`
  finds the tab of a signal by its id across all windows. `Common` also holds
  the path of the open control socket for the shells of new tabs, the font
  size in use, which a `View` reads whenever it builds or rescales its
  `Scene`, a weak reference to the `Graphics` of the open windows, the
  handle of the `dartel-gpu` thread until the first window joins it, the
  `Waker` that every session gets, and the session that `Early::start`
  spawned before the event loop until the first `View::open` takes it, as
  [Threads and data flow](threads-and-data-flow.md) describes.
- `View::seen` is the time the window was created or last gained the focus,
  and `dartel open` without a known session picks the window where it is
  latest.
- A `View` cannot reach the event loop or the other windows. A shortcut, a
  prompt, or an item of the context menu that needs them sets
  `View::request`, and `App` takes it after every window event.
- `Action::Fullscreen` runs in `View::perform` on the window of the key or
  the menu item. It gives the window `Fullscreen::Borderless` on the monitor
  that `Window::current_monitor` reports, or `None` while the window already
  has a fullscreen state. The resize that follows reaches the window as
  `WindowEvent::Resized`, which keeps the size until the next frame resizes
  the shown panes, so the action keeps no state and touches no `Term`.
- The new-window shortcut requests a window that starts in the directory
  `View::directory` gives for the pane with the focus, the rule a new tab uses. `App`
  builds the `View` from its own `Config`, so the window has the size in cells
  of the settings, and its `Scene` takes the font size in use from `Common`.
- A settings load requests `Apply` with the loaded `Config`, and a change in
  the settings window returns its `Config` to `App`, which first writes it to
  the state file through `dartel_config::keep`. Both end in `App::apply`, which
  runs `View::apply` on every window, gives the `Config` to the settings
  window, and replaces its own `Config`, which later windows start from.
- A font size shortcut requests `Zoom` with the new size. `App::zoom` clamps
  it to the range of `font.size`, puts it in `Common::font_size`, and runs
  `View::zoom` on every window, which rescales its `Scene` and resizes its
  sessions. `View::config` keeps `font.size` of the settings, which
  `Action::ZoomReset` requests, so the zoomed size never reaches the state
  file, a save, or the settings window.
- `App::apply` replaces `Common::font_size` only when the `font.size` of the
  new `Config` differs from its own, so a color or a shortcut change leaves
  the zoom alone, and a new `font.size` sets every window to it.
- The close request of a window runs `View::close_window`, which calls
  `Session::running` for every pane of the window, so a command in a tab that
  is not active counts. When one is busy, `Ask::Window` puts the question on
  the banner, Enter calls `Session::close` for each pane, and Escape keeps the
  window. Otherwise every tab closes at once. A window whose last tab closed
  is removed, and the event loop exits after the last window.
- All windows share one wgpu instance, adapter, and device. The
  `dartel-gpu` thread opens them in a `Hardware` with the shader, the bind
  group layout, and the two atlas textures while the first window is
  created, and the first `View::new` builds a `Graphics` from it with the
  `Atlas` that places glyphs in the textures and keeps a weak reference to it
  in `Common`. The first window, a later window, and the settings window pass
  it to `Gpu::new`, which creates the surface of the
  window on the shared instance and keeps the shared `Graphics` when its
  adapter supports that surface, and opens a new one otherwise. `Graphics`
  builds one pipeline per surface format and hands it to every `Gpu` with
  that format. Each `Gpu` keeps the surface and the instance buffer of one
  window, and its `Painter` the uniform buffer of the window size, the bind
  group, and the picture textures. Each `Scene` keeps its own glyph cache. The device closes when
  the last `Gpu` that holds the `Graphics` is dropped.
- While any window waits for a timer, the event loop wakes at the earliest
  deadline of all windows and requests a frame from each window that has one.
- On macOS, `menu::Bar` builds the menu bar with `muda` when `App` resumes,
  with one item for each `Action` whose id is the name of the action. The
  handler of `muda` sends `Signal::Menu` with the action through the event loop
  proxy, and `App::command` runs `View::perform` on the focused window and then
  serves its request, as after a key event. `View::shortcut` calls the same
  `View::perform`, so a menu item and a shortcut do the same thing.
- Quit Dartel is a `MenuItem` with the id `quit` and Command+Q, not the
  predefined item of `muda`, which sends `terminate:` to the application and
  so never reaches `App`. Its handler sends `Signal::Quit`, and `App::quit`
  calls `Session::running` for every pane of every window. When one is busy,
  the focused window, or the last one when none has focus, comes to the front
  with `Ask::Quit` on its banner, and Enter sets `Request::Quit`. Otherwise
  `App::exit` runs at once. It closes every tab, drops the windows, the
  settings window, the control socket, and the reload socket, and exits the
  event loop, so
  `App::finish` after the key event looks its window up with `get`.
- `Bar::bind` turns each `Shortcut` of `Config::keys` into the key equivalent
  of its item, at start and after every settings load. AppKit matches key
  equivalents before the key reaches the input method and the window, so a
  shortcut on a menu item works while an IME is composing, and its key press
  never reaches `View::key`.
- The context menu of macOS is a separate `muda` menu that `App::pop_up` shows
  at the pointer. The handler of the menu bar sends its choice as
  `Signal::Context` with the row, and `App::choose` runs it on the `View` whose
  `WindowId` it kept, as [Context menu](context-menu.md) explains.
- `App::about_to_wait` gives the Allow Mouse Reporting item the state of
  `Pane::mouse` of the pane with the focus in the focused window. `Bar::check` keeps the
  last state and calls into AppKit only when it changes.
- Secure Keyboard Entry is a `CheckMenuItem` in the Dartel menu with the id
  `secure-input`. `Action::SecureInput` sets `Request::SecureInput`, and
  `App::serve` flips `Secure::wanted`, runs `App::guard`, and sets the check
  mark with `Bar::mark`. `App::guard` runs again in every
  `App::about_to_wait` and holds Secure Input through `secure.rs` only while
  a terminal window or the settings window has the focus, so Dartel gives it
  back when another program comes to the front and takes it again when one
  of its windows gets the focus. `App::exit` and `App::finish` release it
  before the event loop exits.
- `Bar::install` takes the language and labels the items from `words` and
  the menu titles in `menu.rs`. A change of `Config::language` builds the
  menu bar again, with the check mark it had.
- While the settings window has focus, `App::command` gives Paste and Copy to
  its text fields as input events, Close Tab closes it, and Settings does
  nothing. Key equivalents never reach that window, so without this a
  Command+V there would paste into a terminal.
