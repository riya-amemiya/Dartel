# The icat subcommand

`dartel icat FILE...` is the sending side of the kitty graphics protocol. It
runs in a shell inside a terminal, writes escape codes to standard output, and
never opens a window. `dartel-icat` builds the bytes, and `main` reads the
files and writes them.

```mermaid
flowchart TD
    file["Bytes of one file"] --> small{"PNG with both sides at most MAX_SIDE"}
    small -- yes --> wide{"Wider than the window"}
    wide -- yes --> columns["PNG as it is, f=100 with c set to the columns"]
    wide -- no --> plain["PNG as it is, f=100"]
    small -- no --> size{"png, gif, jpeg, or webp size reads a header"}
    size -- no --> format["Error Format"]
    size -- yes --> huge{"A side past LARGEST"}
    huge -- yes --> large["Error Large"]
    huge -- no --> several{"GIF or WebP with more than one frame"}
    several -- no --> decode["png decode_within or the decode of gif, jpeg, or webp, then Image scaled when the image is too large"]
    decode --> pixels["RGBA pixels, f=32 with s and v"]
    several -- yes --> film["First frame with an image number, a=f for each later frame, a=a to start"]
    columns --> chunks["Base64 in chunks of 4096 characters, m=1 on all but the last"]
    plain --> chunks
    pixels --> chunks
    film --> chunks
```

- `Window::of` reads the columns and the pixel width of the terminal from the
  window size of standard output. A `Window` keeps the columns and the width
  of one cell. Without one, as when the output is a pipe, an image keeps its
  size.
- A PNG that the terminal can decode is sent as it is, so the command does
  not inflate it. When it is wider than the window, `c` names the columns of
  the window and the terminal computes the rows from the aspect ratio.
- `MAX_SIDE` is the limit of the terminal, so a PNG past it is decoded by the
  command, and so is every GIF, JPEG, and WebP, which the terminal cannot
  read. A JPEG reports its size as it is shown, after its Exif orientation,
  and a WebP with an extended header reports its canvas. The decoders take
  the side limit, 16384 pixels here. `Image::scaled` shrinks the image to the
  width of the window and `MAX_SIDE` on each side by averaging the covered
  pixels, weighted by alpha, and only when the image is larger than that.
  Otherwise the pixels are sent as they were decoded. A large image is shrunk
  on several threads, as [Images](images.md) describes.
- A GIF or a WebP with more than one frame is sent as an animation.
  `Frames::count` of `gif` walks the blocks of the file and that of `webp`
  its chunks, both without decoding, so a still file is decoded once.
  `animate` takes any `Animation`, which hands out one composed screen
  at a time, so the command never holds every frame. It sends the first frame
  as the placement with the image number 1, sets the gap of that frame with
  `a=a` and `r=1`, sends each later frame with `a=f`, `X=1`, and its gap in
  `z`, and starts the animation with `a=a`, `s=3`, and the loop count in `v`.
  A number names the newest image that carries it, so one fixed number serves
  every file. Every frame is shrunk to the size of the first.
- The terminal refuses a frame once the root frame and the frames of one image
  pass 256 MiB, so `animate` stops before the frame that would pass it.
  `QUOTA` in `dartel-icat` holds the same value as `QUOTA` in
  `graphics/mod.rs`.
- Every command carries `q=2`, because the command reads no reply and a reply
  would reach the shell as typed input.
- The image starts with a carriage return. A newline follows only when the
  image stops short of the last column, because a placement that reaches it
  moves the cursor to the next line. For an animation it follows the last
  command.
