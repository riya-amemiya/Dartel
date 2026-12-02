# Threads and data flow

Each tab owns one session, and one session runs three threads. The reader
thread parses output straight into the shared `Term`, so no byte is copied into
a channel between the PTY and the parser. While `clipboard.read` is on, an
OSC 52 query also starts a `dartel-clipboard` thread that lives for that one
query.

```mermaid
sequenceDiagram
    participant Shell as Shell process
    participant Read as dartel-read thread
    participant Term as Term behind a Mutex
    participant UI as UI thread
    participant Write as dartel-write thread
    participant Clip as dartel-clipboard thread

    Shell->>Read: output bytes from the PTY
    Read->>Term: lock and run Parser advance
    Read->>Write: replies to queries
    Read->>UI: Signal Wake
    UI->>Term: lock, compose the scene, reset damage
    UI->>UI: draw
    Read->>Clip: start for the OSC 52 query taken from Term
    Clip->>Write: the clipboard as an OSC 52 reply
    UI->>Write: key, mouse, and paste bytes
    Write->>Shell: input bytes to the PTY
```

`Session` holds the state the threads share.

- `term` is the `Mutex<Term>`. The reader thread locks it for one read buffer
  at a time. The read buffer is 1 MiB. An image is decoded under this lock,
  when the last byte of its sequence arrives.
- `frame_waiting` is set by the UI thread while it waits for the lock. The
  reader thread yields while the flag is set, so a flood of output cannot
  starve a frame.
- `wake_pending` collapses wake-ups. The reader thread sends `Signal::Wake`
  only when the flag was clear, and the UI thread clears it when it starts a
  frame. A wake-up of the active tab only asks for a redraw, so when another
  tab becomes active before that frame, `View::select` reads the tab that
  left the way `View::wake` reads a background tab. Without that read the
  flag would stay set and the tab would send no wake-up again.
- `ended` is set by the reader thread when the PTY closes, before it sends
  `Signal::Exit`, so the threads of the control socket can tell a tab whose
  shell is gone from a live one before the UI thread has removed it.

The parser records an OSC 52 query in `Term`, and `Outbox` keeps the last
query of one read. The reader thread takes it with
`Term::take_clipboard_query` next to `Term::take_reply`, in the lock of that
read, and after it unlocks starts the `dartel-clipboard` thread. That thread
runs `clipboard::read`, which waits for the platform command, and sends the
reply built by `ClipboardQuery::reply` to the writer thread. The reader
thread does not wait for the clipboard, and the UI thread has no part, so the
reply does not wait for a frame. The reply is written whenever the clipboard
thread sends it, so a reply to a later query in the same output can reach the
shell first.

The UI thread sleeps in `ControlFlow::Wait`. It switches to
`ControlFlow::WaitUntil` only while a cursor blink, a synchronized-update
timeout, a notice, the next frame of a running animation on the screen, or the
next scroll of a selecting drag past the text is pending. A frame is skipped
while the application holds synchronized update mode, for at most 150 ms.

A key press that is sent to the shell requests no frame by itself. The echo
comes back through the reader thread, and its `Signal::Wake` draws the one
frame that shows it. The key press requests a frame only when it changes
something on the UI thread: it clears a selection, returns a scrolled view to
the bottom, or restarts the blink while the cursor is hidden.

One more thread, `dartel-fonts`, scans the system fonts. `main` starts it
before it builds the event loop, and `View::new` joins it after the window
exists, so the scan runs while winit connects to the display and creates the
window.

```mermaid
sequenceDiagram
    participant Main as UI thread
    participant Fonts as dartel-fonts thread

    Main->>Fonts: app scan
    Fonts->>Fonts: Library load
    Main->>Main: read the state file, build the event loop, create the window
    Fonts-->>Main: Library on join
    Main->>Main: Scene new, Gpu new, first frame
```

`App` keeps the handle of that thread for the first window. A later window
starts the thread again before it creates its window. A settings load that
changes `font.family` or `font.fallback` scans on the UI thread, where
`View::apply` builds the new `Scene`. Any other change keeps the `Scene`, and a
new font size or padding goes through `Scene::rescale`, so a color or a
shortcut changed in the settings window costs no scan.

`run` calls `crash::install` before it starts the font scan, so the panic hook
covers every thread above. A panic appends a report to `crash.log` next to the
state file, with the version, the platform, the Unix time, the thread name,
the panic message and location, and a backtrace, and then the previous hook
prints the message to standard error. A panic on the reader thread leaves the
tab without output while the window keeps running, and the report still
names the thread.
