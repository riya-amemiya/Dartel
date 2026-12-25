# Images

Dartel draws images sent with Sixel, with the kitty graphics protocol, or with the iTerm2 inline image protocol. An image belongs to the rows it covers, so it scrolls into the scrollback with them and moves with them when the window width changes. Clearing the screen with `CSI 2 J`, a full reset, and entering the alternate screen with mode 1049 remove the images on the screen. After a font size change, images are scaled to the new cell size.

An application can read the cell size from the pixel fields of the window size, from `CSI 14 t`, and from `CSI 16 t`. The answer to the primary device attributes request lists Sixel.

An image is at most 4096 pixels on each side. Each tab, or each pane of a split tab, keeps up to 256 MiB of images sent for later display, animation frames included, and up to 256 MiB of displayed images, and drops the oldest ones beyond that.

## Sixel

- 256 color registers. The first 16 hold the VT340 colors, and the others repeat them until the image defines them.
- Colors are defined in RGB or in HLS.
- Pixels are square, whatever aspect ratio the sequence names.
- Pixels the data leaves unpainted take the background color, unless the second parameter of the sequence is 1.
- After an image, the cursor is on the row below it, in the column where the image started.
- Text written over an image removes the image from those cells.

## kitty graphics protocol

- The actions are transmit (`a=t`), transmit and display (`a=T`), display (`a=p`), delete (`a=d`), query (`a=q`), animation frame (`a=f`), animation control (`a=a`), and frame composition (`a=c`).
- The formats are RGB (`f=24`), RGBA (`f=32`), and PNG (`f=100`), each with optional zlib compression (`o=z`) and split into chunks with `m`.
- Image ids (`i`), image numbers (`I`), placement ids (`p`), and replies with the quiet levels of `q`.
- A placement takes a source rectangle (`x`, `y`, `w`, `h`), an offset inside the first cell (`X`, `Y`), a size in cells (`c`, `r`), and the cursor policy (`C`).
- `z` orders images. An image with a `z` of 0 or more is drawn above the text, and 0 is the default. An image with a negative `z` is drawn under the text and above the background colors of the cells, and one with a `z` below -1,073,741,824 is also drawn under those background colors, so it shows only where cells have the default background. Of two images with the same `z`, the one with the lower image id is drawn first. Sixel and iTerm2 images have a `z` of 0.
- `P` places an image relative to another placement. `P` is the image id and `Q` the placement id of that parent, and `H` and `V` count the columns and rows from its top left cell, to the left and up when they are negative. Without `Q`, the oldest placement of the image `P` is the parent. The cursor stays in place. The image moves with its parent, is cut off at the edges of the screen, and is removed with its parent, and its data is freed when the image has no other placement.
- A parent can be a relative placement itself. A missing parent gets the reply `ENOPARENT`, a parent that depends on the placement itself gets `ECYCLE`, a placement with more than 8 placements above it gets `ETOODEEP`, and a placement that names itself or has `U=1` gets `EINVAL`.
- Delete takes the targets `a`, `c`, `f`, `i`, `n`, `p`, `q`, `r`, `x`, `y`, and `z`, and the uppercase forms also free the image data. `q` and `z` compare the `z` of a placement, and `z` also reaches the placements in the scrollback. `f` and `F` remove every frame of the image named by `i` or `I` except the root frame.
- Data is read from the escape code (`t=d`), from a file (`t=f`), or from a temporary file (`t=t`), whose absolute path is the payload. The file must be a regular file outside `/proc`, `/sys`, and `/dev`, symbolic links are followed, and `S` and `O` read `S` bytes from the offset `O`. A temporary file is deleted after the read when its path lies in `/tmp`, `/dev/shm`, or `TMPDIR` and contains `tty-graphics-protocol`. Every failure to read or decode a file gets the same reply, `EBADF:Failed to read image file`.
- Transmission through shared memory is not supported, and neither are the indexed formats (`f=8`, `f=16`) and feature queries (`e`). Such a command gets an error reply when it names an image.
- Text written over an image leaves it in place, and so do the erase commands other than `CSI 2 J`.

## kitty Unicode placeholders

- `U=1` with `a=p` or `a=T` creates a virtual placement of `c` columns and `r` rows. It needs an image id, puts nothing on the screen, and leaves the cursor in place. The image is scaled into that rectangle and keeps its aspect ratio.
- The character U+10EEEE shows one cell of a virtual placement. Its foreground color is the image id, a 256-color index or a 24-bit color, and its underline color is the placement id. Without a placement id, the newest virtual placement of the image is shown.
- The first, second, and third combining marks from the kitty list of row and column diacritics give the row, the column, and the most significant byte of the image id. A cell whose marks are missing takes them from a placeholder cell directly to its left with the same foreground and underline colors: no marks continue its row in the next column with its high byte, a row alone continues the column on the same row, and a row and a column take its high byte when they follow its column.
- Placeholder cells are ordinary text, so they scroll, wrap, and are erased or overwritten like other characters. Their combining marks are not drawn and are not part of copied text. A cell outside the rectangle of its placement shows nothing.
- Delete removes virtual placements only for the targets `i`, `n`, and `r` and their uppercase forms. Sending an image again, or a placement with the same image id and placement id, removes its virtual placements, and so does dropping the image or its picture at the 256 MiB limits.
- An animation shown through placeholders plays while one of its placeholder cells is on the screen.
- `z` of a virtual placement orders its cells like the `z` of any other placement.
- A virtual placement can be the parent of a relative placement. `H` and `V` then count from the first line and the leftmost column of its placeholder cells on the screen, and the image is not shown while none of them is on the screen.

## kitty animation

- `a=f` adds a frame to the image named by `i` or `I`. The data is drawn at `x`, `y` onto a canvas that is the frame `c`, or the color `Y` in 32-bit RGBA, transparent black by default. `r` edits that frame instead of adding one. `X=1` replaces the canvas pixels, and the default is alpha blending. `z` is the gap in milliseconds, 40 for a new frame by default, and a negative gap makes a frame that is skipped.
- `a=a` stops the animation with `s=1`, runs it with `s=3`, and runs it until the last frame and waits there for more frames with `s=2`. `v=1` loops forever, which is the default, and a larger `v` plays the frames `v - 1` times and stops on the last frame. Stopping resets the loop count. `c` makes a frame the current one, and `r` with `z` sets the gap of a frame. A control command gets a reply only when it fails.
- `a=c` copies the rectangle of size `w` by `h` at `X`, `Y` in frame `r` onto `x`, `y` in frame `c`, blending by default and replacing with `C=1`. A missing image or frame gets `ENOENT`, and a rectangle outside the image or two overlapping rectangles in one frame get `EINVAL`.
- A new animation is stopped. The root frame has no gap until `a=a` gives it one, so a running animation skips it.
- A frame number past the last frame gets `ENOENT`, and frame data outside the image gets `EINVAL`. A frame that would make the frames of one image larger than 256 MiB gets `ENOSPC`.
- An animation plays only while one of its placements is on the screen of the active tab, or of a pane that the window shows, and it waits where it is while it is out of view.

## iTerm2 inline images

- `OSC 1337 ; File = arguments : data` shows one image, with BEL or ST as the terminator. The arguments are `key=value` pairs separated by semicolons, and the data is the file in base64.
- `OSC 1337 ; MultipartFile = arguments` starts a file in parts, each `OSC 1337 ; FilePart = data` adds the next piece of the base64 text, and `OSC 1337 ; FileEnd` shows the image. The pieces are joined before decoding, so a part may end anywhere in the text. A transfer whose text passes 16 MiB, a part that holds a semicolon, a new `MultipartFile`, and a Sixel image end the transfer without showing anything.
- Only `inline=1` shows the image. A file without it is a download in iTerm2, and Dartel ignores it.
- `width` and `height` take a number of cells, a number of pixels with `px`, a percentage of the width or the height of the window with `%`, or `auto`, which is the default. A value that is not a positive number counts as `auto`. `preserveAspectRatio=0` stretches the image to the given width and height, and by default the image keeps its aspect ratio and takes the largest size that fits both. With one side given, the other follows the aspect ratio. With both sides `auto`, the image keeps its own size, and one wider than the window is scaled to the width of the window. A result larger than 4096 pixels on a side is scaled down to 4096, keeping its proportions.
- `name`, `size`, `type`, and other keys are read and ignored.
- PNG, JPEG, GIF, and WebP are recognized by their data, not by `name`. An animated GIF or WebP shows its first frame and does not play. Data that is not base64, a damaged file, a file in another format, and an image larger than 4096 pixels on a side show nothing and leave the cursor in place.
- The image starts at the cursor. After it, the cursor is on its last row, in the column right of the image, or at the start of the next line when the image reaches the last column. An image taller than the rows below the cursor scrolls the screen.
- Text written over an image removes the image from those cells, and so do the erase commands. An image replaces the Sixel and iTerm2 images under it.

```console
$ printf '\033]1337;File=inline=1;width=40:%s\a' "$(base64 < photo.jpg | tr -d '\n')"
```

## Showing image files

`dartel icat FILE...` shows PNG, GIF, JPEG, and WebP files, one below the other, in the terminal that runs it. Dartel puts no `dartel` command on `PATH`, so run it as `"$DARTEL_BIN" icat FILE...` or through the `dartel` function under [Control socket](control-socket.md).

```console
$ dartel icat photo.png diagram.png
```

- Each file is sent with the kitty graphics protocol inside the escape code, so the command works in Dartel and in other terminals that read image data that way. It reads no reply, and a terminal without the protocol shows nothing.
- In a tab of Dartel, a large image goes through a temporary file in `/tmp` that only you can read, which Dartel deletes as soon as it has read it. The image stays in the escape code over ssh, in `dartel mux`, in `dartel record`, and wherever Dartel cannot open the file, such as in a container. When another program records the terminal, `env -u DARTEL_SESSION dartel icat FILE` keeps the image in the output.
- An image starts in the first column. One wider than the window is scaled to the width of the window, and its height follows its aspect ratio.
- A PNG of at most 4096 pixels on each side is sent as it is. Every other image is decoded by the command and sent as RGBA pixels, shrunk to at most the width of the window and 4096 pixels on each side when it is larger. An image larger than 16384 pixels on a side is refused.
- A GIF with several frames plays as an animation. A delay under 20 ms becomes 100 ms. A file without a loop count plays once, a loop count of 0 plays forever, and a loop count of `n` plays `n + 1` times. Frames are sent until the next one would pass the 256 MiB that the terminal keeps for one image, and a damaged frame ends the animation with the frame before it.
- A JPEG is turned as its Exif orientation says. Baseline, extended sequential, and progressive files with 8-bit samples are read, in gray, YCbCr, RGB, CMYK, and YCCK, with any sampling factors and with restart intervals. Files with arithmetic coding, lossless and hierarchical files, and 12-bit files are refused.
- A WebP is read in its lossy and its lossless form, with or without transparency. One with several frames plays as an animation. A delay under 20 ms becomes 100 ms, a loop count of 0 plays forever, and a loop count of `n` plays `n` times. The frames stop at the same 256 MiB as those of a GIF, and a damaged frame ends the animation in the same way. The Exif orientation of a WebP is not applied.
- A file in another format, or one the command cannot read, stops the command with a message and status 1. The images before it stay on the screen.
