# Invariants of Rendering and Fonts

- The ranges in `Sheet::layers` cover each quad in `Sheet::bytes` exactly
  once, in the order in which the frame draws them, which is not the order of
  the buffer when a picture has a negative depth. `stack` in `gpu.rs` adds
  every range. The texture rectangle of a `Quad` has a size, and a size of
  zero means a solid quad. A quad of zero bytes fills the spare room of a
  slot and draws no pixel. A frame can have no quad, such as a scene without
  lines, and `Gpu::draw` then only clears the surface, because wgpu panics
  when `set_vertex_buffer` gets an empty slice.
- `Sheet::bytes` is a copy of the instance buffer, and `Sheet::writes` lists
  the byte ranges that the last `Scene::compose` changed. `Gpu::draw` writes
  only those ranges, unless its buffer is new, so every change to the quads
  of a row sets `Row::dirty`, and every change that moves rows, such as
  `Scene::shift` and `Scene::forget_glyphs`, clears `Sheet::slots` so that
  the next frame packs the buffer again. `Gpu::draw` writes before it
  acquires the surface, because a write waits for the next submit and a
  frame that gets no surface would otherwise lose it. Every frame of
  `Scene::compose` must reach `Gpu::draw`, because the next frame clears
  `Sheet::writes`.
- `Scene::row_top` gives the y of a line and of everything that sits on one,
  such as a picture, a search match, or the cursor, because it takes
  `Sheet::slide` off `Scene::top`. An overlay with a place of its own, such as
  the banner, starts from `Scene::top`. While `Sheet::slide` is above 0, the
  first and the last line reach out of the grid, so `Scene::compose` pushes
  what sits on a line before `Scene::cover_margins`, and the tab bar and the
  other overlays after it. The lines of a frame are `Term::visible_lines`,
  one more than `Term::lines` while the view rests between two rows.
- `Scene::portray` and `Gpu::shoot` draw a pane for `dartel screenshot` with
  the `Scene` and the `Gpu` of its window, and the next frame of that window
  looks as if they never ran. `Scene::portray` composes into a `Sheet` of its
  own, without the tab bar, the overlays, and the prompts, and then puts back
  the `Sheet` of the window, `Scene::bar`, and `Scene::size`. When it filled
  an atlas, `Scene::forget_glyphs` emptied the caches of every parked
  `Sheet`, so it empties the one that it puts back too. `Gpu::shoot` calls
  `Painter::shoot`, which writes the quads to an `Instances` of its own, and
  writes the size of the surface back to the globals. A field of `Scene` outside `Sheet` that
  `Scene::compose` starts to set, or a uniform that depends on the surface, is
  put back there too. `Painter::shoot` draws into a texture that is
  `Rgba8Unorm` on every platform, so the picture needs no swap of its channels.
- `Painter` holds what `Gpu` needs apart from the surface, and draws every
  `Batch` of `Scene::batches` through `Painter::paint`, for a window and for a
  picture alike. `scene_test.rs` checks the window with it, so a step of a
  frame that is added to `Gpu` alone is a step that no test draws.
- `Shot::read` polls the device every millisecond instead of waiting in
  `PollType::Wait`, because that wait holds the lock of wgpu that every window
  needs to present a frame.
- A tab without a split draws through one `Sheet` whose `Sheet::area` is
  `None`, as one `Batch` without a scissor rectangle and without the quad
  that fills a pane, so it writes the bytes and makes the draw calls that it
  made before a tab could be split. Keep work for panes behind a check of
  `Sheet::area` or `Scene::parked`, and compare
  `cargo bench -p dartel-render --bench compose` before and after a change
  there.
- The `Batch` at one place of `Scene::batches` always goes to the instance
  buffer at the same place in `Gpu`. A layout that gives a place to another
  pane makes that `Sheet` stale and clears `Scene::frame`, so the next frame
  writes the whole buffer. A frame composes or holds every pane that shows,
  because `Sheet::writes` of a pane that did neither would write the ranges
  of an earlier frame again.
- Every pane of a window reads the same glyph caches. A pane that fills an
  atlas empties the `Sheet` of every pane, so `View::redraw` checks
  `Scene::stale` for every pane after the last one was composed, before
  `Scene::flush` and `Gpu::draw`.
- `Scene::compose` takes no `Gpu`. The pixels of a new glyph wait in the
  `Atlas` that all windows share, and `Scene::flush` uploads them to the
  textures of a `Graphics`. The window calls it after `Scene::compose` and before `Gpu::draw`,
  because a glyph that was not uploaded draws as an empty rectangle.
- A `Scene` or `Form` that finds the shared `Atlas` full clears it, which
  raises its generation. `Scene::compose` compares that generation with its
  own first, and `Form::glyph` before each glyph, and drops the glyph cache and
  the cached rows when it changed, so no window draws a place of an older
  generation. Every `Gpu::draw` of a terminal window follows a
  `Scene::compose` in the same frame for this reason. `Gpu::draw` builds its
  bind group again when the version of the textures in `Graphics` changed,
  before it binds anything, because the old texture no longer receives
  uploads.
- The color of selected text is applied by `Scene::ink_row` to a copy of the
  glyph quads of a selected row in `Scene::spare`, while the row is written
  to `Sheet::bytes`, so the cached quads of the rows and `Scene::compose_row`
  carry no selection code. It runs only while `Scene::ink` holds a color and
  a selection exists, so the default pays one check per frame. The rows of
  the selection on the last frame and on this frame are marked dirty, so a
  row that leaves the selection is written again without the ink. A quad
  belongs to the column of its center. A textured quad without `MASK` in the x of its
  texture rectangle is a color glyph, and such a quad keeps its colors. A cell
  hidden with `SGR 8` is skipped, because its quads draw in the background
  color.
- `Scene::raise` runs in `Scene::compose` after `Scene::turn` and before the
  lines are composed, because `Scene::origin` subtracts `Sheet::rise` from the
  place of every cell. It marks the sheet stale only when the rise changes, so
  a frame without composed text pays one comparison. A part of the frame that
  stays in place while the pane rises, such as the sticky line and the scroll
  position bar, takes its top from `Scene::crest`, and is drawn after
  `Scene::cover_margins`.
- `Atlas::mask` sets `MASK`, the top bit of the x of the origin, on every
  place in the mask atlas, and the shader samples the `R8Unorm` mask atlas for
  a quad with that bit and the `Rgba8Unorm` texture of the layer for a quad
  without it. Every mask, such as a glyph of an outline, a box drawing
  character, an underline pattern, or a button of the tab bar, goes through
  `Atlas::mask` with one byte per pixel, and only a `Raster` with `colored`
  set goes to the color atlas with four. A picture quad never carries
  `MASK`. `Gpu` creates the color atlas at its full size on the first upload
  of a color glyph, so a process that never draws one keeps a texture of one
  pixel there.
- Box drawing characters, block elements, and Powerline arrows are drawn by
  `Scene::rasterize` as masks of one cell, and `Scene::compose_row` draws
  them as ordinary cached glyphs. A horizontal line of one weight sits on the
  same rows in every character, and a vertical line on the same columns, so a
  new character draws its arms through `draw_arms` and the `ARMS` table.
- `Fonts::discover` runs only for a character that the glyph cache and
  `Fonts::fallbacks` do not hold, and `Fonts::preferred` holds the face ids of
  `font.fallback` resolved once in `Fonts::new`. Keep fallback work off the
  cached paths of `Scene::compose_row` and `Fonts::rasterize`. For a
  character that takes one cell, `Fonts::discover` takes a face without a
  `COLR`, `sbix`, or `CBDT` table when any candidate has the character, and a
  color face only when none does, because Claude Code and other programs print
  symbols such as U+23FA and U+26A0 for their text form. `Fonts::holders` takes
  the faces after the preferred ones from the `Coverage` of the `Database`, and
  from `Database::order` with `Fonts::covers` while no `Coverage` exists. Both
  ways must find the same face, so a change to the order of the faces, to
  `Tables::glyph`, or to `Tables::colored` goes into the code that both share.
  `Library::index` builds the `Coverage` on the `dartel-coverage` thread, which
  `app::Fonts::index` starts after the first frame. Keep it off the UI thread
  and never wait for it there. Its `Survey` holds pages of 4,096 characters, so
  it frees no block of several MiB, after which glibc would keep the freed
  scrollback of a tab in the process. `Fonts::fallbacks` holds one face per
  character, the one for regular text, and `Fonts::styled` finds the bold or
  italic face of its family. A new use of `Fonts::fallbacks` that draws a
  glyph goes through `Fonts::styled` with the style, so a sequence and its
  characters take the same face. `Fonts::load` finds a loaded face by its id
  and its weight, because the regular and the bold text of a variable font
  come from one id, so a new call passes the style that it draws.
  `Tables::coordinates` is empty for every face that is not moved from its
  default weight, and code that reads variation tables checks that first, so
  other fonts keep their outlines and pay nothing. `Scene::rasterize` is
  `#[cold]`, so `Scene::glyph` inlines into `Scene::compose_rows` with only
  its cache lookup, and fallback and presentation work never costs the cached
  path.
- `Scene::compose_popup` draws the context menu of Linux after every other
  overlay, so the menu covers the tab bar and the palette. It is `#[cold]`,
  so it stays out of `Scene::compose`, and a frame without a menu pays one
  store to `Scene::popup` and one check of `Chrome::popup`. It reads glyphs
  through `Scene::glyph`, and callgrind showed the same instruction count of
  `Scene::compose_rows` before and after it, so compare that count again
  after a change to how it draws text. `Scene::popup` and
  `Scene::popup_rows` hold the layout of the last frame for the hit tests.
- `Library::load` scans the system font directories. `main` starts it on the
  `dartel-fonts` thread before it builds the event loop, and `View::new` joins
  the thread through `app::Fonts::library` after the window exists. Keep the
  scan off the UI thread between the start of the process and the first
  frame. A process scans once: `App` keeps the `Library` that the
  join returned, every later window takes a clone of it, and `View::apply`
  builds the `Scene` of a font setting change from `Scene::library`. A
  `Library` is an `Arc` of the `Database`, so a clone copies no face.
  `Library::open` reads the fonts of one directory instead, and only
  `scene_test.rs` calls it.
- `Hardware::open` opens the wgpu instance, the adapter, the device, the
  shader, the bind group layout, and the atlas textures without a window.
  `main` starts it on the `dartel-gpu` thread before the font scan, and
  `View::new` of the first window joins the thread through
  `Common::hardware` after the window exists and builds the `Graphics` from
  what it returned. `Gpu::new` keeps that `Graphics` only when its adapter
  supports the surface of the window, and otherwise opens a new one that
  asks for an adapter with that surface. `request_adapter` sorts the
  adapters by their type and a surface only removes the ones that cannot
  present to it, so the window gets the adapter that the request with the
  surface picks either way. Keep this work off the UI thread between the
  start of the process and the first window, and fall back to `Gpu::new`
  without a `Graphics` when the thread failed or panicked.
- `Database::load` leases helpers of `hc_internal::par` before it reads the
  directories, sends each font file that the walk finds to them through a
  channel with its position in the walk, and parses what is left on its own
  thread after the walk. The faces are sorted by that position, so the list
  keeps the order of the walk, and `Database::query` keeps taking the first of
  equal faces. The position is the `file` of each face of the file, which
  `Fonts::shared` compares.
- The cell adjustments of the settings live in `Metrics`, which
  `Fonts::measure` computes with half of the height adjustment added to the
  ascent, the underline, and the strikeout. `Scene::compose_row` reads no
  setting for them, so keep the adjustments in `Fonts::measure`.
- `Shaper` in `dartel-font` gives the glyphs that the `swash` crate gave,
  except where `hc_internal::ucd` follows Unicode 17 and `swash` did not.
  `Apply` skips a lookup whose
  signature misses the signature of the buffer, so every substitution that
  writes a glyph id adds it to that signature through `Apply::note`.
- `Fonts::ligatures` is decided once in `Fonts::new`, from `font.ligatures`,
  `font.features`, and the features of the regular face, so a change of
  `font.ligatures` or `font.features` builds a new `Scene`. Ligatures are applied by
  `Scene::ligate_rows` after `Scene::compose_rows`, on the same rebuilt lines,
  by swapping glyph quads that `Scene::compose_row` built, so
  `Scene::compose_row` carries no ligature code. Keep it that way, and compare
  `Scene::compose_rows` in callgrind before and after a change near it,
  because a second caller of one of its inlined callees changes its
  instruction count. A ligature covers the cells of its characters and never
  crosses a style change, a wide character, a cell with combining marks, or a
  character that `Scene` draws itself.
- `Fonts::resolve` gives the glyph of a character with the chosen features
  of `font.features` that replace a single glyph applied, through
  `Fonts::vary`. It runs only in the `#[cold]` `Scene::rasterize`, so a cached
  glyph never reads `GSUB`, and `Fonts::vary` returns at once while no feature
  is chosen. `Fonts::substitute` compares a shaped run with the same varied
  glyphs, so a run gives a `Ligature` only where it differs from what
  `Scene::compose_row` drew. Keep both on `Face::vary`. With an empty
  `font.features`, `Store::build` keeps the lookups it kept before the
  setting existed. The features belong to the four faces of the font family,
  and a fallback face is prepared without them.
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
