# Terminal multiplexer

`dartel mux` keeps shells in sessions of a server process and shows a session
in any terminal. `dartel-mux` holds all of it: the messages between a terminal
and the server in `wire`, the tree of panes in `layout`, the prefix key and
scroll mode in `keys`, the mouse reports in `mouse`, a shell with its terminal
state in `pane`, the frame and its painter in `screen`, the server in
`server`, the side of the terminal in `client`, the options of `open`, `read`,
`send`, and `wait` in `control`, the help texts in `help`, and the other
arguments, the start of the server, and the subcommand in `lib`. The crate depends on `dartel-pty` for the shells, on `dartel-term` and
`dartel-vt` for their terminal state, on `dartel-tty` for the terminal that
shows a session, on `dartel-width` for the status line, on `hc-internal` for the
Base64 of OSC 52 and the option reader, and on `rustix` for `setsid`, and nothing else. It does not depend on
the window or the GPU, and no Dartel window takes part.

The crate also builds the `dartel-mux` command from `main.rs`, which
`cargo install dartel-mux` installs from crates.io on a machine without
Dartel. It calls the same `run` as the `mux` subcommand of the `dartel`
crate with three differences. `directory` resolves the directory of the
socket from `HOME` and `XDG_STATE_HOME` by the rule of `Locations::resolve`
of `dartel-config`, because the command does not depend on `dartel-config`.
For the same reason it reads no state file and gives every pane the
`SCROLLBACK` of 10000 lines, the default of the `scrollback` setting. It
starts the server as `dartel-mux server`, and passes no executable in
`Place`, so `DARTEL_BIN` is unset in its shells. Its `main` has the helper
mode of [the start of a shell](shell-start.md) as well. `alone` rewrites the help,
the usage, and the errors for the name `dartel-mux`. Both commands listen
on and connect to the same `mux.sock`, so either shows the sessions of the
other.

## Processes and the socket

The first `dartel mux new` finds no socket and starts `dartel mux server` with
standard input on `/dev/null` and standard output and standard error on pipes.
The server calls `setsid`, so it leaves the session and the process group of
the terminal, binds `mux.sock` in the directory of the state file with mode
`0600` in a directory of mode `0700`, and writes `ready` on standard output.
The command waits up to 10 seconds for that line, connects, and shows the
session. A command that finds the socket connects to it, and a socket that
refuses the connection is removed, as `dartel serve` does with `serve.sock`.
`dartel mux open` starts the server in the same way. When two commands start a
server at once, the server that binds the socket second sees the first one
listening, writes `ready`, and exits, so both commands reach the same server.

```mermaid
sequenceDiagram
    participant C as dartel mux new
    participant S as dartel mux server
    participant P as shell in a pane
    C->>S: start with stdout on a pipe
    S->>S: setsid, bind mux.sock
    S-->>C: ready
    C->>S: New with the size, the name, and the directory
    S->>P: spawn in a pseudo terminal
    loop until detach or the end of the session
        C->>S: Input and Resize
        S->>P: typed bytes
        P-->>S: output
        S-->>C: Output with the changed cells
    end
    S-->>C: End with the reason
```

## Messages

One message is one kind byte, a big-endian `u32` length, and that many bytes
of payload, which `wire::read` refuses above 1 MiB. Every connection starts
with one of the first four messages or with `Open`, `Read`, `Send`, or `Wait`.
The server answers each of them with `End`, except a `New` or an `Attach` that
it accepts, which `Output` follows, a `Read` that it accepts, whose text comes
in `Output` messages before the `End`, and a `Wait` whose timeout passes,
which `Expired` answers.

| Kind | Message | Payload |
| --- | --- | --- |
| `1` | `New` | `cols` and `rows` as `u16`, the name as a `u16` length and UTF-8 bytes, then the start directory |
| `2` | `Attach` | `cols`, `rows`, then the name, empty for the session used last |
| `3` | `List` | empty |
| `4` | `Kill` | the name |
| `5` | `Input` | the bytes the terminal read |
| `6` | `Resize` | `cols` and `rows` |
| `7` | `Output` | bytes for the terminal |
| `8` | `End` | the reason, `0` detached, `1` exited, `2` refused, or `3` answered, then a text |
| `9` | `Open` | `cols`, `rows`, the name and the start directory, each as a `u32` length and its bytes, then the bytes to type |
| `10` | `Read` | `0` for the screen, `1` for the last lines, or `2` for the output of the last command, the number of lines as `u32`, then the name |
| `11` | `Send` | the name as a `u32` length and its bytes, then the bytes to type |
| `12` | `Wait` | `1` with a timeout or `0` without, the timeout in milliseconds as `u64`, then the name |
| `13` | `Expired` | empty |

## Threads of the server

The state lives on the thread that runs `Server::run`, which reads one channel
of events, so no lock guards it. Every other thread only reads or writes one
stream and sends events.

```mermaid
flowchart LR
    accept["dartel-mux-accept"] -->|"spawns"| client["dartel-mux-client, one per connection"]
    client -->|"Hello, Input, Resize, Gone"| events(("events"))
    reader["dartel-mux-pane, one per pane"] -->|"Output, Exited"| events
    events --> state["Server::run, the state"]
    state -->|"typed bytes"| input["dartel-mux-input, one per pane"]
    state -->|"Output messages"| send["dartel-mux-send, one per terminal"]
    state -->|"End, the text of Read, Expired"| reply["dartel-mux-reply"]
```

- A connection thread reads the first message with a 10 second timeout and
  hands it over with a clone of the stream, then turns `Input` and `Resize`
  into events until the stream ends.
- A pane thread reads the pseudo terminal in 64 KiB reads, waits for the
  shell, and sends `Exited`. A writer thread of the pane writes what the state
  sends it, so a shell that reads slowly never blocks the state.
- A send thread writes the messages of one terminal from a channel of 16. When
  the channel is full, the state drops the frame and the painter of that
  terminal forgets what it showed, so the next frame redraws everything.
- The state takes up to 256 events after the first one it waits for, then
  draws the terminals whose session changed, at most once every 8
  milliseconds.

- A `Wait` becomes a `Waiter` of the state with its pane, stream, and
  deadline, and while there is one, the state checks each of them every 100
  milliseconds. The end of the shell, a `Kill`, and the end of the connection
  remove it.

The server ends when the last session ends, or 10 seconds after it started
when no session came. It then stops the accept thread, removes the socket, and
waits for the send and reply threads.

## Sessions, windows, and panes

A session holds windows, the index of the window shown, the terminal that
shows it, and its size. A window holds a `Layout`, a binary tree whose leaves
are pane ids and whose inner nodes split their area side by side or top and
bottom, and the id of the active pane. Each split keeps a `Share`, the part of
the space without the border that its first half takes, as a fraction that
starts at one half. `Layout::arrange` takes the area and the `Limits`, which
are the width of a border and the least size of a pane, and returns an
`Arrangement` with the area of each pane and the border of each split, here
one column or one line. The first half gets its share of the space rounded
down, kept between the least sizes that the panes of both halves need. The
last line of the session is the status line, so the panes share the lines
above it.

`Layout::shift` moves one border, named by its index in
`Arrangement::borders`, to a column or a line. It sets the `Share` of that
split to the new size over the space it was measured in, so the border keeps
its proportion when the terminal changes size, and recomputes the shares of
the splits inside both halves along the same axis, so their borders stay where
they were unless a pane at its least size pushes them.
`Layout::nudge` moves the border that a key moves by a number of cells, the one
after the pane or else the one before it, which `Arrangement::edge` finds, and
`pane_at` and `border_at` find what is under the mouse. The window of Dartel
also calls `Layout::equalize` and `Layout::swap`, as [Panes](panes.md)
explains. A moved border sets `moved` of the session, and `draw` gives the
panes their new sizes just before it composes the frame, so a drag resizes a
shell at most once in 8 milliseconds.

A pane is a `Pane`: the pseudo terminal of `dartel-pty`, a `Term` and a
`Parser` of its own, the program name for the status line, and the sender of
its writer thread. The output of a pane always goes through its `Term`, also
while no terminal shows the session, so an attach shows the current screen.
The replies that the `Term` produces, such as the answer to a cursor position
query, go back to the shell. The `Term` of a pane refuses mode 2027 through
`Term::set_grapheme_clusters(false)`, because the outer terminal measures each
character that the painter writes by its own rules, so a program in a pane
learns from DECRQM that the mode is unknown. A pane that is closed with Ctrl+B and `x` is hung
up and leaves the layout when its shell exits, and `Layout::remove` gives its
area to its sibling. A shell gets `DARTEL_MUX` with the path of the socket and
no `DARTEL_SESSION`.

## Keys

`Keys` turns the bytes of one `Input` into commands. Outside a bracketed paste
it looks for Ctrl+B as `0x02` or as the kitty sequence of code 98 with Ctrl,
and passes the bytes around it to the active pane as they are. After the
prefix it reads one key, as a UTF-8 character, an arrow in the CSI or SS3
form, Page Up or Page Down, or a kitty key, whose shifted character it finds
from the text, the shifted code, or the US layout, and skips releases and
modifier keys. `[` enters scroll mode, which moves the display offset of the
active `Term` until `q` or Escape. An arrow with Ctrl or Alt moves a border by
1 or 5 cells and lets the next arrow with Ctrl or Alt do the same without the
prefix for `REPEAT`, 500 milliseconds.

## Mouse

The painter turns on button and drag reports with modes 1002 and 1006 in the
outer terminal, and every motion with mode 1003 only while a pane of the shown
window asked for it. Outside a bracketed paste `Keys` reads each SGR report
into a `Mouse` in every mode, keeps a report that a read cut in two until the
next `Input`, and passes no report on as keys.

```mermaid
flowchart TD
    report["Mouse"] --> act{"Mouse::act"}
    act -->|"press on a pane"| select["select the pane and hold it"]
    act -->|"left press on a border"| hold["hold the border"]
    act -->|"drag with a border held"| shift["Layout::shift"]
    act -->|"drag or release with a pane held"| wanted
    act -->|"wheel or motion"| under["the pane under the pointer"]
    select --> wanted{"does the program want it?"}
    under --> wanted
    wanted -->|"yes"| send["Mouse::report to the pane"]
    wanted -->|"no, wheel, normal screen"| scroll["scroll the history"]
    wanted -->|"no, wheel, alternate screen"| arrows["arrow keys"]
```

- A press sets the `Grip` of the client to the pane or the border under it,
  and a release or a command key clears it, so a drag that leaves a pane still
  goes to the program that got its press.
- `Mouse::report` counts positions from the corner of the pane, keeps them
  inside it, and writes the SGR form or, for a program without mode 1006, the
  older three bytes, which hold positions up to 223.
- The wheel scrolls the display offset of the `Term` by one line for each
  report, since a terminal sends one for each line. While the active pane is
  in scroll mode the wheel over it scrolls too, and other reports over it are
  dropped. Bytes sent to a pane other than a focus report, and the end of the
  connection, return the display to the last line.

## Commands without a terminal

`Open` starts a session as `New` does, with 80 columns and 24 lines, and
answers with its name instead of showing it. `Read`, `Send`, and `Wait` go to
the active pane of the shown window of the session. `Pane::text` takes the
text from the `Term`, and `Pane::enter` types bytes and keeps in `Typed` the
time and the number of commands that had ended by then, which
`Term::finished` counts. Keys typed in a terminal that shows the session
leave `Typed` as it is.

`Pane::rests` tells for a `Waiter` whether the command ended:

```mermaid
flowchart TD
    look["every 100 ms"] --> marked{"did the shell ever send OSC 133?"}
    marked -->|"yes"| settled{"did a command end after the typed bytes?"}
    settled -->|"no"| wait["keep waiting"]
    settled -->|"yes, and none runs"| done["answer with Term::last_status"]
    marked -->|"no"| busy{"is another process group in the foreground?"}
    busy -->|"yes"| wait
    busy -->|"no"| editing{"does the shell edit its command line?"}
    editing -->|"yes, but it reads none now"| wait
    editing -->|"yes, and it reads one"| answered["done after 0.3 s, or 1 s when it printed nothing since"]
    editing -->|"no"| quiet["done after 1 s without output"]
```

- `Pty::noncanonical` reads the terminal attributes of the pseudo terminal
  from its master. bash, fish, and zsh turn `ICANON` off while they read a
  command line and on again before they run it, so a loop of the shell itself,
  which stays in the process group of the shell, still counts as a command. A
  shell with another name counts as one that edits its command line once it was
  seen with `ICANON` off.
- The short times cover the moment between the typed bytes and the shell that
  reads them, in which nothing runs yet. A wait without typed bytes before it
  ends at the first check that sees no command.
- When a shell exits, the pane thread hands its `Exit` over with `Exited`, and
  the waiters of the pane get the code, or 128 plus the signal.

## Painting

`compose` builds a `Frame` for the terminal of a session: the borders, the
visible rows of every pane of the shown window copied into their areas with
the styles of their `Term`, the status line, the cursor of the active pane,
and the modes and kitty keyboard flags that the outer terminal should have.
`Painter::draw` compares the frame with the frame it sent last and writes,
inside synchronized output, a cursor move and the changed run of each line
with full SGR sequences, an erase to the end of the line for a blank tail, the
modes that changed, the cursor shape, and the cursor. A new size or a painter
that forgot its frame clears the screen first. A wide character cut by the
right edge of a pane becomes a space, a run starts one column early when it
would start on the second half of a wide character, and the cursor moves
again after every character that is not ASCII, so a terminal that measures a
character differently cannot shift the rest of the line.

A frame numbers its OSC 8 links in a table of its own, `Links`, in the order
in which its cells use them, because each `Term` numbers its links by itself
and may give a number to another address later. Before the comparison the
painter turns the numbers of the frame it sent last into those of the new
frame by address, so a cell is sent again only when its address changed. Each
link that it writes carries an `id` made from the address, so the outer
terminal sees the parts of a link on several lines, or sent in several frames,
as one link. An address with a control character is left out.

## The terminal that shows a session

`client::attach` sends `New` or `Attach` and reads the first answer. An `End`
returns at once, before the terminal changes. Otherwise it puts the terminal
into raw mode, switches to the alternate screen with autowrap off, and pushes
kitty keyboard flags of zero. A scoped thread reads the terminal with a tenth
of a second timeout, sends what it read as `Input` and a changed size as
`Resize`, and the calling thread writes every `Output` to the terminal until
`End`. On the way out it pops the keyboard flags, turns off the modes that a
pane may have turned on, restores the cursor, leaves the alternate screen,
and the raw mode guard restores the attributes of the terminal.
