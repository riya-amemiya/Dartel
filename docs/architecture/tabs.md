# Tabs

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
    focus["dartel focus"] --> active
    remove["dartel close"] --> close
    name["dartel title"] --> label["Label and window title from the set title, or from the shell title when it is cleared"]
    active --> stale["Scene drops its cached rows"]
    wake["Signal Wake with a session id"] --> which{"Session of the active tab"}
    which -- yes --> frame["Request a frame"]
    which -- no --> drain["Take the title, the bell, and the running state"]
    exit["Signal Exit with a session id"] --> close["Remove the tab and reap the shell"]
    close --> left{"Tabs left"}
    left -- yes --> active
    left -- no --> quit["Close the window"]
```

- Every session has an id, and `Signal::Wake` and `Signal::Exit` carry it, so
  a signal finds its window and its tab after other tabs and windows have
  closed.
- A wake-up from a background tab draws no terminal content. The UI thread
  takes the title change, the bell, the progress change, and `Term::running`
  from that `Term` and redraws only when the tab label, the tab state, or the
  progress changed. An OSC 52 write of that tab reaches the clipboard through
  the reader thread, not through this wake-up.
- `Tab::title` holds the title of the shell, and `Tab::named` the title that
  `dartel title` set. `Tab::heading` returns `Tab::named` while it is set and
  `Tab::title` otherwise, and the labels and the window title are built from
  it, in `View::arrange`, in `View::rename`, and where a title change is
  taken. A title change of the shell still updates `Tab::title`, so clearing
  `Tab::named` shows the current title of the shell. No frame reads
  `Tab::named` unless the shell title changed.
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
