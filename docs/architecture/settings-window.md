# Settings window

`App` holds at most one `Settings`, which owns a second winit window, a
`Form`, a `Board`, an `Input`, and a `Model`. The controls are drawn by
`settings/ui.rs` and need no GUI library.

- `Form` is the painter. It owns a `Gpu` on the `Graphics` of the window that
  opened it, so it draws with the device and the pipeline of the terminal
  windows, a `Typesetter` of `dartel-font`, and the `Atlas` of that
  `Graphics`, the shelf packer that every `Scene` places its glyphs with. `Form::fill`
  adds a solid quad, `Form::picture` a `Picture` at its own size, and
  `Form::text` one textured quad per glyph, rasterized on first use and kept
  in a cache keyed by the character, the family, and the size. Quads are cut
  to the clip rectangle on the CPU, the source rectangle with them, so the
  pipeline needs no scissor. Quads drawn while `Form::raise` is on go into a
  second list drawn after the first, which puts a popup over the controls
  that come after it. A glyph that is only coverage goes to the mask atlas
  and a color glyph to the color atlas, as in `Scene`. When either atlas is
  full, both and the glyph cache are dropped, and `Form::present` returns
  false so the window draws again. When a terminal window dropped them,
  `Form` sees the new generation of the `Atlas` at its next glyph and drops
  its glyph cache.
- The window opens from the `Scene` of the window that asked.
  `Scene::families` lists every installed family with whether it is
  monospaced, and `Scene::interface_fonts` gives the faces of the two
  families that `Typesetter` draws with: the proportional family, made of
  the interface fonts of the platform, the font of the terminal, and the
  fallback fonts for Japanese, and the monospace family, made of the font of
  the terminal and the same fallback fonts. A character takes the first face
  whose character map has it.
- `ui::run` lays out and draws every control in one pass over `Model::ui`,
  in physical pixels, as the sizes in points times the scale factor of the
  window. `Input` collects the pointer, the left button, the wheel, the keys,
  and the input method events between two frames, and `Board` keeps what
  lasts across frames: the focused field, its caret and scroll, the open
  popup, the drag, the scroll offset, and the label widths of each grid.
  A control is a call that draws it and answers whether it changed, so the
  layout of a frame is the order of the calls.
- `Input::batch` hands a pass the pointer, the button, the wheel, and the
  events up to a key that leaves a field or a paste whose text has not
  arrived. A frame runs `ui::run` a second time on the next batch, which has
  the pointer, the held button, and the events that the first batch left,
  when the first pass leaves something that only a later pass can draw: a
  grid whose widest label changed, a field that lost the focus, or a field
  that Tab moves the focus to. The quads of
  the first pass are discarded with `Form::discard`, so the window never
  shows a frame with the old widths or the old focus.
- A press on a control makes it the active control until the release, and
  a release over it is a click. While a popup is open, its rectangle in
  `Board::cover` takes the presses over it, so the controls under it get
  none. A press outside the popup and outside the control that opened it,
  or the Escape key, closes it.
- A text field takes the focus on a press, places the caret at the pressed
  character, and extends the selection while the button is held. It moves
  over whole characters and over words with Option on macOS and Control on
  Linux, selects with Shift, and takes typed text, the commit of an input
  method, and a paste with its line breaks turned into spaces. The text that
  an input method composes is drawn at the caret with a thin underline, and
  the clause that is being converted with a thick one. The field scrolls until
  the start of the clause shows, and the window gives the input method the
  rectangle there. Enter, Escape, Tab, and
  a press elsewhere leave the field, which is the focus loss that the
  sections check, and Tab and Shift+Tab move the focus to the next or the
  previous field in the order of the last frame. The caret blinks every
  500 ms, and `Settings::deadline` asks for the next frame at the next
  change of the blink.
- A number field changes with a horizontal drag of the pointer, at the
  speed that the section gives for each point, bounded by its range. A
  click without a drag turns it into a text field with the whole number
  selected, and leaving that field reads the number, rounds it to the
  decimals of the field, and bounds it, while Escape keeps the old value.
  A number shows at most the decimals of the field, without trailing zeros.
- `Model::draft` is the `Config` the controls edit. After a frame,
  `Settings::redraw` returns the draft as soon as it differs from the
  applied `Config` and no control is being dragged, so dragging a number or
  a color applies once, at the release.
- The cell height and the cell width under Font are number fields bounded
  by `CELL`, Ligatures is a checkbox that sets `Ligatures::On` or
  `Ligatures::Off` in the draft, and Wide ambiguous characters is a checkbox
  that sets `Ambiguous::Wide` or `Ambiguous::Narrow`.
- The OpenType features under Font are a row for each entry of
  `Config::font_features` in the draft, with a Remove button and the name
  that the font gives the feature after its text, and a menu, Add a feature,
  of the features in `Model::features` whose tag the draft does not hold. A
  feature that Dartel applies without being asked is offered turned off, such
  as `-calt`, and every other one turned on. The menu is disabled at 32
  features and for a font without any. `Model::check` reads `Model::features`
  from the `Library` for the font family of the applied `Config`, in
  `Settings::new`, in `Settings::adopt`, and when `Settings::redraw` hands
  the draft over.
- The port under Remote is a number field bounded by `PORT`. The listen
  address is a text field held in `Model::bind` and checked on focus loss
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
  is not checked again, so a second check of the restored text never clears
  the message of the first. `Model::colors` holds the text of each code
  field, and a change in the color picker writes the new code into it. The
  picker is a popup with a square of saturation and value and a strip of
  hues, both `Picture`s painted again when the hue or the size changes.
- The program and the start directory under Shell are checked on focus loss
  through `Config::with` the same way. `Model::arguments` holds the text of
  each argument field, and a focus loss, a Remove button, or Add an argument
  hands the whole list to `Config::with_items`, so a comma in an argument
  stays in it. Add an argument is disabled at 32 arguments, and a refused
  list goes back to the arguments of the draft.
- The Hosts rows under Remote hold a name field and an address field for
  each entry of `Model::hosts`, with a Remove button. A focus loss, a Remove
  button, or Add a host hands the rows that have both a name and an address
  to `Config::with_hosts`, and rows with an empty field stay in the window
  after them until they are filled. Add a host is disabled at 64 rows.
- The bottom panel shows `Model::message`, the error of the last check, in
  the error color of the theme, and under it the warnings of the last check
  in `Model::typed` and the warnings of the applied `Config` in
  `Model::warnings`, in the warning color. `Settings::new` takes the
  `Library` of the window that asked and reads the installed family names
  from it, and `Model::check` computes `Model::warnings` from them and from
  `Model::features` whenever it reads the features. Each frame draws the warnings through `Words::issue` in
  the language of the applied `Config`, so they follow a change of the
  language at once, and the error message stays in English. `Form::wrap`
  breaks the lines of the bottom panel at the width of the window, after a
  space or between two wide characters, and never before closing
  punctuation or after opening punctuation, so a long error or warning takes
  more lines instead of being cut. The controls above it scroll with the
  wheel or the thumb at the right edge.
- The selection rows are the background swatch and a checkbox for the color
  of the selected text. Clearing the checkbox sets
  `Config::selection_foreground` to the foreground color and shows a swatch
  for it. Its code field sends `colors.selection.foreground` through
  `Config::with`, so an empty field reads as `""` and checks the box again.
- The Export button of Claude Code skill calls `skill::export` with the
  home directory of the window that opened the settings window, which writes
  the embedded `SKILL.md` on the UI thread. `Model::exported` keeps the
  written path or the error, so the following frames draw it under the
  button. The export touches no `Config`.
- The window draws only on an event of the settings window or at the
  deadline of the caret blink, which `App::about_to_wait` adds to the
  deadlines of the terminal windows. The colors follow the light or dark
  appearance that winit reports for the window.
- The clipboard goes through the `dartel-clipboard` thread. A copy or a cut
  calls `clipboard::write`. The paste shortcut returns `Request::Paste` from
  `Settings::event`, and `App::paste_settings` asks for the text with
  `Common::read` and puts the number of the paste as an `Event::Wait` at the
  end of `Input::events`. `Input::batch` hands a frame the events before the
  first `Event::Wait`, so the window keeps drawing and the keys typed after
  the paste stay in the queue, until `Settings::fill` replaces the
  `Event::Wait` with an `Event::Paste`, or removes it when there was no text.
  A press of the mouse button drops a paste that has not arrived and the
  keys after it, because the press moves the caret or the focus. `batch`
  also ends after Enter, Escape, or Tab, so the events behind a key that
  leaves a field reach the next field instead of being lost with the first.
- Command on macOS and Control on Linux with A, C, X, or V select all, copy,
  cut, or paste in the focused field, and the key falls back to its physical
  key, so the shortcuts work with a keyboard layout that has no Latin
  letters.
