# Settings window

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
- The cell height and the cell width under Font are number fields bounded
  by `CELL`, Ligatures is a checkbox that sets `Ligatures::On` or
  `Ligatures::Off` in the draft, and Wide ambiguous characters is a checkbox
  that sets `Ambiguous::Wide` or `Ambiguous::Narrow`.
- The port under Remote is a number field bounded by `PORT`. The listen
  address is a text field held in `Settings::bind` and checked on focus loss
  through `Config::with` like the program, and a refused text goes back to
  the address in the draft.
- The Option as Meta menu under General is built only on macOS, where
  `Config::option_as_meta` is read, and so are its strings in `Words`. On
  Linux the draft keeps the value it was given, so the window never changes
  it there.
- A shortcut field and the code field of a color are checked on focus loss
  through `Config::with`, so the window accepts the shortcuts and colors a
  load accepts, with the same message, and a refused text goes back to the
  value in the draft. A field whose text already is the value in the draft
  is not checked again, because egui can report the focus loss of the same
  field in two frames, and a second check of the restored text would clear
  the message of the first. `Settings::colors` holds the text of each code
  field, and a change in the color picker writes the new code into it.
- The program and the start directory under Shell are checked on focus loss
  through `Config::with` the same way. `Settings::arguments` holds the text
  of each argument field, and a focus loss, a Remove button, or Add an
  argument hands the whole list to `Config::with_items`, so a comma in an
  argument stays in it. Add an argument is disabled at 32 arguments, and a
  refused list goes back to the arguments of the draft.
- The Hosts rows under Remote hold a name field and an address field for
  each entry of `Settings::hosts`, with a Remove button. A focus loss, a
  Remove button, or Add a host hands the rows that have both a name and an
  address to `Config::with_hosts`, and rows with an empty field stay in the
  window after them until they are filled. Add a host is disabled at 64
  rows.
- The bottom panel shows `Settings::message`, the error of the last check,
  in the error color of egui, and under it the warnings of the last check in
  `Settings::typed` and the warnings of the applied `Config` in
  `Settings::warnings`, in the warning color. `Settings::new` takes the
  installed family names from `Scene::names` of the window that asked, and
  `Settings::warnings` is computed from them again whenever the applied
  `Config` changes, in `Settings::adopt` and when `Settings::redraw` hands
  the draft over. Each frame draws the warnings through `Words::issue` in the
  language of the applied `Config`, so they follow a change of the language
  at once, and the error message stays in English. The labels of the bottom
  panel wrap at the width of the window, as egui wraps a label in a
  vertical layout, so a long error or warning takes more lines instead of
  being cut.
- The selection rows are the background swatch and a checkbox for the color
  of the selected text. Clearing the checkbox sets
  `Config::selection_foreground` to the foreground color and shows a swatch
  for it. Its code field sends `colors.selection.foreground` through
  `Config::with`, so an empty field reads as `""` and checks the box again.
- The Export button of Claude Code skill calls `skill::export` with the
  home directory of the window that opened the settings window, which writes
  the embedded `SKILL.md` on the UI thread. `Settings::exported` keeps the
  written path or the error, so the following frames draw it under the
  button. The export touches no `Config`.
- egui runs only on an event of the settings window or at the repaint
  deadline that egui returns, which `App::about_to_wait` adds to the deadlines
  of the terminal windows.
- egui-winit is built without its clipboard. On Linux, a paste key fills its
  clipboard from `clipboard::read` before the event reaches it, and a copy in
  egui goes to `clipboard::write`.
