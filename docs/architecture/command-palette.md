# Command palette

```mermaid
flowchart LR
    open["command-palette action"] --> load["Usage::load reads palette.txt"]
    load --> filter["Usage::choices filters and ranks Action::ALL"]
    type["Typed text or IME commit"] --> filter
    filter --> picker["Chrome::picker"]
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
  and the shortcut that opened it closes it again. Opening the action list
  closes the search prompt and keeps copy mode, which takes keys again when
  the palette closes. Filter Output closes both.
- Under the actions, `Source::Actions` lists the saved hosts of
  `Remote::hosts` that `dartel_palette::hosts` keeps, the label `Connect to`
  and the name with the address as the hint, and then Save This Host… while
  the pane with the focus is remote and `Remote::knows` finds its host and port
  in no saved address. `Pane::remote` holds the `Target` of the pane of a tab
  that `View::connect` opened, and `None` for a local pane, a split of a remote
  tab included.
- Enter runs a `Pick::Action` through `View::perform` and records it, and
  scrolls a `Pick::Line` to the middle of the screen and selects it. A
  `Pick::Host` resolves the address with `Remote::resolve` and opens a tab
  through `View::connect`, as `dartel connect` does. `Pick::Remember` opens
  the `Ask::Host` prompt with the address of the tab as the name, and Enter
  there appends the host through `Config::with_hosts` and hands the result to
  `App::adopt` through `Request::Adopt`, the path of the settings window, so
  the state file, `config.toml` when it is tracked, and the other processes
  follow.
  `dartel_palette::lines` keeps the lines that contain every word of the
  query, at most 1000 of them.
- `Usage` of `dartel-palette` keeps the actions that ran from the palette,
  the most recent first, each with its count. `Usage::choices` leaves out
  the palette itself and every action whose `Action::supported` is false on
  the platform, which is `Action::SecureInput` on Linux, and keeps the
  actions whose label or `[keys]` name contains every word of the query,
  ignoring case, and sorts the five most recent first in their order, then
  the other used actions by count, then the rest by their index in
  `Action::ALL`. The palette reads `palette.txt` next to the state file when
  it opens and writes it after each run, so windows share the record through
  the file.
- An action from the palette runs through `View::perform`, the same path as
  its shortcut, so actions that need `App` reach it through `View::request`.
- `Scene::compose_picker` draws the palette after the cursor and before the
  tab bar: a box of at most 64 columns centered on the first line, the query
  with a bar caret, a faint rule under it, and up to 12 rows with the
  selected row in `Scene::selection`, its text in `Scene::ink` when that
  holds a color, and the shortcut aligned right. While
  the palette is open, the text that an input method composes joins the query
  with its underlines, the terminal caret is hidden, and the IME cursor area
  follows `picker_caret`.
- Run Command Again reads `Term::command_line` of the focused command and
  types it with the same bracketed paste as Paste, then a carriage return,
  after it moves the view to the bottom. It refuses while `Session::running`,
  the check of the blue dot, holds or the alternate screen is active, so a
  program that holds the terminal without shell integration and without the
  alternate screen never gets the command line typed into it.
- Start Remote Host and Stop Remote Host are always listed, because no entry
  of the palette depends on state: `Usage::choices` filters only by the
  query and by the platform. They set `Request::Host`, and
  [dartel serve](remote.md#the-window) describes the thread that runs them
  and the notice that shows the result.
- `Scene::compose_sticky` draws the text of `Term::sticky_line` on the first
  line, on the tinted band of the palette with a faint rule under it, before
  the scroll position bar. `redraw` reads it only while the view is scrolled
  back, so a frame at the bottom pays one comparison.
