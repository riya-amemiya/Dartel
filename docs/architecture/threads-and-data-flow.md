# Threads and data flow

Each tab owns one session, or one for each of its [panes](panes.md) once it is
split, and the session of a local shell runs three
threads. A session on a shell of another machine runs a `dartel-remote`
thread in place of the PTY, which [Remote mode](remote.md) describes. The reader
thread parses output straight into the shared `Term`, so no byte is copied into
a channel between the PTY and the parser. One `dartel-clipboard` thread,
started at the first copy, paste, or OSC 52 write or query, or on Linux at
the first selection, and shared by every session and window, runs all of the
clipboard work.

```mermaid
sequenceDiagram
    participant Shell as Shell process
    participant Read as dartel-read thread
    participant Term as Term behind a Mutex
    participant UI as UI thread
    participant Write as dartel-write thread
    participant Clip as dartel-clipboard thread

    Shell->>Read: output bytes from the PTY
    Read->>Term: lock and run Parser advance_until_paused
    Read->>Read: decode an image with the lock released
    Read->>Term: lock, complete the image, and parse the rest
    Read->>Write: replies to queries
    Read->>UI: Signal Wake
    UI->>UI: wait until no read arrived for 1 ms, at most 8 ms
    UI->>Term: lock, compose the scene, reset damage
    UI->>UI: draw
    Read->>Clip: OSC 52 write and query jobs, in that order
    UI->>Clip: copy, paste, and primary selection jobs
    Clip->>Write: the clipboard as an OSC 52 reply
    Clip->>UI: Call Pasted with the text of a paste
    UI->>Write: key and mouse bytes, held while a paste is on its way
    UI->>Write: the paste, then the held bytes
    Write->>Shell: input bytes to the PTY
```

`Session` holds the state the threads share.

- `term` is the `Mutex<Term>`. The reader thread locks it for one read buffer
  at a time. The read buffer is 1 MiB. The last byte of an image sequence
  ends that lock early. `Parser::advance_until_paused` returns there, and the
  reader thread takes the `Decode` with `Term::take_decode`, unlocks, runs
  `Decode::run`, and locks again to hand the `Decoded` to `Term::complete`
  before it parses the rest of the buffer. A large image is therefore
  decoded while frames are drawn and the control socket is answered.
  `Decode::run` scales a large image on the helper threads of
  `hc_internal::par` too, and they end before it returns. While the
  control socket is on, a shell mark ends a parse too, and the reader thread goes
  on in the same lock after `Keeper::collect` took the bytes before it. Each
  part of a buffer counts in `fed`, and the replies, the clipboard jobs, and
  the wake-up of a part are sent after it unlocks.
- `frame_waiting` is set by the UI thread while it waits for the lock. The
  reader thread yields while the flag is set, so a flood of output cannot
  starve a frame.
- `fed` counts the reads that the reader thread has parsed, and it rises
  before the thread unlocks the `Term`. The UI thread
  reads it to see whether output arrived since it last looked.
- `wake_pending` collapses wake-ups. The reader thread sends `Signal::Wake`
  only when the flag was clear, and the UI thread clears it when it starts a
  frame. A wake-up of a pane on the screen only starts the wait below and draws
  nothing by itself, so when another
  tab becomes active before that frame, `View::select` reads the tab that
  left the way `View::wake` reads a background tab. Without that read the
  flag would stay set and the tab would send no wake-up again. `View::enlarge`
  reads the panes that it hides for the same reason.
- `changed` is a `Condvar` of the lock of the `Term`, on which a `run` or a
  `wait` of the control socket rests in `Handle::rest`. The reader thread
  notifies it after it unlocks, and only when the shell marks in a part of the
  output moved `Term::stage`, `Term::running`, or `Term::finished`, or when
  `awaited` is set, which a `wait` in a tab without shell integration does to
  hear of the next output.
- `ended` is set by the reader thread when the PTY closes, or when a remote
  session gets `Exit` or fails, before it sends `Signal::Exit`, so the threads of the control socket can tell a tab whose
  shell is gone from a live one before the UI thread has removed it.
  `Shared::end` sets it under the lock of the `Term` and notifies `changed`.
- `hold` is the `shell.hold` setting as a byte, which `View::apply` stores in
  every session after a load, and `held` is a `OnceLock<Ending>`. When the read
  loop ends, the reader thread calls `Leader::wait`, which blocks in `waitid`
  with `WEXITED | WNOWAIT` until the shell has exited and returns its status
  without reaping it, so `Session::close` still reaps it with `try_wait`. When
  `Hold::keeps` accepts that status, the thread fills `held` with
  `Ending::Exited` before it sets
  `ended`, so a request thread that sees `ended` also sees the decision.
  `Session::closing` is `ended` without `held`, and the control socket treats
  only such a tab as closed.
- `Shared::panicked` runs the whole read loop of a `dartel-read` thread, of a
  local shell and of a remote session, inside `catch_unwind`. After a panic it
  fills `held` with `Ending::Panicked`, whatever `hold` says, and sets
  `ended`, and the thread then sends `Signal::Exit`. The shell of such a tab
  still lives, though a command that prints more than the PTY buffers blocks,
  and `Session::close` ends it with the tab.

The parser records an OSC 52 write and an OSC 52 query in `Term`, and
`Outbox` keeps the last of each for one read, without their order inside
that read. The reader thread takes them with `Term::take_clipboard` and
`Term::take_clipboard_query` next to `Term::take_reply`, in the lock of that
read. After it unlocks, it hands them to `clipboard::submit` as a
`Job::Write` and then a `Job::Query`. `clipboard::submit` starts the
`dartel-clipboard` thread the first time and sends each job on its channel.
That thread runs the jobs one at a time in the order they were sent. A write
runs `put` with the commands of `WRITERS`, and a query runs `take` with those
of `READERS` and sends the reply built by `ClipboardQuery::reply` to the
writer thread of the session that asked. A query therefore reads the
clipboard after every write that a session sent before it. No lock is held
while a job runs, and neither the reader thread nor the UI thread waits for
the platform command. The UI thread has no part in OSC 52, so neither a
write nor a reply waits for a frame. The reply is written whenever the
clipboard thread sends it, so a reply to a later query in the same output can
reach the shell first.

`take` gives the command one end of a `UnixStream` pair as its standard
output, and `put` gives it one as its standard input. The other end has a
timeout. `wl-paste` and `xclip` ask the program that owns the selection for
its text, so they never end while that program hangs. A paste has `LIMIT`,
5 seconds, from the moment it was asked for, so several pastes in a row from
a program that hangs end 5 seconds after the last one and not 5 seconds after
each other. A command that is still silent then is killed, the paste brings
no text, and the next job runs. A query and `put` count `LIMIT` from the start
of their own job, and `put` also waits that long for the exit of the command.

A copy in a window submits a `Job::Write` through `clipboard::write`. On
Linux, the end of a selection submits a `Job::Select` with its text through
`clipboard::select`, which runs `put` with the commands of
`PRIMARY_WRITERS`, `wl-copy --primary` and then `xclip -selection primary`.
After the event loop ends, `clipboard::finish` submits a `Job::Finish` and
waits at most `LIMIT` for its answer, so the jobs before it still run.

A paste goes to the clipboard thread and comes back, and the UI thread draws
and takes input meanwhile:

```mermaid
sequenceDiagram
    participant User
    participant UI as UI thread
    participant Clip as dartel-clipboard thread
    participant Write as dartel-write thread

    User->>UI: Paste
    UI->>Clip: Job Read with the number 7
    UI->>UI: Session wait 7
    User->>UI: a key
    UI->>UI: Session send holds its bytes behind 7
    Clip->>UI: Call Pasted 7 with the text
    UI->>UI: Session arrive 7 returns the held bytes
    UI->>Write: the text, then the held bytes
```

`Common::read` numbers each paste and submits a `Job::Read`, or on Linux a
`Job::ReadPrimary` for a middle click. The job holds a closure that sends
`Call::Pasted` with the number and the text over the channel of
`App::calls` and wakes the event loop with `Signal::Control`.
`App::deliver` looks for the one that waits for the number.

- A `Session` keeps `Keys`, the sender of the writer thread and a queue with
  one entry for each paste on its way, which holds the number and the byte
  strings that `Session::send` got after it. `Session::arrive` takes the
  first entry out, and `Session::pass` sends without looking at the queue.
  The bytes of a key pressed after a paste therefore reach the shell after
  the paste, also with several pastes in a row. A paste without text only
  lets its held bytes go. The replies of the reader thread and
  `dartel send` have their own clone of the sender and are never held.
- `Search` keeps the number and the length that the query had, and
  `Search::fill` inserts the text there, so the characters typed after the
  paste show at once and stay behind it.
- The settings window keeps the number as an `Event::Wait` in the queue of
  its input, which [Settings window](settings-window.md) describes.

A program that redraws part of the screen without synchronized update mode,
such as a progress bar that erases its lines and prints them again, often
writes the erase and the new text with separate writes, and a frame drawn
between two of them shows the erased lines. A wake-up of a pane on the screen
therefore puts a `Settle` in `View::quiet` instead of asking for a frame.
`Settle` keeps the time of that wake-up, the sum of `fed` over the panes on the
screen, and a deadline
1 ms later. At the deadline `View::rest` reads `fed` again: when it is
unchanged, or 8 ms have passed since the wake-up, it clears `View::quiet`
and asks for the frame, and otherwise it waits 1 ms more. Output that
arrives in one piece is therefore drawn 1 ms after it was parsed, and a
flood of output is drawn every 8 ms. A frame that anything else asks for,
such as a key or a blink, is drawn at once and shows what was parsed so far.
The one wake-up that follows input sent to the active tab skips the wait, as
described below.

While the control socket is on, the reader thread also keeps the bytes of the
last output, so `dartel read --output` can print an output from its first line.
It only copies them. They are parsed a second time and become text when a
request asks for them, as
[Terminal state](terminal-state.md#replay-of-an-output) describes.

```mermaid
sequenceDiagram
    participant Read as dartel-read thread
    participant Term as Term behind a Mutex
    participant Keep as dartel-output thread
    participant File as File without a name
    participant Request as dartel-request thread

    Read->>Term: parse up to a mark or the end of the bytes
    Read->>Read: copy the bytes into the buffer of the Log
    Read->>Keep: the buffer once it holds 1 MiB
    Keep->>File: create with mode 0600, remove the name, write
    Keep->>Read: the emptied buffer
    Request->>Term: lock, Keeper read, unlock
    Request->>Keep: wait until the bytes sent so far are written
    Request->>File: read_exact_at in blocks
    Request->>Request: parse the blocks in the Replay, send the text
```

- `Shared::output` is a `Keeper`, which holds the `Log` of the running or last
  command: the `Replay` at its start, the sizes that the tab took since, the
  buffer, and the `Spool` with the file. `Keeper::collect` runs in the lock in
  which the bytes were parsed. The first full buffer starts the `Spool` and its
  thread, so an output of less than 1 MiB starts no thread and opens no file.
- A `Log` ends at `LIMIT`, 16 MiB. The copy costs about 0.1 ms per MiB, so a
  command pays at most about 2 ms for it, however much it prints. `collect` then
  calls `Term::cut_output`, and the text after the cut comes from the
  scrollback. When the cut has left the scrollback too, `GAP` stands between
  the two parts.
- The file is `output-PID-N` in the directory of the state file. `create`
  opens it with `create_new` and mode 0600 and removes its name before the
  first byte is written, so only the descriptor of this process reaches it,
  and the system frees it when the process ends in any way.
- `Shelf` is the state that the threads share: the open file with the number of
  bytes written, or the reason why it failed. The `Spool` drops its `Shelf`
  before its channel, so the `dartel-output` thread holds the last reference,
  leaves the buffers that nobody can read, and closes the file outside the lock
  of the `Term`. A request thread that is reading the file keeps the `Shelf`
  until its answer is sent.
- The next `OSC 133 ; C` starts a new `Log`, `ESC [ 3 J` starts one with the
  rows written since, and a full reset drops it. `Session::close` and a load
  that turns `control.enabled` off call `Keeper::keep` with `false`, which drops
  it too, because a program that outlives the shell can keep the reader thread
  and its `Shared` alive after the pane has closed.

The UI thread sleeps in `ControlFlow::Wait`. It switches to
`ControlFlow::WaitUntil` only while the wait of a `Settle`, a cursor blink,
a synchronized-update timeout, a notice, the next frame of a running animation on the screen, the
next scroll of a selecting drag past the text, or the packing of a scrollback
whose output has stopped is pending. A frame is skipped
while the application holds synchronized update mode, for at most 150 ms. In a
split tab, only the pane of that application keeps its last picture, and the
frame draws the others.

The blink of the cursor is timed in `View`, because `Term` has no clock.
Each frame sets `View::blinking` only while the window has the focus and the
cursor of the active tab, in a split tab that of the pane with the focus, is
visible and blinking, from `cursor.blink` or from
the program in the tab, and `View::deadline` asks for the next half period of
500 ms only while it is set. A frame at that deadline rebuilds no line of the
`Scene`, because the cursor is an overlay drawn over the cached lines, so it
only appends the cursor quad or leaves it out. A steady cursor, a hidden
cursor, and a window without the focus ask for no frame, and an idle window
sleeps.

A key press that is sent to the shell requests no frame by itself. It puts
the id of the session in `View::echo`, as text committed by the IME and a
paste through `View::pour` do. The echo comes back through the reader
thread, and its `Signal::Wake` reaches `View::wake`, which finds that id in
`View::echo`, clears it, drops a pending `Settle`, and asks for the one
frame that shows the echo at once, without the 1 ms wait. Later wake-ups
wait on a `Settle` again, so the output of a command that the key started is
still gathered into frames. The key press requests a frame only when it changes
something on the UI thread: it clears a selection, returns a scrolled view to
the bottom, or restarts the blink while the cursor is hidden.

Two more threads run only until the first window exists. `dartel-gpu` opens
the wgpu instance, an adapter, the device, the shader, and the atlas
textures, and `dartel-fonts` scans the system fonts. `main` starts both
before it builds the event loop, and `View::new` joins them after the window
exists, so the device opens and the scan runs while winit connects to the
display and creates the window. The scan starts helper threads of
`hc_internal::par`, at most one fewer than the CPUs, before it reads the font
directories. The walk of the directories sends each font file to them
through a channel, they parse the files while the walk goes on, and the
`dartel-fonts` thread parses the files left after the walk.

The shell of the first tab starts before both of them. `run` starts the helper
that becomes the shell, as [The start of a shell](shell-start.md) explains,
before it reads the state file. `Early::start` in `app/early.rs` runs right
after the state file is read. It opens the control socket when
`Config::control` is on, spawns the session with id 0, and hands both to
`App::new`, so the shell reads its start-up files while winit connects
to the display, the device opens, and the fonts are scanned. The `dartel-read`
thread parses what the shell prints into its `Term` in the meantime, and
`View::open` takes the session from `Common::first` for the first tab, so the
first frame already shows a prompt that was printed by then.

The session needs the size of its grid and of a cell in pixels before a font
is loaded. The grid is `window.lines` by `window.columns`, and the cell comes
from `cell.txt` next to the state file, which `early::remember` writes after
the first window opened, with the font size, the cell adjustments, and the
family that the cell belongs to. The shell starts early only when these lines
match the settings of the start. Without the file, after a change of one of
these settings, and when the control socket is on but could not be opened,
`View::open` spawns the shell after the window exists. The early session
becomes the first pane with the size it was spawned with as `Pane::fit`, so
`View::fit` resizes it, and the shell gets a `SIGWINCH`, only when the window
got another size, as on a display with another scale factor. While the window
does not have the size of the settings yet, `View::resized` holds the size it
has, and the first frame fits the session to the last size that arrived.

The threads of a session and of the control socket reach the event loop
through a `Waker`, which holds the event loop proxy in a `OnceLock` that
`App::new` fills. Until then a wake-up is dropped, and `App::new` sends one
for the early session instead, while the end of a shell and a call of the
control socket wait for the proxy. The event loop delivers these signals only
after `App::resumed` has built the first window, so each finds its tab.

```mermaid
sequenceDiagram
    participant Main as UI thread
    participant Shell as Shell of the first tab
    participant Read as dartel-read thread
    participant Device as dartel-gpu thread
    participant Fonts as dartel-fonts thread
    participant Helpers as par helper threads
    participant Coverage as dartel-coverage thread

    Main->>Main: read the state file and cell.txt
    Main->>Shell: Early start
    Shell->>Shell: start-up files
    Main->>Device: app prepare
    Main->>Fonts: app scan
    Device->>Device: instance, adapter, device, shader, atlas textures
    Fonts->>Helpers: start
    Main->>Main: build the event loop, create the window
    Shell->>Read: prompt
    Read->>Read: parse into the Term
    Fonts->>Helpers: each font file of the walk
    Helpers->>Helpers: parse the name, OS/2, and post tables
    Fonts->>Fonts: parse the files left after the walk
    Helpers-->>Fonts: faces with the position of their file
    Device-->>Main: Hardware on join
    Main->>Main: Graphics from the Hardware, Gpu new with the surface of the window
    Fonts-->>Main: Library on join
    Main->>Main: Scene new, View open takes the early session, first frame
    Main->>Coverage: Library index after the first frame
    Coverage->>Coverage: character maps of every font file
    Coverage-->>Main: Coverage in the OnceLock of the Database
```

The `dartel-gpu` thread asks for the adapter without a surface, because the
window does not exist yet. `View::new` joins it before the scan, builds the
`Graphics` of the first window from the `Hardware` it returned, and passes
it to `Gpu::new`, which creates the surface on its instance and keeps it only
when the adapter supports that surface. Otherwise, and when the thread failed
or panicked, `Gpu::new` opens the instance, the adapter, and the device again
on the UI thread with the surface, as every window did before.
`App` keeps the handle of the font thread in its `app::Fonts` until the first
window joins it, and then keeps the `Library` that the join returned. A later
window takes a clone of that `Library`, which shares the list of faces, so it
scans nothing. When the scan thread panicked, the next window starts the
thread again. A settings load that changes `font.family`, `font.fallback`,
`font.ligatures`, or `font.features` builds the new `Scene` in `View::apply`
from the `Library` of the old one, so it scans nothing either. Any other change keeps the `Scene`,
and a new font size, padding, or cell adjustment goes through
`Scene::rescale`.

A `dartel-coverage` thread starts once per process, right after the first
frame of the first window. `app::Fonts` keeps a second clone of the `Library`
in `unindexed` when the join returns it, and the first `RedrawRequested` takes
that clone and moves it into the thread. The thread calls `Library::index`,
which maps every font file, reads its character map, and puts the finished
`Coverage` into a `OnceLock` of the shared `Database`, and then ends. `Survey`
collects the faces in pages of 4,096 characters, because glibc raises the size
at which it gives memory back to twice the largest block that was freed, and
one table of all characters raised it to 17 MiB, above the scrollback of a tab. Every
window reads the table through its own clone of the `Library`, so a character
that no loaded face has costs a frame one lookup instead of a map of every
font file. Until the table is there, and when the thread failed or panicked,
the UI thread checks the font files one by one as it needs them, which finds
the same faces, so nothing waits for the thread and nothing is drawn twice.

One `dartel-reload` thread per process blocks in accept on the reload socket,
`reload-PID.sock` in the directory of the state file, which `App::new` opens
and `App::finish` closes. Only the user can read and write the socket and the
directory. `dartel config load` connects to it after it keeps the state file
and sends nothing, so the connection is the whole message. Another Dartel
connects the same way after a load from its prompt or a change in its
settings window, from a short-lived `dartel-notify` thread that `App::adopt`
or `View::transfer` starts, so the UI thread never waits on a connect, and
the thread ends when it has tried every other socket once. The thread closes
the connection without reading from it and sends `Signal::Reload`, and the
UI thread decodes the state file and applies it only when it differs from
the `Config` in use. The thread does nothing between connections, and a
failure to open the socket leaves the process without it.

```mermaid
sequenceDiagram
    participant CLI as dartel config load or dartel-notify
    participant State as State file
    participant Reload as dartel-reload thread
    participant UI as UI thread

    CLI->>State: keep the parsed Config
    CLI->>Reload: connect to reload-PID.sock, no data
    Reload->>Reload: close the connection
    Reload->>UI: Signal Reload
    UI->>State: dartel_config active
    UI->>UI: App apply when the Config differs
```

`run` calls `crash::install` before it starts the shell of the first tab, the
`dartel-gpu` thread, and the font scan, so the panic hook
covers every thread above. A panic appends a report to `crash.log` next to the
state file, with the version, the platform, the Unix time, the thread name,
the panic message and location, and a backtrace, and then the previous hook
prints the message to standard error. The hook runs before `Shared::panicked`
catches a panic of a `dartel-read` thread, so the report is written when
`View::end` shows its path in the tab, and the window keeps running.
