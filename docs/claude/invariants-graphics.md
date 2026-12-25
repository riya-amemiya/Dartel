# Invariants of Images and Graphics

- An image is one `Picture` cut into `Tile`s that live in the rows it covers.
  `Row::reset` drops every tile, `Row::clear` keeps the tiles of the kitty
  protocol, and `Row::release` cuts the written cells out of Sixel tiles and
  the tiles of iTerm2 inline images, which are both fragile. A new way to
  blank a row picks one of the three.
- `Graphics::pending` holds the bytes of one unfinished transfer, tagged by
  `Gather`: the data of a Sixel image between `hook` and `unhook`, or the
  base64 text of an iTerm2 multipart file with its arguments. `Gather` is
  `Copy`, so the slot keeps the drop of the `Option<(bool, Vec<u8>)>` it
  replaced, and the parser benchmark keeps its instruction counts. A new
  `MultipartFile`, a `FilePart` that holds a semicolon or passes
  `MAX_OSC_BYTES`, and the start of a Sixel image end a multipart file.
  `sixel_end` takes the slot only while it holds a Sixel image, because the
  parser calls `unhook` at the end of every DCS that reached passthrough,
  Sixel or not.
- A kitty transfer through a file or a temporary file checks the resolved path
  before `File::open`, because opening a pipe or a device can block the reader
  thread or act on the device. Every failure of such a transfer, decoding
  included, answers `EBADF:Failed to read image file`, since the path can come
  from a program on the far side of ssh that must not learn which local files
  exist. A temporary file is deleted only when its resolved path, not the path
  in the payload, is in a temporary directory and holds
  `tty-graphics-protocol`, so a link in a temporary directory never deletes a
  file outside one or a file without that name.
- Reading the file of a kitty file transfer, and decoding, scaling, and
  painting the pixels of an image run in `Decode::run`, which takes no
  `Term`, and the steps that change `Term` run
  in `Term::complete`. A new image command or format defers its slow part
  through `Term::defer` and carries in its `Job` everything that it reads,
  such as the cell size, the window size, and the images it draws on,
  because the window can change both sizes while the reader thread holds no
  lock. `Term` stays paused while `Graphics::decode` holds a `Decode` or a
  `Mark` waits, so only the end of an OSC, DCS, or APC string may defer one.
- A `Picture` holds premultiplied RGBA. Its serial number names one placement
  of one `Term` and repeats across tabs, so `Gpu` keys textures by the address
  of the `Arc<Picture>`. The pixels of a `Picture` never change. A frame change
  of an animation builds a new `Picture` with the serial number and the size
  of the old one and swaps it into the tiles, so the old one is gone before
  `Gpu::draw` and `Gpu` writes the new pixels into its texture. Keep every
  reference to the old `Picture`, such as a row of `Scene`, dropped by the
  frame that shows the new one, or `Gpu` creates a new texture for it.
- `dartel icat` reads no reply, so every command it writes carries
  `q=2`. It sends a PNG as it is while both sides are at most `MAX_SIDE`, with
  `c` set to the columns of the window when the image is wider. Every other
  image is decoded with a side limit of `LARGEST` and sent as RGBA pixels,
  shrunk with `Image::scaled` only when it is wider than the window or past
  `MAX_SIDE` on a side. It ends with a newline only when the image stops short
  of the last column, because the terminal moves the cursor to the next line
  itself when a placement reaches that column. A new format adds its size
  reader and its decoder as a crate under `crates/image/codec` and takes the
  RGBA path, and it adds an arm for its signature to `decoded` in
  `graphics/inline.rs` so that iTerm2 inline images read it too.
- `Spool` of `dartel-icat` passes a large payload in a file of `/tmp` with
  `t=t` once Dartel has deleted its probe file, and in the escape code
  otherwise. It takes the deletion as the answer, so a `t=t` transfer, a query
  with `a=q` included, keeps deleting the file that it could open, and the
  rules on the directory and on `tty-graphics-protocol` in the name stay the
  same on both sides. `shares_files` admits only a shell whose output reaches
  the window alone. A `Term` that parses the output of a shell for someone
  else, such as the host of `dartel serve`, would delete the files that the
  window shows, so its shells get no `DARTEL_BIN`, and a program that keeps the
  output, such as `dartel record`, sets `DARTEL_RECORD`.
- An animation goes through `animate` in `dartel-icat`, which takes any
  `Animation` and holds one frame at a time. `QUOTA` there equals `QUOTA` in
  `graphics/mod.rs`, because the terminal refuses the frame that passes it and
  the command reads no reply that would say so.
- A virtual placement of a Unicode placeholder holds its `Picture` in
  `Graphics::virtuals` and puts no tile on a row. The U+10EEEE cells that show
  it are text, and `Row::combine` stores their marks without setting the
  marked flag, so neither `Scene::compose_row` nor text extraction reads
  them. `Scene::compose` adds their tiles after `compose_rows` for the lines
  it rebuilt, through `Term::placeholder_tiles`, so a change to virtual
  placements sets `damage.full`. Keep placeholder checks out of
  `Scene::compose_row` and the write paths.
- A relative placement lives in `Graphics::relatives` and puts no tile on a
  row. It names its parent by the serial number of the `Picture`, so a frame
  change of an animation keeps that number, and a placement that replaces
  another one under the same ids hands its number to the children in
  `Term::present`. Its place is worked out on each frame by
  `Term::relative_tiles` and never stored, so the code that moves rows knows
  nothing of it. `Term::prune` drops the ones whose parent is gone. It runs
  after a delete and before a command looks for a parent, so no command
  finds a placement that hangs on nothing. Code that removes, lists, or
  counts placements looks at the rows, at `Graphics::virtuals`, and at
  `Graphics::relatives`.
- `Term` has no clock. `Term::animate` takes the time, shows the frames that
  are due, and returns the next deadline only for a running animation with a
  tile on the screen. It returns at once when no image has animation state,
  and the window calls it for each pane on the screen on every frame. The 15
  second timeout of a progress line lives in `View` for the same reason, and
  `Term::take_progress_change` reports every `OSC 9 ; 4` so that a repeated
  value renews it.
