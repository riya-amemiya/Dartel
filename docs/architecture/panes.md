# Panes

A tab holds one or more panes, and each pane is a session with its own shell,
`Term`, reader thread, title, selection, and search state. A new tab has one
pane. The panes of the active tab are drawn side by side in one frame, and one
of them has the focus.

```mermaid
flowchart TD
    split["Split Right, Split Below, or dartel split"] --> room{"Both halves hold 10 columns and 3 lines"}
    room -- no --> refuse["Notice in the window, or an error of dartel split"]
    room -- yes --> spawn["Spawn a session in the directory of the split pane"]
    spawn --> insert["Layout::split and a Pane behind the split one"]
    insert --> lay["View::relay"]
    drag["Drag of a border"] --> grip["Grip::Border"]
    grip -- "next frame or release" --> shift["Layout::shift"]
    shift --> lay2["View::lay"]
    size["New window size"] --> lay2
    lay --> lay2
    lay2 --> arrangement["Layout::arrange gives an Arrangement in pixels"]
    arrangement --> scene["Scene::arrange"]
    arrangement --> fit["View::fit resizes the shown panes"]
    press["Mouse press in a pane"] --> turn["View::turn"]
    arrow["Select Pane on the Left, on the Right, Above, Below"] --> neighbor["Arrangement::neighbor"]
    neighbor --> turn
    focus["dartel focus"] --> visit["View::visit"]
    visit -- "pane of the active tab" --> turn
    visit -- "pane of another tab" --> select["View::select"]
    enlarge["Enlarge or Restore Pane"] --> whole["Tab::whole"]
    whole --> lay
    equal["Make Panes Equal"] --> equalize["Layout::equalize"]
    push["Move Border Left, Right, Up, Down"] --> nudge["Layout::nudge"]
    swap["Swap with Pane on the Left, on the Right, Above, Below"] --> exchange["Layout::swap and the two places in Tab::panes"]
    equalize --> unfold["View::unfold clears Tab::whole"]
    nudge --> unfold
    exchange --> unfold
    unfold --> lay
    close["Close Pane or Tab, dartel close, or the end of the shell"] --> last{"Last pane of the tab"}
    last -- yes --> shut["View::shut closes the tab"]
    last -- no --> detach["Tab::detach, the neighbor takes the space and the focus"]
    detach --> lay
    eject["Move Pane to New Tab"] --> alone["Tab::detach and a Tab right of the active one"]
    alone --> select
    hand["Move Pane to Previous Tab, Next Tab"] --> space{"The pane with the focus there can be split"}
    space -- no --> full["Notice in the window"]
    space -- yes --> attach["Tab::detach and Tab::attach"]
    attach --> select
```

- `Tab::panes` lists the panes and `Tab::focus` is the index of the one with
  the focus. `Pane` holds what belongs to one shell, which is the `Session`,
  the title of the shell, the selection, the search or copy mode, the running
  state, the progress, the exit, and the size. `Tab` holds the layout, the
  title that `dartel title` or a rename set, and `Tab::whole`, which is set
  while one pane fills the tab. `View::pane` and `View::pane_mut` return the
  pane with the focus of the active tab, and every action of the keyboard, the
  menus, and the palette works on it.
- `Tab::layout` is the `Layout` of `dartel-mux`, the same binary tree of splits
  and shares that `dartel mux` divides its screen with. `dartel mux` measures
  in cells and the window in pixels. `Pane::key` names a pane in the tree, so
  the index of a pane may change while its place in the tree stays.
- `View::lay` computes the `Arrangement` of the active tab, a rectangle for
  each pane and each border, from the area below the tab bar and from
  `View::limits`, which holds the width of a border, two strokes of the font,
  and the pixels that 10 columns and 3 lines with their padding take. It hands
  the rectangles to `Scene::arrange` and resizes the shown panes through
  `View::fit`. A tab with one pane, or with an enlarged one, has an empty
  `Arrangement`, and `Scene` then draws the pane over the whole window without
  a clip rectangle, as [Rendering](rendering.md) explains.
- A share is a fraction, so the panes keep their proportions when the window
  changes its size. A window that is too small to give every pane 10 columns
  and 3 lines divides the space by the shares alone.
- `View::roomy` checks a split before it happens. `View::divide` runs it for
  the actions and shows `Words::narrow_pane` when the pane is too small, and
  `App::split_pane` runs it for `dartel split`. `View::split` spawns the
  session in the size that the new pane will have, so its shell gets one size
  at its start, and inserts the pane behind the split one. A pane that splits a
  tab of `dartel connect` runs a shell of this machine.
- `View::turn` moves the focus inside the active tab. It sends the focus
  reports to both programs, drops the text of an input method, rebuilds the
  title, and draws the enlarged pane at its own size again when the focus
  leaves it. `View::walk` finds the pane in the direction of an arrow with
  `Arrangement::neighbor`. `View::visit` moves the focus to any pane of the
  window, for `dartel focus` and for the question before a paste.
- The keys, the input method, a paste, the search, and copy mode go to the
  pane with the focus. The pointer acts on the pane under it, so the wheel
  scrolls a pane without the focus, and a press moves the focus there before
  the press is handled. While a button is held, `View::under` stays on the
  pane where the press began, so a selection never crosses a border.
- `View::border` finds the border under the pointer. The zone that grabs it
  reaches past both sides of the border by half of the padding, at least one
  stroke and at most half a cell. A left press there sets `Grip::Border` with
  the index of the border and the distance of the pointer from its start, and
  keeps the focus where it is. A pointer move only asks for a frame, and
  `View::tug` moves the border once in that frame with `Layout::shift`, so a
  drag resizes each pane at most once per frame. The release applies the last
  position. `View::border` finds no border where `Scene::thumb_at` finds the
  scroll position bar of the pane under the pointer, because the zone reaches
  over that bar.
- `Layout::shift` changes the shares on both sides of one border, and the
  other borders keep their place. No pane becomes smaller than 10 columns and
  3 lines.
- `View::enlarge` sets `Tab::whole`, so `Tab::span` returns the pane with the
  focus alone. The hidden panes keep their size and their shells keep running.
  A split, a change of the focus, the action again, and each action of the next
  three items bring the panes back.
- `View::equalize` runs `Layout::equalize`, which gives the panes of a row, or
  of a column, the same width, or height. A split in a row counts as many
  places as it holds panes side by side, and a pane that is split only above
  and below counts as one, so a pane beside a column of two takes half of the
  width.
- `View::push` runs `Layout::nudge`, which moves the border after the pane with
  the focus, or the one before it when there is none after it, through
  `Layout::shift`. The border moves by the width of a cell to the left or the
  right and by its height up or down, and a held key repeats the move.
- `View::swap` exchanges the pane with the focus and the one that
  `Arrangement::neighbor` finds in the direction. `Layout::swap` exchanges their
  keys in the tree, and the two panes change places in `Tab::panes`, so the
  list keeps the order of the tree. The areas stay as they are, and the focus
  goes with the pane.
- `View::eject` moves the pane with the focus into a tab of its own, right of
  the active tab, and does nothing in a tab with one pane. `View::hand` moves
  it into the tab before or after the active one, wrapping around at the ends.
  `View::roomy` checks the pane with the focus there, first for a split to the
  right and then for one below, and the moved pane takes that half.
  `Words::full_tab` is shown when neither fits, and the pane stays. A tab whose
  only pane moves goes away with the title set for it. Both actions select the
  tab that holds the pane, and its session goes on with the same id, so only
  its size changes.
- `Tab::detach` takes a pane out of a tab for `View::close`, `View::eject`, and
  `View::hand`, and `Tab::attach` puts one in with the next free key of that
  tab. `heir` names the pane next to the one that leaves, which takes its space
  and, when that one had the focus, the focus.
- `View::close` closes a pane. Closing the last pane runs `View::shut`, which
  closes the tab. The close button of a tab closes all of its panes.
- Every pane has its own session id, and `Signal::Wake` and `Signal::Exit`
  carry it. `View::position` finds the tab and the index of a pane by the id.
  A wake-up of a shown pane asks for a frame. A wake-up of a pane that is not
  shown, because its tab is in the background or another pane is enlarged,
  takes the title, the bell, the progress, and the running state without
  drawing. The reader thread signals once and waits until the UI thread has
  looked at the `Term`, so `View::select` and `View::enlarge` run `View::wake`
  for every pane that leaves the screen.
- The dot of a tab shows the state of all its panes together. `merged` ranks
  attention first, then a running command, a failed exit, and a successful
  exit. The progress line shows `joined`, which prefers an error, then a pause,
  then the lowest value, then a progress without a value. The label of the tab
  and the title of the window come from the pane with the focus.
- The part of a border next to the pane with the focus has the color of the
  cursor, the other borders have the color of the tab bar, and the panes
  without the focus draw a hollow cursor. The text of the panes is not dimmed.
- `redraw` composes each shown pane while it holds the lock of its `Term`, one
  after another, and then the tab bar, the borders, the command palette, and
  the context menu with `Scene::compose_frame`. A pane whose program holds back
  its output with synchronized output keeps the rows of the last frame through
  `Scene::hold`, while the others are drawn.
- The control socket treats a pane as it treats a tab. `dartel list` prints one
  line for each pane with the number of its tab, `dartel open` prints the id of
  the only pane of the new tab, and `read`, `send`, `wait`, `focus`, and
  `close` take the id of a pane. [Control socket](control-socket.md) describes
  `dartel split`.
- A pane cannot move to another window, and the layout is not kept when Dartel
  quits.
