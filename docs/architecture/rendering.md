# Rendering

`Scene` converts rows into `Quad` instances. A `Quad` is 20 bytes and holds a
pixel rectangle, a texture rectangle, and a color. A frame without images is
one instanced draw call over a four-vertex triangle strip. A frame with images
draws the text, each picture from its own texture, and the overlays in
separate calls over ranges of the same instance buffer. In a tab with a
split, each pane draws like such a frame, clipped to its rectangle, and one
more call draws the borders between the panes and the tab bar. `Scene` keeps
a copy of that buffer, and a frame writes to the GPU only the byte ranges of
the copy that changed, so echoing one character writes about one row.

```mermaid
flowchart TD
    damage["Damaged lines in Term"] --> rebuild["Rebuild the cached quads of those lines"]
    rebuild --> cached{"Glyph in the cache"}
    cached -- yes --> frame["Write the changed rows into their slots, then pictures and overlays"]
    cached -- no --> drawn{"Box drawing, block element, or Powerline arrow"}
    drawn -- yes --> mask["Draw a mask of one cell and keep it for the mask atlas"]
    drawn -- no --> raster["Rasterize the color layers or color bitmap for the color atlas, or the outline or mask bitmap for the mask atlas"]
    mask --> ligatures{"Font with ligatures"}
    raster --> ligatures
    ligatures -- yes --> shape["Shape the runs of those lines and swap in the ligature glyphs"]
    ligatures -- no --> sequences{"Joiner, emoji presentation selector, skin tone modifier, or regional indicator rasterized since the glyph cache was cleared"}
    shape --> sequences
    sequences -- yes --> unite["Shape the emoji sequences of those lines and swap in the joined glyphs"]
    sequences -- no --> frame
    unite --> frame
    frame --> upload["Upload the kept glyphs to the mask atlas and the color atlas"]
    upload --> buffer["Write the changed ranges of the instance buffer"]
    buffer --> draw["One instanced draw call per layer"]
```

- `Scene` caches the background quads and glyph quads of each line. A frame
  rebuilds only the lines that `Damage` reports.
- Before it rebuilds lines, `Scene::compose` rotates the cached lines up by
  `Damage::shift` and moves their quads by that many cell heights, so a frame
  after a scroll rebuilds only the lines that came in at the bottom and the
  lines that changed.
- `Sheet::slide` is the `Term::slide` of the last frame. `Scene::row_top`
  takes it off the top of a line, and `Scene::crest` stays the top of the grid,
  where the command line above a long output, the banner, and the scroll
  position bar are placed. A frame after a move of the view inside a row
  moves the cached quads by the difference and packs the buffer again. The
  two cut rows reach out of the grid, so `Scene::cover_margins` draws a quad
  in the background color of the pane above the grid and one below it, after
  the lines, the pictures, the selection, the matches, the link, and the
  cursor, and before the other overlays. A view on a whole row draws neither.
- `Scene::write_rows` in `slots.rs` lays out `Sheet::bytes` as the background
  slots of the rows, a region for the selection, the glyph slots of the rows,
  and a tail with the pictures and the overlays. In a tab with a split, one
  quad that fills the pane with the background color of its `Term` comes
  before the slots. A slot holds the quads of
  its row and spare room of zero bytes, 2 quads for backgrounds and 16 for
  glyphs, so a row that grows by a few quads stays in its slot. A frame
  writes the slots of the rows that `Row::dirty` marks, compares each quad
  with the bytes already there, and records in `Sheet::writes` the ranges
  that changed, joining ranges less than 4096 bytes apart. A frame packs the
  whole buffer again when the number of lines changes, a row outgrows its
  slot, the selection outgrows its region, every row is dirty, or
  `Scene::shift` or `Scene::forget_glyphs` cleared the slots. A frame without
  changes writes nothing.
- `Scene::compose_row` reads a row up to `Row::used`, because the cells after
  it are default cells. Inside that range it stops before the run of equal
  blank cells that ends the row and covers the run with one background quad.
  A run whose style draws an underline or a strikethrough is read cell by
  cell, because each of its cells gets a quad.
- The selection is drawn on every frame in the opaque color of
  `Scene::selection`, `#264F78` unless `colors.selection.background` says
  otherwise, after the background quads of the rows and before their glyph
  quads, so the text stays on top of it. `View::new` and `View::apply` set it
  and `Scene::ink` through `Scene::set_selection`. When `Scene::ink` holds a
  color, `Scene::ink_row` recolors a copy of the glyph quads of each selected
  row in `Scene::spare` whose center falls in a selected cell, while the row
  is written to its slot, so the cached quads of the rows keep their colors
  and an unselected frame pays one check. The rows that the selection covered
  on the last frame are written again, so they lose the ink. It skips a color
  glyph, a textured quad without `MASK` in the x of its texture rectangle,
  and a cell hidden with `SGR 8`. The selected row of the command palette and the
  highlighted row of the context menu use the same two colors.
- Overlays are written to the tail after the glyph slots on every frame. They are search
  matches, the cursor, the scroll position bar, the banner at the bottom,
  the text that an input method composes, the tab bar, and on Linux the
  context menu, which `Scene::compose_popup` draws last as [Context menu](context-menu.md)
  explains. `Overlay::chrome` holds the command palette, the tab bar, and the
  context menu, which belong to the window and not to a pane, and is `None`
  for the panes of a split. The banner shows the search prompt, a
  settings prompt, the prompt with the title of a tab, the question before
  closing a busy tab or window, before quitting, or before an unsafe paste,
  or a notice. A prompt,
  whose `Banner::wrap` is false, takes the last line and keeps the end of a
  text that is wider than the window, where the typing goes. A question or
  a notice sets `Banner::wrap`, and `Scene::compose_banner` breaks it into
  lines through `wrap`, at the last space that fits or, in a word wider than
  the window and in Japanese text, at the last cell that fits, and draws the
  lines upward from the last line, so the whole text shows. A text taller
  than the screen keeps its last lines. `Sheet::banner` keeps the top
  of the banner, `Sheet::thumb` the rectangle of the scroll position bar, and
  `Scene::popup` the rectangle of the context menu of the last frame, and
  `Scene::over_text` answers from them and the height of the tab bar whether
  a pixel is over the text, which the window reads for
  the pointer shape and to keep a press there from the selection. In copy mode, `Overlay::current` carries a span of the one cell
  under the caret, so the caret is drawn as the current search match, and the
  cursor is hidden.
- The scroll position bar is one quad on the right edge of its pane, drawn
  only while the view is scrolled back. Its length is the share of all rows
  that the screen shows, at least one cell, and its position follows the top
  of the view by the pixel. It is half a cell wide, and a whole cell wide and
  less transparent while `Overlay::grasped` tells that the pointer is over it
  or drags it.
- `Scene::thumb_at` tells whether a pixel picks the bar up, and how far below
  the top of the bar it is. `grasped` widens the bar to the padding at the
  right edge, where no cell is drawn, when the padding is wider than the bar.
  `Scene::over_text` is false on the same pixels, so the pointer shape and a
  press agree. `Scene::thumb_row` turns the top of a dragged bar into the row
  that is then the first on the screen, through `row_of`, the inverse of
  `thumb`. It takes the lines and the history of the `Term` and not
  `Sheet::thumb`, which is `None` while the view is at the bottom.
- The cached quads of the lines start below the tab bar. Showing or hiding the
  bar marks every line stale.
- `Sheet::rise` is the height in pixels by which a pane is moved up while an
  input method composes a text that needs rows below the last line, and 0 the
  rest of the time. `Scene::raise` sets it before the lines are composed and
  marks them stale when it changes. `Scene::origin` subtracts it, so the grid,
  the overlays, `Scene::cell_at`, and `Scene::cell_origin` move together, and
  `Scene::crest` is the top without it, for the sticky line and the scroll
  position bar. `Scene::cover_margins` also runs while it is not 0, and covers
  the lines that rose above that top.
- `Sheet` holds what `Scene` caches for one pane, which is its lines, their
  slots, the copy of its instance buffer, the changed ranges, the layers,
  the space above its first line, its banner, and its scroll position bar.
  The fonts, the glyph caches, and the masks stay in `Scene` and serve every
  pane. `Scene::arrange` takes the size of the window, the rectangles of the
  panes that show, and those of the borders. Without a split it gets no
  rectangle, and `Scene::sheet`, whose `Sheet::area` is `None`, holds the
  whole frame with the tab bar, the palette, and the context menu. With a
  split `Scene::parked` has one place per pane, `Scene::turn` swaps the
  `Sheet` of the next pane into `Scene::sheet`, and `Scene::compose` draws
  into that one, so the code that draws a line is the same with and without
  a split. A rectangle that moves or changes its size marks the lines of its
  own `Sheet` stale.
- After the panes, `Scene::compose_frame` fills `Scene::frame`, a `Sheet`
  without lines, with the borders, the command palette, the tab bar, and the
  context menu. A border is one solid quad in the `tint` of the background
  and the foreground of the focused pane. Over the half of a border that
  touches the focused pane, `shared` gives the rectangle of a second quad in
  its cursor color, so the border shows which of two panes takes the keys.
- `Scene::batches` returns one `Batch` without a split, and otherwise one for
  each pane and one for the frame. `Gpu::draw` keeps an instance buffer for
  each `Batch` and writes only the changed ranges of it. With more than one
  `Batch` it sets the scissor rectangle of each to the part of
  `Batch::clip` inside the surface, so a wide glyph, an image, or a banner
  of one pane never reaches into the next one. The background of the frame
  is the color of the focused pane, and the first quad of each pane covers
  it with the color of its own `Term`, because a program sets that color with
  `OSC 11` for one pane.
- `View::redraw` composes every pane that shows on each frame, and a pane
  without damage costs what a frame without changes costs. When a pane fills
  an atlas, `Scene::forget_glyphs` empties every `Sheet`, also those that
  were composed before it in the same frame. `View::redraw` therefore asks
  `Scene::stale` for every pane once more after the last one and composes the
  stale ones again.
- A pane in a synchronized update of DEC private mode 2026 keeps what it
  drew last. `Scene::hold` clears the changed ranges of its `Sheet`, which are
  on the GPU already, and the other panes go on drawing. A pane that is
  stale, after a resize for example, is composed in the middle of the update,
  because its old lines no longer fit its rectangle.
- A tab whose `TabState` is `Running`, `Attention`, `Failed`, or `Exited` gets
  one textured quad of a disc, colored with palette color 4, 3, or 1, or for
  `Exited` with the color of the title of an inactive tab, and centered in
  the close area at the right end of the tab. `Scene::dot` rasterizes the disc once into the
  mask atlas with a diameter of three eighths of the cell height, and
  `Scene::forget_glyphs` drops it with the glyphs. The title stops at the
  close area, so neither the dot nor the close button covers it.
- `Chrome::hover` carries the part of the bar under the pointer. The tab
  under it shows a cross at the center of its close area in place of the dot,
  and a pointer on the close area adds a rounded square behind the cross in
  `tint` of the color of the tab, one eighth of the way to the foreground,
  and draws the cross in the foreground. The new tab button draws a plus of
  two solid quads in the dimmed foreground of an inactive tab, and on hover
  in the foreground over the same rounded square tinted from the bar. `Scene::cross` and `Scene::pad`
  rasterize the cross and the square once into the mask atlas, and
  `Scene::forget_glyphs` drops them. The cross and the plus are half the cell
  height and the square fifteen sixteenths of it. Their lines are `weight`
  thick, the cell height divided by 16 and rounded, at least the stroke of
  the font, and `matched` gives each size the parity of that weight, so a
  line of the plus sits on whole pixels at the center of the square. The
  diagonal lines of the cross are at least 1.5 pixels wide, because a
  diagonal of one pixel looks fainter than a straight one.
- `Scene::compose_progress` draws a progress as two solid quads two strokes
  thick, a track in the foreground color at low opacity and the filled share
  in palette color 4, 1, or 3 for progress, error, and pause. An
  indeterminate progress fills the whole track in palette color 4 at half
  opacity. The line runs along the bottom of each tab in the tab bar, and
  along the top of the window for the active tab while the bar is hidden.
- `Scene` keeps the picture quads of each line beside its background and glyph
  quads, and the quads of the relative placements, which it builds again on
  every frame, in a list of their own. A frame writes them to the tail after
  the glyph slots, ordered by depth, then image id, then serial number, and
  `arrange` in `scene/frame.rs` lists the quads as layers, each a range of
  instances and the `Picture` it reads. The pictures with a depth below half
  of the smallest `i32` come first, then the background slots, the other
  pictures with a negative depth, the selection and the glyph slots, the
  pictures with a depth of 0 or more, and the overlays. The quads stay at
  their place in the buffer whatever the order, so a picture under the text
  moves no slot, and a selected cell covers it as it covers a background
  color. Adjacent quads of one `Picture` share a layer, and so do adjacent
  ranges without a `Picture`, so a frame without pictures is one layer.
  The quad that fills a pane of a split lies below every picture.
  `Gpu::draw` binds the color atlas or the texture of the picture for each
  layer, with the mask atlas beside it, and draws its range of instances. A
  frame without quads, such as a scene without lines, only clears the
  surface, because wgpu panics on an empty vertex buffer slice.
- `dartel screenshot` draws a pane with the `Scene` and the `Gpu` of its
  window, so the image has the glyphs, the colors, and the rounding of the
  window. `Scene::portray` composes the pane alone at the size that its grid
  takes, without the tab bar and the borders, without the leftover height
  above the grid, and with no overlay except the selection, the scroll
  position bar, and the cursor. It composes into a `Sheet` of its own and
  returns the quads as a `Portrait`, so the cached lines of the window stay
  as they are. `Gpu::shoot` hands them to `Painter::shoot`, which writes them
  to an instance buffer of its own, draws the layers through `Painter::paint`,
  the pass of `Gpu::draw`, into an `Rgba8Unorm` texture of the size of the
  image, and copies the texture into a buffer. `Shot::read` polls the device until the buffer is mapped, on
  the thread that calls it and without a wait inside wgpu, because wgpu holds
  a lock during such a wait that a present on the UI thread needs.
- A `Gpu` is a `Painter` with the surface of a window. The `Painter` keeps the
  uniform buffer, the bind group, and the picture textures, and needs only a
  `Graphics`, which `Graphics::from` builds from the `Hardware` that
  `Hardware::open` opens without a window. `scene_test.rs` uses it to draw
  the batches of a `Scene`, with the tab bar, the overlays, and split panes,
  into a texture and compares the result with a PNG file.
- `Gpu` gives a `Picture` a texture when a frame first uses it. The key
  is the address of the `Arc<Picture>`, because serial numbers repeat across
  tabs. A texture is dropped when its `Picture` is gone and no new `Picture`
  takes it, or when the textures pass 256 MiB and the frame does not use it.
  A picture larger than the texture limit of the device is not drawn. Each
  draw first takes the entries
  whose `Picture` is gone out of the map, and a new `Picture` of the same width
  and height takes the texture and the bind group of one of them, so its
  pixels are written into that texture and no texture or bind group is
  created. The entries that no new `Picture` takes are dropped at the end of
  the draw. A frame change of an animation replaces the `Picture` of each
  placement with one of the same size, so the next draw writes the new frame
  into the texture of the old one. The weak reference in the texture entry
  keeps the old allocation, so the new `Picture` cannot take its address
  before the entry is dropped.
- The texture rectangle of a quad has an origin and a size, and a size of zero
  marks a solid quad. `MASK`, the top bit of the x of the origin, marks a
  quad that the shader reads from the mask atlas, and the shader multiplies
  the color of the quad by the coverage of that texel. A textured quad
  without it reads the color atlas or the picture of its layer. A tile placed
  at another cell size is drawn scaled, from the nearest texel.
- Glyphs live in two atlases 2048 texels wide filled shelf by shelf, which
  all windows of the process share with the device in `Graphics`.
  The mask atlas is an `R8Unorm` texture of 4 MiB and holds every glyph that
  is only coverage, the outlines of the fonts, their mask bitmaps, the drawn
  box and block characters, the underline patterns, and the buttons of the
  tab bar, at one byte per pixel. `dartel-font` hands such a `Raster` over
  with one byte per pixel too. The color atlas is an `Rgba8Unorm` texture
  that holds the premultiplied pixels of color glyphs. `Gpu` starts it as
  one texel and creates it at 2048 by 2048, 16 MiB, when the first color
  glyph is uploaded, so a process of plain text keeps 4 MiB of glyphs on the
  device however many windows it has. The `Atlas` of `Graphics` picks the
  place of a new glyph in one of them and keeps its pixels until
  `Scene::flush` of any window uploads them, so `Scene::compose` takes no
  `Gpu`, and the upload runs after the UI thread has released the `Term`.
  Each `Scene` keeps its own glyph cache and places its own glyphs.
- An atlas starts 2048 rows high and grows by 2048 rows when a glyph does not
  fit, up to 2048 rows for each open `Gpu` and the texture limit of the
  device, so the shared atlases hold as many glyphs as one pair of atlases
  per window did. The upload before the next draw replaces the texture with
  a taller one, copies the old rows into it, and raises the version of the
  textures, and every `Gpu` builds its bind group again when it sees a new
  version and drops its picture bind groups, which hold the old mask atlas.
  When either atlas is full, the kept pixels of both are dropped, both shrink
  back to 2048 rows without a copy, and the generation of the `Atlas` goes
  up. The `Scene` that filled it drops its glyph cache and rasterizes the
  visible lines again, and every other `Scene` does the same at the start of
  its next `Scene::compose`, when it sees the new generation.
- `cargo bench -p dartel-render --bench compose` times `Scene::compose`
  without a window. It fills a `Term` with generated lines and measures a
  frame that rebuilds every line, a frame after one new line, a frame after
  no change, and a frame after one typed character, with the bytes that each
  frame writes to the instance buffer.
- Straight and double underlines are solid quads. Curly, dotted, and dashed
  underlines are masks one cell wide that `Scene` draws into the mask atlas on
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
  mask the size of one cell into the mask atlas and caches it as a glyph whose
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
  glyphs are cached in the `FnvMap` of `hc_internal::walker::glob`, keyed by
  character and face.
- `dartel_font::Library` is the list of the installed fonts, and
  `Library::load` builds it by scanning the system font directories, and
  `Library::open` from one directory.
  `Fonts::new` takes a `Library` and keeps it, so the caller chooses the
  thread of the scan. A `Library` is an `Arc` of the list, so the windows of
  a process share one list, and `Scene::library` gives a clone of the one a
  `Scene` was built from.
- `Database::load` in `database.rs` scans the directories of macOS in a fixed
  order, and on Linux the `dir` elements of the fontconfig files that
  `fontconfig.rs` reads with the XML reader of `xml.rs`, or four fixed
  directories when the files name none. It follows symbolic links once,
  skips a path it has seen, and reads the files ending in `ttf`, `ttc`, `otf`,
  or `otc`. The walk sends each of those files through a channel to the
  helper threads of `hc_internal::par` that `Database::load` starts before it
  reads the directories, so the files are parsed while the walk goes on, and
  its own thread parses the files left after the walk. The faces are sorted
  by the position of their file in the walk, so the list has the order of a
  walk that parses each file as it finds it. `sfnt.rs` reads only the table
  directory and the `name`, `OS/2`, `post`, and `fvar` tables of each face with
  positioned reads, for the family names, the weights, the width, the style,
  and the fixed pitch. `Info::weights` is the range of the `wght` axis of a
  variable font, and the weight of `OS/2` twice for any other face, so a
  variable font counts as a face of every weight in its range. `Database::query`
  picks a face of a family by width, then style, then weight, and takes the
  first of equal faces.
- `Fonts::load` maps a font file with `memmap2`, reads the table directory,
  the character map, and the face metrics of the face with `Tables::read`,
  which also records where the `GDEF`, `GSUB`, `GPOS`, and `morx` tables
  start for shaping. Every
  face of a file that a loaded face comes from shares its map. A
  face that `Fonts::covers` checks without loading it is mapped for that
  check only, because reading a whole file of several megabytes costs more
  than the map.
- A font file with an `fvar` table holds every weight of its `wght` axis.
  `Fonts::load` takes a style, asks `Database::weight` for 400 or 700 kept
  inside the range of the face, and loads the face once per weight, so
  regular and bold text of one file are two entries of `Fonts::faces` that
  share a map. `Tables::vary` turns the weight into one coordinate per axis
  with `variation.rs`: a share of the distance from the default of the axis to
  its end, bent by the `avar` table, with every other axis at its default. A
  face without the axis, one at its default weight, and one whose axis leaves
  the range from 1 to 1000 have no coordinates, and every reader below then
  takes the path of a font that is not variable.
  - `gvar.rs` adds up the movement of each point of a `glyf` glyph over the
    tuples whose region holds the coordinates, and gives the points that a
    tuple does not name their share of the movement of their neighbors. The
    parts of a composite move the same way, and the four phantom points move
    the left side and the advance.
  - `cff.rs` gives the `blend` operator of `CFF2` the scalars of the regions
    that `Store::scalars` reads from the item variation store.
  - `Tables::advance` adds the change that `HVAR` gives, or takes the advance
    from the phantom points when the font has no `HVAR`, and `Tables::metrics`
    adds the changes of `MVAR` to the ascent, the descent, the line gap, the
    underline, and the strikethrough.
- The fonts of the settings window are drawn at weight 400. The `rvrn`
  feature, with which some fonts swap a glyph such as the dollar sign for a
  simpler one in heavy weights, is not applied, because `gsub.rs` reads no
  `FeatureVariations` table, so such a glyph keeps its regular form with
  thicker strokes.
- `Coverage` in `coverage.rs` lists for each character the first text face and
  the first color face that hold it, in the order of `Database::order`:
  `FALLBACKS`, the monospaced faces, and every face. A color face is one with
  a `COLR`, `sbix`, or `CBDT` table. `Coverage::read` maps each font file once,
  walks the characters of its map with `Tables::chars`, and records a face only
  when `Tables::glyph` finds a glyph for the character. Neighboring
  characters with the same two faces share one `Run`, so the table takes 12
  bytes for each run and a lookup is one binary search. The order depends on
  no setting, so one table in the `Database` serves every window.
- `Fonts::render` tries three sources of a glyph in order. A face with
  `COLR` and `CPAL` tables draws the layers of a `COLR` version 0 glyph, each
  in the color of the first palette or in gray when the layer names no
  color, into one picture whose bounds hold every layer. A face with an
  `sbix` table, or with `CBLC` and `CBDT` tables, draws a bitmap with
  `bitmap.rs`. It walks the strikes in table order and takes the first that
  holds the glyph at or above the size, else the last that holds it. It
  decodes the PNG images of `sbix` and of `CBDT` formats 17, 18, and 19 with
  `dartel-png`, and unpacks the bit-aligned and byte-aligned images of
  formats 1, 2, 5, 6, and 7. A strike of another size is scaled with a
  Mitchell filter, across in strips of 16 rows and then down. Every other
  glyph is an outline, which `glyf.rs`
  reads from `glyf` and `loca` and `cff.rs` from `CFF` or `CFF2`, and
  `Mask::render` fills it with the nonzero rule into an alpha mask. The
  scalers keep the 26.6 fixed point arithmetic of FreeType, shift a
  TrueType outline by the left side bearing of `hmtx` as its phantom point
  does, and `Mask` sweeps cells of 1/256 of a pixel, so each glyph has the
  same placement and the same pixels that the `swash` crate gave before
  `dartel-font` replaced it.
- `Fonts::new` takes a `Setup`, the font family, the fallback fonts,
  `font.features`, and `font.ligatures`. While `font.ligatures` is on, it
  reads the writing systems of the regular face once and sets
  `Fonts::ligatures` when the default or Latin script has the `calt`, `liga`,
  or `clig` feature and `font.features` does not turn it off, or when a
  chosen feature has a lookup that looks at more than one glyph.
  `shape::ligates` reads the scripts and languages of `GSUB` and `GPOS` when
  the face has either table, and otherwise the default settings of the
  ligature features in the chains of `morx`. Without
  it, `Scene::compose` does no ligature work, and `Scene::compose_row` is the
  same code for every font. A change of `font.ligatures` or `font.features`
  builds a new `Scene`.
- `Fonts::measure` adds the cell adjustments, `font.cell-width` and
  `font.cell-height` times the scale factor of the window, to the advance of
  `M` and the line height of the regular face, with at least one pixel left.
  It adds half of the height adjustment to `Metrics::ascent`,
  `Metrics::underline`, and `Metrics::strikeout`, so `Scene::compose_row`
  places glyphs and lines in the middle of a taller cell with the same code.
  `centering` already centers a glyph whose advance differs from the cell by
  more than a pixel, so a wider cell needs nothing more. Box drawing
  characters, block elements, and the Powerline arrows are rasterized at the
  size of `Metrics`, so they fill the adjusted cell. `Fonts::new` and
  `Fonts::set_size` take the adjustments in pixels, and `Scene::rescale` drops
  the glyph cache after a change.
- With ligatures, `Scene::ligate_rows` runs after `Scene::compose_rows` over
  the same rebuilt lines. `Scene::ligate` splits the cells of a line into
  runs of at least two cells of one style, and a run ends at a default cell, a
  wide character, its spacer, a cell with combining marks, and a character
  that `Scene` draws itself. `Fonts::shape` shapes each run with `Shaper` and
  keeps a `Ligature` for every cluster whose first glyph differs from the
  glyph of its character, or that covers more than one character. The result
  is cached per face in a `HashMap` keyed by the text of the run, which is
  cleared when it reaches 4096 entries.
- `Shaper` gives the same glyphs as the `swash` crate did. `cluster.rs`
  splits the text into grapheme clusters with the classes of `hc_internal::ucd`
  and maps each cluster to glyphs in its first form that the face holds
  whole, trying the composed and decomposed forms of `ucd::compose` and
  `ucd::decompose`. `glyphs.rs` keeps the glyphs with their cluster. A face
  with `GSUB` runs, in lookup order, the lookups of the `calt`, `ccmp`,
  `clig`, `liga`, `locl`, `rvrn`, `curs`, `dist`, `kern`, `mark`, and `mkmk`
  features that the default language of the Latin script lists, or that of
  the default script without it, with the glyph classes of `GDEF`. A face with `morx` and no `GSUB` runs the subtables of every
  chain with its default flags. `Store::build` reads the lookups of a face
  once, when it is first shaped, and keeps for each lookup a bitset of the
  glyphs its subtables cover and a signature of 256 bits of those glyphs. A
  lookup runs only when its signature meets the signature of the glyphs in
  the buffer, and then tries its subtables only on a glyph in its bitset, so
  JetBrains Mono, whose `calt` holds 154 lookups, shapes a run in less time
  than `swash` did.
- `Store::build` takes `font.features` for the four faces of the font family
  and an empty list for a fallback face. It adds the lookups of a chosen
  feature to those of the standard features above, leaves out the lookups of
  a feature whose value is 0, and keeps with each lookup the value of its
  feature, the number of the alternate that an alternate substitution takes.
  A lookup that two chosen features share runs once. `Store::vary` applies the
  lookups of chosen features that replace one glyph with one glyph, single
  and alternate substitutions, to one glyph. `Fonts::resolve` calls it through
  `Fonts::vary` for the glyph of a character from a face of the font family,
  when `Scene::rasterize` draws the character for the first time, so `zero`
  or `cv01` also works with `font.ligatures` off. The other lookups run in
  `Fonts::shape` with the ligatures. `Fonts::substitute` compares the shaped
  run with the glyphs that `Store::vary` gives, so a character that only
  changed its form there stays the glyph that `Scene::compose_row` drew.
- `Library::features` lists the `GSUB` features of the regular face of a
  family for the settings window and the warnings: the features of the
  language that shaping uses, without the forms of joining scripts such as
  `init`, sorted by tag. Each has the name that the `name` table gives it
  through the parameters of `ss01` to `ss20` and `cv01` to `cv99`, in English
  when the font has it in English, and whether Dartel applies it without
  being asked. A face without `GSUB` lists none.
- `Scene::join_glyphs` edits the glyph quads that `Scene::compose_row` built.
  For each cell of a ligature it rebuilds the quad of the cell's own glyph,
  finds it after the previous edit, and replaces it with the ligature glyph
  on the first cell or removes it on the others. A ligature glyph is placed
  like a character glyph across the cells of the ligature, so the columns
  around it do not move, and a glyph that reaches into the previous cell draws
  there. Ligature glyphs are cached in a `HashMap` keyed by glyph id and the
  index of the loaded face, so a glyph of a fallback face never shares a key
  with a glyph of the font family. They go through `Atlas::place` and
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
  with a joiner, U+FE0F, a skin tone modifier, or a regional indicator among
  its marks can, and while `linker` is set, so can a line
  where `candidates` finds a character from U+1F1E6 to U+1F3FF, the range
  that holds the regional indicators and the skin tone modifiers.
  `candidates` reads `Cell::code` of every cell without an early exit, so the
  compiler turns it into vector instructions.
- `sequences` walks the cells of such a line once. A cell whose last combining mark
  is a joiner continues into the next cell, a skin tone modifier continues the
  cell before it, and regional indicators pair from the left, except that a
  cell whose marks already hold a regional indicator pairs with no other cell.
  A cell with U+FE0F, a skin tone modifier, or a regional indicator among its
  marks, or with a joiner followed by another mark, is a sequence even when
  nothing links it to the next cell, so a character that asks for its emoji
  form, a keycap included, and a cluster that mode 2027 put into one cell go
  through the same shaping. A sequence keeps the cells that the characters
  took, one or two per character, or the one cell of a cluster.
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
- `dartel_font::Fonts` loads four faces of one family and finds a fallback
  face per character on first use. The family is the one in the settings
  when it is installed, and the platform list otherwise. Color glyphs are
  stored premultiplied.
- `Fonts::new` takes the names of `font.fallback` and keeps the face ids of
  the installed ones in `Fonts::preferred`, so a name that is not installed is
  dropped once. `Fonts::discover` runs only for a character that is missing
  from the face of its style and from the regular face and that
  `Fonts::fallbacks` has not seen. It tries the preferred faces in order, then
  the faces of `Database::order`, and caches the result for
  the character. `Fonts::holders` gives it these faces: it checks the
  preferred faces with `Fonts::covers`, and takes the rest from the
  `Coverage`, or checks them one by one with `Fonts::covers` until the
  `dartel-coverage` thread has built it. `Fonts::colorful` reads the same list
  for the color face of an emoji sequence. For a character that takes one cell, it skips a face with a
  `COLR`, `sbix`, or `CBDT` table while a later face without them has the
  character, and takes the first color face only when none does, so a symbol
  with a text default such as U+23FA keeps its text form beside Apple Color
  Emoji or Noto Color Emoji in the list. A character that takes two cells
  takes the first face that has it. `Fonts::fallbacks` keeps that face for
  every style of the character. For a bold or italic character,
  `Fonts::styled` then asks `Database::styled` for the face of the same family
  with that weight and style, which picks it as it picks the four faces of
  `font.family`, and takes it when it has the character. A family without such
  a face, or a face without the character, leaves the character to the face
  that `Fonts::discover` found. Each loaded `Face` keeps the index of its
  bold, italic, and bold italic faces in `Face::styled`, so the list of faces
  is searched once per face and style. The variation selectors U+FE00 to U+FE0F
  rasterize to nothing. A cached glyph never reaches this lookup. A load in the
  window builds a new `Scene`, whose empty glyph cache and stale lines draw
  the text on the screen and later text with the new fallback fonts.
- The fragment shader reads the bound texture with `textureLoad`, so no
  sampler is bound. The surface uses a non-sRGB format and premultiplied alpha
  blending.
