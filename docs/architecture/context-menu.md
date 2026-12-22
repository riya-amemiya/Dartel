# Context menu

```mermaid
flowchart LR
    press["Right press, no mouse report"] --> build["View::context_menu"]
    build --> mac{"macOS"}
    mac -- yes --> request["Request::Menu, App::pop_up, menu::pop_up"]
    request --> signal["Signal::Context through the proxy"]
    signal --> app["App::choose finds the View by WindowId"]
    mac -- no --> popup["View::popup, Overlay::popup, Scene::compose_popup"]
    popup --> pick["Click, or Enter on the highlighted row"]
    app --> choose["View::choose"]
    pick --> choose
    choose --> perform["View::perform for an action"]
```

- A right press that `View::press` neither reports nor swallows calls
  `View::open_menu` after it moved the focus to the pane under the pointer, so
  the items act on that pane. A press off the text, a press while mouse
  reporting is
  on and Shift is up, and a press while another popup is open never open one.
  The press marks its button in `View::swallowed`, so the release is not
  reported to the application when Shift goes up before the button.
- `View::context_menu` builds a `ContextMenu`: the `Entry` of each row, with
  `None` for a separator, the `Choice` of each row with the label from
  `Words::actions` or `Words::open_link` and `Words::copy_link` and the
  shortcut from `Config::keys`, the `Opening` that `View::aimed` finds under
  the pointer, and the pointer position. `entries` joins the groups with
  separators, and the link group is present only when an `Opening` was found.
  Nothing in the menu is fixed at start-up, so a load of the settings changes
  the labels and the hints of the next menu.
- `View::choose` runs an `Entry::Action` through `View::perform`, the path of
  the shortcut, the palette, and the macOS menu bar, so the menu needs no code
  of its own for an action. An action that needs `App`, such as Settings,
  reaches it through `View::request`, which `App::window_event` serves after
  every window event. Open Link goes through `launch`, the function of a
  click with the link modifier, and Copy Link hands the URL or the path to
  `clipboard::write`.
- On macOS, `Request::Menu` reaches `App::pop_up`, which builds a muda `Menu`
  with one item per row, whose id is `context-` and the row index, and shows
  it with `show_context_menu_for_nsview` on the `NSView` of the window at the
  pointer. That call runs a nested event loop of AppKit until the menu
  closes, and winit holds its own events meanwhile. The handler of the menu
  bar turns a `context-` id into `Signal::Context`, which reaches
  `App::choose` through the event loop proxy. `App` keeps the `ContextMenu`
  with the `WindowId` it opened in, so a choice acts on that window even when
  another window has focus when the signal arrives. `Signal` stays `Copy`,
  because the signal carries only the row index.
- On Linux, `View::popup` holds the open menu and `View::redraw` passes it to
  `Scene` as `Chrome::popup`, inside the `Overlay` of the only pane or to
  `Scene::compose_frame`. While it is open, `View::key` hands
  every pressed key to `View::popup_key`, which closes on Escape, runs the
  highlighted row on Enter, and moves the highlight with Up and Down past the
  separators, and `View::enter` drops IME text and dropped files. A pointer
  move highlights the row under it through `Scene::popup_item_at`, a press
  outside `Scene::over_popup` closes the menu, and a left or right press on a
  row runs it. A press is swallowed with its release either way, and losing
  focus closes the menu.
- `Scene::compose_popup` draws the menu last, over the tab bar: a frame in the
  foreground color at a low alpha, a box in the tinted color of the palette
  box, rows of one and a half line heights with the label at the left and the
  shortcut right-aligned in the blended color, a faint rule for each
  separator, and the highlighted row in `Scene::selection` with its text in
  `Scene::ink` when that holds a color, as the command palette draws its
  selected row. `place` puts the
  box at the pointer, before it on an axis where it would cross the right or
  the bottom edge, and against the far edge when it fits on neither side. It
  records the rectangle in `Scene::popup` and the rows in `Scene::popup_rows`,
  which the hit tests read until the next frame, and `Scene::over_text` is
  false over the box, so the pointer is an arrow there. `compose_popup` is
  `#[cold]`, and a frame without a menu pays one store and one check, so
  `Scene::compose_rows` keeps its instruction count.
