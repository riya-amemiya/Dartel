# The icat subcommand

`dartel icat FILE...` is the sending side of the kitty graphics protocol. It
runs in a shell inside a terminal, writes escape codes to standard output, and
never opens a window. `dartel-icat` builds the bytes, and `main` reads the
files and writes them.

```mermaid
flowchart TD
    file["Bytes of one file"] --> size{"png size reads a header"}
    size -- no --> format["Error Format"]
    size -- yes --> small{"Both sides at most MAX_SIDE"}
    small -- yes --> wide{"Wider than the window"}
    wide -- yes --> columns["PNG as it is, f=100 with c set to the columns"]
    wide -- no --> plain["PNG as it is, f=100"]
    small -- no --> huge{"A side past LARGEST"}
    huge -- yes --> large["Error Large"]
    huge -- no --> decode["png decode_within, then Image scaled"]
    decode --> pixels["RGBA pixels, f=32 with s and v"]
    columns --> chunks["Base64 in chunks of 4096 characters, m=1 on all but the last"]
    plain --> chunks
    pixels --> chunks
```

- `Window::of` reads the columns and the pixel width of the terminal from the
  window size of standard output. A `Window` keeps the columns and the width
  of one cell. Without one, as when the output is a pipe, an image keeps its
  size.
- A PNG that the terminal can decode is sent as it is, so the command does
  not inflate it. When it is wider than the window, `c` names the columns of
  the window and the terminal computes the rows from the aspect ratio.
- `MAX_SIDE` is the limit of the terminal, so an image past it is decoded by
  the command. `png::decode_within` takes the side limit, 16384 pixels here,
  and `Image::scaled` shrinks the image to the width of the window and
  `MAX_SIDE` on each side by averaging the covered pixels, weighted by alpha.
- Every command carries `q=2`, because the command reads no reply and a reply
  would reach the shell as typed input.
- The image starts with a carriage return. A newline follows only when the
  image stops short of the last column, because a placement that reaches it
  moves the cursor to the next line.
