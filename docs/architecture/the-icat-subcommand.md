# The icat subcommand

`dartel icat FILE...` is the sending side of the kitty graphics protocol. It
runs in a shell inside a terminal, writes escape codes to standard output, and
never opens a window. `main` reads the files. In a tab of Dartel, `Spool` of
`dartel-icat` writes the escape codes and hands the large images over in
temporary files. Everywhere else, `render` builds the bytes with the images in
them, and `main` writes them.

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
    columns --> wire["Wire transmit"]
    plain --> wire
    pixels --> wire
    film --> wire
    wire --> opens{"Large image, and Dartel read the probe file"}
    opens -- yes --> path["Temporary file, t=t with the path in Base64"]
    opens -- no --> chunks["Base64 in chunks of 4096 characters, m=1 on all but the last"]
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
- `compose` chooses the commands and hands them to a `Wire`. The `Wire` of
  `Vec<u8>` puts each payload into the escape code, and `render` returns those
  bytes. The one of `Spool` writes to the terminal as soon as a command is
  there, so the terminal loads one frame of an animation while the command
  shrinks the next.
- The image starts with a carriage return. A newline follows only when the
  image stops short of the last column, because a placement that reaches it
  moves the cursor to the next line. For an animation it follows the last
  command.

## Images in temporary files

The payload of an escape code passes the kernel as Base64 in pieces of a few
KiB, which takes most of the time that an animation or a wide image needs. A
command with `t=t` holds the path of a file instead, and the terminal reads the
file and deletes it. `Spool` uses it for a payload of at least `SMALLEST`
bytes.

```mermaid
sequenceDiagram
    participant icat as dartel icat
    participant file as /tmp
    participant dartel as Dartel
    icat->>file: Probe file of 3 bytes
    icat->>dartel: a=q with t=t and the path of the probe file
    par
        icat->>icat: Decode and shrink the image
    and
        dartel->>file: Read and delete the probe file
    end
    alt The probe file is gone
        icat->>file: Pixels or PNG
        icat->>dartel: a=T with t=t and the path
        dartel->>file: Read and delete
    else It is still there after PATIENCE
        icat->>file: Delete the probe file
        icat->>dartel: a=T with the image in Base64
    end
```

- The command reads no reply, so the deletion of the probe file is the answer.
  Dartel deletes a file only after it opened it, and it cannot open one on
  another machine, in another mount namespace, or of another user. The wait
  ends after `PATIENCE`, which is 200 ms, and a probe that is answered while
  the image is decoded costs no wait.
- The probe is sent once for each run of the command, and only when the images
  of one file come to `WORTHWHILE` bytes, known from the header before anything
  is decoded. A smaller image takes about as long in the escape code.
- The files are in `/tmp` and not in `TMPDIR`, because Dartel deletes a file
  only in `/tmp`, in `/dev/shm`, or in the `TMPDIR` of its own process, which a
  shell can change for its programs. Their names hold `tty-graphics-protocol`,
  the process id, and a count, only the user can read them, and a file that
  exists is never opened. A file that cannot be created or written, as on a
  full disk, puts its image into the escape code.
- `shares_files` tells whether `main` uses a `Spool`. `DARTEL_SESSION` and
  `DARTEL_BIN` have to be set, which `Pty::spawn` does for a shell in a tab.
  ssh passes neither on and `dartel mux` removes the first. The shells of
  `dartel serve` have no `DARTEL_BIN`, because the host parses their output
  with a `Term` of its own, which would read and delete the files that the
  guest shows. Under `dartel record`, which sets `DARTEL_RECORD`, the images
  stay in the output, because the recording outlives the files. Standard output
  has to be a terminal.
