# Images

Sixel, the kitty graphics protocol, and the iTerm2 inline image protocol end
in the same structure. The crates under `crates/image` decode the data into
RGBA pixels, `Term` turns one placement into one `Picture` and cuts it into
tiles, one per row, and `Scene` turns each tile into a quad.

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
    osc["OSC 1337 File, or FileEnd after MultipartFile and FilePart, through Perform osc_dispatch"] --> inline["Decode the base64, then read PNG, JPEG, GIF, or WebP"]
    inline --> place
    place --> tiles["One Tile on each Row the picture covers"]
    place --> relative["One Relative in Graphics when P names a parent"]
    tiles --> quads["Scene builds one quad per tile"]
    relative -- "Term relative_tiles on each frame" --> quads
    quads --> draw["Gpu draws each Picture from its own texture"]
```

- The decoders under `crates/image` depend on nothing outside it, except
  `dartel-png`, which inflates the image data with `inflate::zlib` of
  `hc-internal` up to an output limit. Each decoder is a crate named after its
  format, such as `dartel-png`, and returns the `Image` of `dartel-image`.
  `png` checks the checksum of every chunk with `crc32::checksum` of
  `hc-internal`, reads every color type and bit depth, the five filters, and
  Adam7 interlacing, and keeps the high byte of 16-bit samples. It undoes
  a filter one whole pixel at a time, in a copy of `unfilter` for each number
  of bytes in a pixel, so the compiler works on the channels of a pixel at
  once. It copies the rows of an 8-bit RGBA image, adds the opaque alpha to
  the rows of an 8-bit RGB image without transparency, and turns the rows of
  an 8-bit palette image into colors through a table of the palette and its
  transparency. `dartel_png::encode` writes an `Image` as RGB,
  or as RGBA when a pixel is not opaque, and compresses the rows with
  `inflate::zlib_deflate` of `hc-internal`. Every row has filter 0, because
  the other filters took longer and made most pictures of a terminal larger.
  `sixel` paints
  into rows that grow as the data moves right and down. `gif` expands LZW
  codes through a table that keeps the first eight bytes, the link to the
  prefix, and the length of every string, so a short string is one write of
  eight bytes. It looks up the colors a row at a time, draws each frame on
  one screen with its disposal method, and hands out that screen once per
  frame through `Animation`, so no caller holds every frame. `jpeg` reads
  baseline, extended sequential, and progressive frames with 8-bit samples,
  one, three, or four components, any sampling factors, restart intervals,
  and the Exif orientation, and refuses arithmetic coding, lossless,
  hierarchical, and 12-bit frames. It copies the entropy-coded bytes up to
  the next marker into one buffer without the stuffed zeros, refills 64 bits
  from it without a branch, and skips the bytes that a scan leaves before
  that marker. A 10-bit table gives the run, the value, and the length of a
  coefficient in one lookup, and a 9-bit lookahead table reads the codes it
  does not hold. A sequential frame whose first scan holds every component
  is decoded one MCU row at a time: each component keeps three bands of
  samples, and a finished band goes through the triangle filter for chroma
  at half the width or height and the color conversion into the output.
  Every other frame keeps its coefficients and takes the same path after its
  last scan, and so does a file whose later markers change the color space
  or add a scan, which the decoder then reads a second time. The inverse DCT
  is the accurate integer transform of libjpeg in sums of 16-bit products,
  over four columns when the coefficients end within the first ten of the
  zigzag order, with a 32-bit path for values outside 16 bits. With the
  color constants of libjpeg, its pixels equal the output of libjpeg-turbo.
  The Exif orientations that mirror or turn by a half turn change the
  pixels in place, and the others take one copy. `webp` walks the
  chunks of the RIFF container and reads lossy frames, lossless frames, the
  alpha chunk beside a lossy frame, and animations. A lossy frame is a VP8
  key frame. The decoder reads its modes and coefficients with the boolean
  decoder, predicts each block from its neighbors, adds the inverse
  transform, and runs the simple or the normal loop filter over the edges of
  a macroblock in lanes of 16 pixels. After each macroblock row it converts
  the rows that no later filter changes to RGBA, with the 9-3-3-1 chroma
  filter of libwebp. A lossless frame reads prefix codes through a table of
  at most 11 bits with second tables for longer codes, the color cache, and
  backward references, and then undoes the predictor, color, subtract green,
  and palette transforms. An animation draws each frame on
  one canvas with its blend and disposal flags and hands out that canvas
  once per frame, so its frames equal the output of `WebPAnimDecoder` of
  libwebp.
- A `Picture` is the premultiplied RGBA pixels of one placement at its display
  size, with a serial number that names the placement within one `Term` and
  grows from one placement to the next. `Image::premultiplied` crops the
  source rectangle and scales it by averaging the source pixels under each
  output pixel.
- `Image::premultiplied` and `Image::scaled` share `Image::resampled`, which
  hands out the output lines one at a time to the calling thread and to the
  helper threads of `hc_internal::par`. It asks for one thread per 65,536
  pixels of the source rectangle and the output together, so a small image
  stays on the calling thread, and `par` holds the threads of all callers to
  the number of CPUs. A line depends only on the source, so the pixels are the
  same for any number of threads.
- A `Tile` is the part of a `Picture` that one row shows. It holds the first
  column, the offset inside the cell, the source rectangle, the cell size
  at placement, the image id, and the depth. The depth is the `z` of a kitty
  placement and 0 for the other protocols, and
  [Rendering](rendering.md) explains how `Scene` draws by it. Tiles live in
  `Row`, so scrolling, the scrollback limit, and reflow move and drop them
  with their row.
- A placement with `P` puts no tile on a row. `Graphics::relatives` keeps a
  `Relative` with its `Picture`, the serial number of the picture of its
  parent, the shift in columns and rows, and whether it was made on the
  alternate screen. No code that scrolls, inserts, or reflows rows moves it.
  `Term::relative_tiles` finds the top left cell of each parent when a frame
  is composed, adds the shifts from a parent down to its children, and
  returns the tiles on the visible lines, cut at the edges of the screen. It
  reads the visible rows and as many rows above and below them as the shifts
  and the heights of the relative placements can span, never the whole
  scrollback. For a virtual parent it takes the first line and the leftmost
  column of the placeholder tiles on the screen. A `Term` without a relative
  placement pays one check for a frame.
- `Term::parent` picks the parent before the old placement with the same ids
  is removed, and refuses a missing parent, a cycle, and more than
  `DEPTH_LIMIT` parents in a row. The children of a placement that is
  replaced under its ids move to the serial number of the new one.
  `Term::prune` drops the relative placements whose parent is gone, with the
  images that lose their last placement, when a command places, transmits,
  or deletes. A parent that scrolls out of the scrollback leaves its
  children in the list until then, and they show nothing.
- Tiles of the kitty protocol stay when cells are written or erased, and
  `Row::clear`, which the partial forms of erase display use, keeps them.
  Sixel tiles and the tiles of iTerm2 inline images are fragile.
  `Row::release` cuts the written columns out of them, and `Row::clear` drops
  them. `Row::reset`, which runs when a row is recycled or the whole screen is
  cleared, drops every tile.
- A kitty placement moves the cursor as kitty does, right by the columns of
  the placement and down to its last row. The protocol text says down by the
  number of rows. A Sixel image leaves the cursor on the row below the image,
  in the column where the image started. An iTerm2 inline image moves the
  cursor as a kitty placement does, through `Term::step_past`. The iTerm2
  documentation does not say where the cursor ends, and `imgcat` writes a
  newline after the image.
- The last byte of a kitty transmission, placement, or frame, of a Sixel
  image, or of an iTerm2 inline image stores a `Decode` in `Graphics::decode`
  through `Term::defer` in place of the decode. The `Decode` carries the
  payload, the stored images it reads, and the cell size of that moment, and
  `Decode::run` decodes the base64 text, reads the file of a file transfer,
  decodes the image, and scales the pixels of a placement without the
  `Term`. `Term::complete` then stores the image,
  places it, moves the cursor, and writes the reply, so the screen and the
  replies match a parse that handled the sequence in one step. While a
  `Decode` waits, `Term` reports itself paused to the parser, and
  `Parser::advance` completes it at once, so the tests, `dartel mux`, and the
  remote host, which call `advance`, decode as before.
- Each chunk of a kitty transfer is decoded from base64 on its own, because
  chafa pads every chunk. A transfer keeps at most the bytes of one image of
  4096 by 4096 pixels.
- The parts of an iTerm2 multipart file are joined as base64 text and decoded
  at `FileEnd`, so a part may end anywhere in the text. The text is held to
  `MAX_OSC_BYTES`, the limit of one OSC string, so a multipart file holds no
  more than one `File` sequence can carry. An iTerm2 image is decoded with a
  side limit of `MAX_SIDE` and scaled once into its `Picture`, and it keeps
  no image by id.
- `Term` keeps the transmitted images by id, the newest id for each image
  number, and a weak reference to every placed `Picture`. Both sets are held
  to 256 MiB by dropping the oldest entries. The frames of animations count
  toward the images.
- Replies to graphics commands and to `CSI 14 t` and `CSI 16 t` go through the
  reply buffer that other queries use. The window sets the cell size with
  `Term::set_cell_size`.
- A transfer through a file (`t=f`) or a temporary file (`t=t`) carries the
  absolute path of the file as its payload. `load` in `graphics/transmit.rs`
  resolves symbolic links, refuses anything that is not a regular file and
  anything under `/proc`, `/sys`, and `/dev` other than `/dev/shm` before it
  opens the file, and reads `S` bytes from the offset `O`, or the rest of the
  file, up to the bytes of one image of 4096 by 4096 pixels. Every failure of
  such a transfer, decoding included, gets the one reply
  `EBADF:Failed to read image file`, so a program cannot tell from the reply
  which files exist. A temporary file is deleted after the read when its
  resolved path lies under `/tmp`, `/dev/shm`, or the temporary directory of
  the process and contains `tty-graphics-protocol`.
- The indexed formats, feature queries, and transmission through shared memory
  are refused, with an `EINVAL` reply when the command names an image. Image
  payloads are decoded by `hc_internal::base64`.
