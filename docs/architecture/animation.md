# Animation

The image stored under an id is the root frame. `a=f` adds the other frames,
`a=a` controls playback, and `a=c` copies rectangles between frames. `Term`
has no clock. The UI thread passes the time to `Term::animate`, which shows
the frames that are due and returns the time of the next change.

```mermaid
flowchart TD
    frame["a=f, chunks joined as for a=t"] --> canvas["Canvas: frame c, frame r, or the color Y"]
    canvas --> paint["Blend or replace the data at x, y"]
    paint --> keep["Keep the frame beside the root frame"]
    control["a=a"] --> state["State, loop count, current frame, gaps"]
    compose["a=c"] --> copy["Blend or replace a rectangle of frame r onto frame c"]
    redraw["UI thread draws a frame"] --> animate["Term animate with the time"]
    animate --> visible{"Running animation with a tile on the screen"}
    visible -- no --> none["No deadline"]
    visible -- yes --> due{"Gap of the current frame passed"}
    due -- yes --> next["Next frame, then swap the Picture of every placement"]
    due -- no --> deadline["Deadline at the end of the gap"]
    next --> deadline
    deadline --> wait["ControlFlow WaitUntil the earliest deadline"]
```

- An `Animation` holds the frames after the root frame as full-size straight
  RGBA `Image`s with their gaps, the current frame, the state, the loop count,
  the number of passes played, and the time the current frame was first shown.
  `Graphics::animations` keys it by image id. A new frame is drawn once, when
  its command arrives, so a frame never refers to another one later.
- Each placement of a kitty image with an id records a `Showing`, which holds
  a weak reference to its `Picture` and the source rectangle and sizes that
  scaled it. Showing another frame builds a new `Picture` from that frame with
  the same serial number and size, swaps it into the tiles and the relative
  placements that held the old one, and marks the visible rows that changed
  through `Damage`. The scaling
  runs under the lock of the `Term`, once per placement and frame change.
- `Term::animate` returns at once when no image has animation state. Otherwise
  it looks only at the images with a tile on a visible row. A stopped
  animation or one that waits for frames at the end gives no deadline, and a
  frame with a gap of zero or less is passed over in the same call. The root
  frame has a gap of zero until `a=a` sets one, and a new frame has 40 ms.
- The state starts stopped. `s=3` loops, `s=2` waits at the last frame for
  more frames, and `s=1` stops and resets the passes played. `v=1` loops
  forever, and `v=n` plays `n - 1` passes and stops on the last frame. The
  first call after a start shows the current frame from that time on.
- `a=a` gets a reply only when it fails. kitty answers it only when the image
  is missing, and `kitten icat` sends its control commands without `q` and
  reads no reply, so an `OK` would reach the shell as typed input.
- An animation off the screen or in a background tab does not move. When it
  comes back into view, it moves on by at most one pass and counts its gap
  again from that call.
- A frame that would make the root frame and the frames of one image larger
  than the quota is refused with `ENOSPC`. A new frame moves its image to the
  newest end of the order that the quota drops from.
- `a=d` with `d=f` or `d=F` and an image id or number removes every frame
  except the root frame and shows the root frame. Sending the image again or
  freeing its data drops its animation state.
- The window keeps the earliest deadline that `Term::animate` returned for the
  panes it shows. It is one of the deadlines of `View::deadline`, so the event loop wakes
  for it and requests a frame, and a window without a running animation on
  the screen wakes no more often than before. The wake clears the kept
  deadline and the frame it requested sets the next one, so a window whose
  frame is not drawn does not wake for the animation again.
