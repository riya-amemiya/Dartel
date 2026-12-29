# Remote mode

The remote mode lets a guest open a tab on a shell that runs on another
machine, the host, with no relay server between them. `dartel-remote` holds
its foundation: the frames that the two sides exchange in `frame`, the three
key files in `keys`, the encrypted connection between the two sides in
`transport`, the steps of the guest in `client`, the `dartel key` subcommand
in `identity`, the sessions of the host in `server`, the `dartel serve`
subcommand in `serve`, and the files of its start at login in `autostart`.
The `dartel connect` tab on the guest is described under [Guest](#guest), the
server library under [Server](#server), and the process that runs it under
[dartel serve](#dartel-serve). The crate depends on
`dartel-pty`, `dartel-term`, and `dartel-vt` for the sessions of the host, on
`hc-internal` for `hc_internal::base64` and for `hc_internal::noise`, the BLAKE2s, ChaCha20-Poly1305,
X25519, and Noise XX handshake code of happy-cracking, which reads its random
numbers from `/dev/urandom`, and on `rustix` for the user id that `launchctl`
takes, and nothing else outside the workspace. It does not depend on the window or the GPU.

## Frames

`frame::write` writes one `Frame` to any `std::io::Write`, and `frame::read`
reads one from any `std::io::Read`, so the frames travel over a plain byte
stream in the tests and over the encrypted stream of `transport` between the
two machines. One frame is one kind byte, a little-endian `u32` length, and
that many bytes of body. `frame::write` calls `flush` once after the body, so
a writer that buffers, as the `Writer` of `transport` does, sends a frame as
soon as it is whole.

```mermaid
flowchart LR
    kind["kind, 1 byte"] --> length["length, u32 little-endian"] --> body["body, length bytes"]
```

The high bit of the kind tells the direction. The guest sends kinds below
`0x80` and the host sends kinds from `0x81`. `Alive`, `0x08`, is the one frame
that both sides send.

| Kind | Frame | Body |
| --- | --- | --- |
| `0x01` | `List` | empty |
| `0x02` | `Open` | `cols` and `rows`, `u16` each |
| `0x03` | `Attach` | `id` as `u64`, then `cols` and `rows` |
| `0x04` | `Input` | the typed bytes, the whole body |
| `0x05` | `Resize` | `cols` and `rows` |
| `0x06` | `Detach` | empty |
| `0x07` | `Kill` | `id` as `u64` |
| `0x08` | `Alive` | empty |
| `0x81` | `Sessions` | a `u32` count, then for each `Entry` its `id` as `u64`, its title as a `u32` length and UTF-8 bytes, and the attached and running flags as one byte each, `0` or `1` |
| `0x82` | `Attached` | `id` as `u64` |
| `0x83` | `Snapshot` | the bytes that rebuild the terminal state, the whole body |
| `0x84` | `Output` | the raw output of the PTY, the whole body |
| `0x85` | `Exit` | `status` as `i32` |
| `0x86` | `Error` | the message in UTF-8, the whole body |

Every integer is little-endian. A guest that opens or attaches gets
`Attached` and then one `Snapshot`, and `Output` follows until it detaches or
the shell exits.

```mermaid
sequenceDiagram
    participant Guest
    participant Host
    Guest->>Host: List
    Host-->>Guest: Sessions
    Guest->>Host: Open or Attach
    Host-->>Guest: Attached, then Snapshot
    Guest->>Host: Input and Resize
    Host-->>Guest: Output
    Note over Guest,Host: Alive in both directions while the connection is open
    alt the guest leaves
        Guest->>Host: Detach
    else the shell ends
        Host-->>Guest: Exit
    end
```

`frame::read` refuses a frame with a distinct `frame::Error` for each fault.
`Closed` is a stream that ends before the first byte of a frame, and
`Truncated` one that ends inside the header or the body. `Oversized` is a
length above `frame::LIMIT`, 16 MiB, the limit of a request on the control
socket, and it is refused before any byte of the body is read. The body is
read through `Read::take` into a vector that grows with the bytes that arrive,
so a hostile length never allocates more than the bytes that were sent.
`Kind` is a kind byte that names no frame, and the body is read first, so the
stream stays at a frame boundary. `Body` is a body shorter or longer than its
fields, a title whose length runs past the body, or a flag other than `0` or
`1`. `Text` is a title or a message that is not UTF-8. `frame::write` refuses
a body above the limit with `Oversized` before it writes anything.

## Key files

`PublicKey` and `SecretKey` each wrap 32 bytes, and their text form is base64
through `hc_internal::base64`. `PublicKey` prints that text through `Display`, and
both parse it through `FromStr`, which returns `keys::Reason::Base64` for text
that is not base64 and `keys::Reason::Length` with the decoded length for a
key of another size. The `Debug` form of `SecretKey` is `SecretKey(..)`, so its
bytes never reach a log or a panic message.

The three files sit in the directory of the state file, the parent of
`Locations::state`, as `control-PID.sock`, `reload-PID.sock`, `cell.txt`, and `crash.log`
do. Every function that touches them takes that directory as an argument, so
the tests run in a scratch directory.

| File | Side | Lines |
| --- | --- | --- |
| `identity.key` | both | the secret key, then the public key of this machine |
| `authorized-keys.txt` | host | one guest public key, then an optional comment after whitespace |
| `known-hosts.txt` | guest | the host as the user typed it with its port, a space, and the public key of the host |

In each file a blank line and a line that starts with `#` are skipped, and the
line number of an error counts every line. A file that cannot be parsed gives
`keys::Error::Line` with that number and the `Reason`, which is `Missing` for
a line without its key and `Extra` for text after it.

- `read_identity` returns `None` when the file is missing, and
  `write_identity` replaces it. `Identity::generate`, which sits in
  `transport` so that `keys` stays free of the Noise code, makes a new X25519
  key pair with `Keypair::generate` of `hc_internal::noise::noise`, so the
  file can be created on first use.
- `read_authorized` returns `Authorized`, empty for a missing file, and
  `Authorized::contains` checks a guest key. `authorize` appends a key with
  its comment, in which control characters become spaces, and refuses a key
  that is already in the file with `Duplicate`.
- `read_known` returns `Known`, and `Known::lookup` tells `Unknown` for a host
  that is not in the file, `Same` for the key in the file, and `Changed` with
  the key in the file for any other key. `remember` appends a host, refuses a
  host that is already in the file with `Remembered`, and refuses an empty
  host, one that starts with `#`, and one with a space or a control character
  with `Host`.

A write creates the directory with mode `0700` when it is missing, writes the
whole file to `NAME.PID.tmp` in the same directory with mode `0600`, syncs it,
and renames it over the old file, as `keep` in `dartel-config` writes the
state file. `authorize` and `remember` parse the old file first and keep its
lines as they are, so a refused key or host, or a damaged file, leaves the old
file in place and readable.

## dartel key

`identity::load` is the one place that reads or creates the identity. It
reads `identity.key` with `read_identity`, and when the file is missing it
makes a key pair with `Identity::generate` and stores it with
`write_identity`. It returns `identity::Load`, which is `Read` with the
`keys::Error`, `Generate` with the `transport::Error`, or `Write` with the
`io::Error`. `identity::show` and `client::identity` both call it and turn
`Load` into their own errors, so `dartel key` and `dartel connect` make the
identity the same way and keep their own messages.

`identity::show` takes the directory of the key files and a writer, and the
`dartel` binary passes the parent of `Locations::state` and standard output. It
gets the identity from `identity::load` and writes the public key through its
`Display` form and a newline, the text that a line of `authorized-keys.txt`
starts with, and flushes the writer, so nothing of the secret key reaches the
output. A damaged file is refused and left as it is, never replaced with a
new key pair, because the hosts that authorized the old public key would refuse
the new one.

```mermaid
flowchart TD
    read["read_identity"] -->|found| print["print the public key"]
    read -->|missing| generate["Identity::generate"] --> write["write_identity"] --> print
    read -->|damaged or unreadable| refuse["identity::Load::Read"]
```

`identity::Error` tells the failures apart. `Read` carries the path of
`identity.key` and the `keys::Error`, so a damaged file prints as the path, the
line, and the `Reason`. `Generate` carries the `transport::Error` of the
generation, `Write` the path and the `io::Error` of the write, which covers a
directory that cannot be created, and `Output` the `io::Error` of the writer.
The binary prints the error after `dartel:` and exits with status 1, and
`dartel key` with an argument other than `--help` prints the usage and exits
with status 2, as the other subcommands do. Two first runs at the same moment
each generate a key pair, and the rename of the later one wins, so the earlier
run prints a key that is no longer in the file.

## Transport

`transport` encrypts the connection between a guest and a host with the Noise
Protocol through the `Handshake` and `Transport` of `hc_internal::noise::noise`.
The parameters are `Noise_XX_25519_ChaChaPoly_BLAKE2s`, the only ones that
`Handshake` runs. The guest is the initiator and the host is the
responder. Both sides mix the prologue `dartel-remote 1`, in
`transport::PROLOGUE`, into the handshake, so a peer of another version of the
protocol fails the handshake instead of misreading the frames.

`connect` runs the handshake for the guest on a connected `TcpStream` with its
`Identity`, and returns a `Channel` with the static public key that the host
proved. It sends no application data, so the caller compares that key with
`known-hosts.txt` before it writes a frame. `accept` runs the handshake for the
host, learns the static public key of the guest from the third message, and
asks the `allowed` function of the caller about it. The host then sends one
encrypted verdict, accepted or refused, and `connect` reads it before it
returns.

```mermaid
sequenceDiagram
    participant Guest
    participant Host
    Guest->>Host: e
    Host-->>Guest: e, ee, s, es
    Guest->>Host: s, se
    Note over Host: allowed(guest key)
    Host-->>Guest: verdict, accepted or refused
    alt accepted
        Note over Guest,Host: Channel::split on each side
        Guest->>Host: Writer of the guest to Reader of the host
        Host-->>Guest: Writer of the host to Reader of the guest
    else refused
        Note over Host: closes the connection
    end
```

### Messages on the wire

Every message, of the handshake and of the transport, is a little-endian
`u16` length and that many bytes of a Noise message. A Noise message is at most
65535 bytes, `transport::MESSAGE`, including its 16-byte tag, so the length
always fits and a read never needs more than one buffer of that size.

| Message | Sender | Bytes after the length |
| --- | --- | --- |
| first of the handshake | guest | 32, the ephemeral key |
| second of the handshake | host | 96, the ephemeral key, the encrypted static key with its tag, and the tag of the empty payload |
| third of the handshake | guest | 64, the encrypted static key with its tag and the tag of the empty payload |
| verdict | host | 17, one encrypted byte, `1` for accepted and `0` for refused, and its tag |
| transport | both | 17 to 65535, up to 65519 bytes of the stream and the tag |

The handshake messages carry empty payloads, so each step has one size. A
length above that size is refused before any byte of the message is read, so
nothing is allocated from a length that the peer sends.

### Nonces and the split halves

After the handshake the channel holds the `Transport` of
`hc_internal::noise::noise` behind an `Arc`, which keeps no nonce of its own
and takes the nonce of each message as an argument, and the counters live in
the halves. The verdict is the message of nonce 0 from the host to the guest, so
the `Writer` of the host and the `Reader` of the guest start at 1, and the
other direction starts at 0. `Channel::split` returns a `Reader`, which
implements `std::io::Read`, and a `Writer`, which implements
`std::io::Write`, on two handles of the same socket, so one thread reads and
another writes, and `frame::read` and `frame::write` work on them unchanged.
Each half counts its own direction, so a nonce is never used twice, and a
counter that reaches `u64::MAX`, the value that Noise reserves, gives
`Exhausted` instead of wrapping.

The `Writer` buffers up to 65519 bytes, the payload of one message. A write
that fills the buffer sends it as one message, and `flush` sends the rest.
`frame::write` writes the header and the body and flushes once, so a frame of
up to 65514 bytes of body travels as one message, with 18 bytes of overhead,
one encryption, and one write to the socket, and a longer frame is split
across as many full messages as it needs. The cost is one copy of the frame
into the buffer of the `Writer`. `Writer::shutdown` flushes and then shuts down
the write side of the socket, and the peer still writes back.

The `Reader` decrypts one whole message at a time into its buffer and hands it
out across as many reads as the caller makes, so a short read leaves the rest
of the message for the next one. A stream that ends right before the length
of a message reads as `Ok(0)`, the end of the stream, and one that ends inside
the length or the message is `Truncated`.

### Deadline

`connect` and `accept` give the whole handshake and the verdict 10 seconds,
`transport::DEADLINE`, the timeout that the control socket gives a request.
Before each read and each write the read or write timeout of the socket is set
to the time left, so a peer that sends one byte at a time does not stretch the
deadline. On macOS, setting a timeout fails with `EINVAL` once the peer has
reset the connection, because the socket is then shut down in both
directions, so that failure counts as `Closed` like the reset itself. Both
timeouts are cleared before the `Channel` is returned.
`connect_within` and `accept_within` take the deadline as an argument, which
the tests use with a short one.

### Errors

`transport::Error` tells each fault apart.

| Error | Meaning |
| --- | --- |
| `Timeout` | the peer did not finish the handshake or the verdict within the deadline |
| `Closed` | the peer closed or reset the connection during the handshake or before the verdict |
| `Oversized` | a handshake message or the verdict is longer than its step, with the length |
| `Malformed` | a handshake message or the verdict is shorter than its step, or the verdict is neither `0` nor `1` |
| `Unverified` | a handshake message or the verdict fails to decrypt, so the peer speaks another version or the bytes were changed |
| `Refused` | the guest learns that the host does not authorize its key, and the error carries nothing else |
| `Unauthorized` | the host refused a guest, with the public key of that guest so it can be logged |
| `Truncated` | the stream ended inside a transport message |
| `Decrypt` | a transport message fails to decrypt |
| `Broken` | the channel failed before |
| `Exhausted` | a nonce counter reached `u64::MAX` |
| `Io` and `Noise` | any other failure of the socket, of `/dev/urandom`, or of the Noise code |

The `Reader` and the `Writer` return these errors inside a `std::io::Error` of
kind `InvalidData`, which `frame::read` and `frame::write` pass on as
`frame::Error::Io`. Any failure of a read or a write after the handshake,
`Decrypt` among them, marks the channel as broken for both halves, so every
later read or write gives `Broken` instead of going on with nonces that no
longer match the peer. No error message and no `Debug` form holds a secret
key or decrypted bytes: `Channel`, `Reader`, and `Writer` print only their
names.

## Guest

`dartel connect HOST[:PORT]` is a client of the control socket, like
`dartel open`. `parse` in `dartel-control` calls `split_host` of
`dartel-config`, which splits `HOST`, `HOST:PORT`,
`[ADDR]`, and `[ADDR]:PORT`, and reads text with more than one colon and no
brackets as an IPv6 address without a port. It refuses an empty host, one
that starts with `#`, one with whitespace, a control character, a bracket, or
a slash, and a port of 0 or one that is not a `u16`, which keeps the host to
the form that `keys::remember` accepts. The request goes on the wire as
`connect`, the host, the port or an empty field, and the id of
`DARTEL_SESSION` or an empty field, separated by NUL bytes, and the reply is
the id of the new tab, as for `open`. The GUI fills a missing port with
`Config::remote.port` of its own settings, so a load that changes the port
applies to the next connection without a restart of the subcommand.

`App::answer` takes `Call::Connect`, picks the window as `Call::Open` does,
and calls `View::connect`, which calls `Session::connect` and adds the tab
with the host and the port as its title until the shell on the host sets one.
`Session::connect` starts two threads and returns at once, so the UI thread
never waits for the network. `View::connect` keeps the `Target` in
`Pane::remote`. A split of that tab opens a shell of this machine.

`Remote::hosts` of the settings is the list of saved hosts, which `from_toml`
and the state file check with the same `split_host`. The command palette
lists them and opens one through `Remote::resolve` and `View::connect`, and
offers Save This Host… on a focused remote tab whose host and port
`Remote::knows` finds in no saved address. The save asks for a name in the
`Ask::Host` prompt, writes the list with `Config::with_hosts`, and hands the
`Config` to `App::adopt` through `Request::Adopt`, as the settings window
does. [Command palette](command-palette.md) describes the rows.

```mermaid
sequenceDiagram
    participant UI as UI thread
    participant Remote as dartel-remote thread
    participant Read as dartel-read thread
    participant Host as host

    UI->>Remote: Session::connect starts it
    Remote->>Remote: client::identity, generated and written when missing
    Remote->>Host: TCP connect and the Noise handshake within 10 seconds
    Remote->>Remote: client::verify against known-hosts.txt
    Remote->>Host: List
    Host-->>Remote: Sessions
    opt detached sessions
        Remote->>UI: the menu in the Term, Signal Wake
        Remote->>Host: Alive, every ALIVE while the menu waits
        UI->>Remote: the bytes of a key press
    end
    Remote->>Host: Open or Attach with the size of the window
    Host-->>Remote: Attached
    Remote->>Read: starts it with the Reader
    Host-->>Read: Snapshot, then Output, with Alive skipped
    Read->>UI: Signal Wake, then Signal Exit after Exit
    UI->>Remote: Input, Resize, Detach
    Remote->>Host: Input, Resize, Alive every ALIVE, Detach and shutdown
    Note over Read,Host: no frame within SILENCE fails the read
```

`client` holds every step that needs no window, as plain functions over
`Read` and `Write`, and `client_test.rs` runs them against a host built in
the test from `transport::accept` on loopback TCP.

- `Target` is the host and the port, and `Target::name` is the name of the
  host in `known-hosts.txt`: `host:port`, or `[addr]:port` for an address
  with a colon, so the same host typed with and without its port is one
  entry.
- `identity` reads or creates `identity.key` through `identity::load` and turns
  `Load::Read`, `Load::Generate`, and `Load::Write` into `Error::Identity`,
  `Error::Generate`, and `Error::Save`.
- `dial` runs `dial_within` with `transport::DEADLINE` and
  `transport::SILENCE`. It calls `identity` before the 10 seconds start, so
  a slow write of a new key file takes no time from the host. It then
  resolves the host, connects to each address in turn with the time that is
  left, and runs `transport::connect_within` with the rest of the
  10 seconds. `verify` then looks the key of the host up before any frame is
  written: `Unknown` is remembered, `Same` goes on, and `Changed` returns
  `Error::Changed` with both keys, which drops the channel unused. After the
  key check it sets the read timeout and the write timeout of the socket,
  through a clone taken before the handshake, to `transport::SILENCE`.
  `dial_within` takes the deadline and that duration as arguments, which the
  tests use with short ones.
- `sessions` sends `List` and keeps the entries whose `attached` is false,
  because a second guest on one session is out of scope. `start` sends
  `Open` or `Attach` with the size and returns the id of `Attached`. `next`
  reads one frame of a running session and returns the bytes of `Snapshot`
  and `Output` or the status of `Exit`. All three skip every `Alive` that
  the host sends and read on, so an `Alive` is never an event or an error.
  `alive` writes one `Alive`.
- A `Frame::Error` of the host becomes `Error::Host`, a frame that the step
  does not expect `Error::Unexpected`, a stream that ends between frames
  `Error::Closed`, and a read or a write that cannot finish within the
  silence `Error::Silent`, which says that the host stopped answering. No
  variant holds a secret key, and the `Display` of every variant is the text
  that the tab shows.
- `menu` writes the list of up to `CHOICES`, nine, detached sessions,
  numbered from 1, with control characters of a title replaced by spaces,
  and a last line `0` for a new shell. `choice` maps the key byte to
  `Choice::Attach` with the id on that line or to `Choice::Open`, and any
  other byte to nothing.

`Session` keeps the PTY of a local tab or the sender of a remote tab in the
enum `Link`, so `App` holds one `Session` type. Input of every kind reaches a
session through its `Sender<Vec<u8>>`, as for a local tab, and the
`dartel-write` thread of a remote tab wraps each buffer in `Out::Input` and
passes it to the `dartel-remote` thread. `Session::resize` sends
`Out::Resize` with the columns and lines of the window when the tab is
active or is shown after the window changed size, and `Session::close`
sends `Out::Detach`.

- The `dartel-remote` thread dials, lists, and chooses. While the menu is
  shown it takes `Out` from its channel: an input of one byte that `choice`
  maps chooses and clears the screen and the scrollback, while a longer
  input, such as the sequence of a function key with a digit in it, chooses
  nothing,
  `Out::Resize` keeps the size for `Open` or `Attach`, and `Out::Detach`
  ends the thread without a session. Before it sends `Open` or `Attach` it
  drains the channel, so a tab closed while it connected opens no shell on
  the host. After `Attached` it starts the `dartel-read` thread with the
  `Reader`, and writes each `Out`
  as a frame through the `Writer`: `Input` as it is, `Resize` only when the
  size changed, and `Detach` followed by `Writer::shutdown`, so the shell
  stays on the host.
- The `dartel-remote` thread owns the `Writer` from the end of `dial` on, so
  it alone writes `Alive`. While the menu is shown and while a session is
  attached it takes `Out` through `wait`, which waits on the channel with
  `recv_timeout` until the next `Alive` is due, writes `Alive` through
  `client::alive` when it is, and sets the next one `transport::ALIVE`
  later, whatever else it wrote in between. A failed `Alive` while the menu
  is shown ends the tab through `Shared::fail`. After `Attached` a failed
  write ends the thread, and the `dartel-read` thread reports the end of
  the connection.
- The `dartel-read` thread feeds the bytes of `next` to its `Parser` through
  `Shared::feed`, the same path as the reader of a PTY, so replies of the
  terminal go back as `Frame::Input` and OSC 52 jobs reach the clipboard
  thread. `Exit` ends the session through `Shared::finish` with
  `Exit::Code(status)`, under the rules of `shell.hold`. A host that sends
  no frame within `transport::SILENCE`, `Alive` included, because its
  machine sleeps or lost its network, fails the read with `Error::Silent`,
  and the tab ends as it does for a closed connection.
- A failure of any step, and a home directory that is unknown, is written
  into the `Term` by `report`, the inverse-video line of `Session::report`,
  and `Shared::fail` ends the session with `Exit::Code(1)`, so `shell.hold`
  decides whether the tab stays, as for a local shell that could not start.
- A remote session has no `Foreground`, so `Shared::running` rests on the
  marks of `OSC 133` alone.

## Server

`server` is the host side as a library, without a subcommand, so `dartel
serve` only binds the listener and calls it. `Server::new` takes a bound
`TcpListener`, the `Identity` of the host, and `server::Settings`, which holds
the path of `authorized-keys.txt`, the scrollback limit of each session, the
shell, the limit of connections that have not finished the handshake, and two
durations, `alive` and `silence`. `server::HANDSHAKES`, 16, `transport::ALIVE`,
5 seconds, and `transport::SILENCE`, 15 seconds, are their defaults. A shell of
`None` starts the login shell of the user through `login_shell` of
`dartel-pty`, and a path starts that program through `program`, both with
`Starter::spawn` of the `Starter` in the settings, which the
tests use with `/bin/sh`, and with `/bin/cat` in the test of `Kill`. `cat`
takes the default action of `SIGHUP` at any moment, while the interactive
`/bin/sh` of macOS, bash 3.2, catches it and saves its history and resets job
control inside the signal handler, so a `Kill` that arrives while that shell
is still starting can leave it running. `Server::run` accepts connections until it is
stopped and returns the error of the listener, if any. `Server::stopper`
returns a `Stopper`, which can be cloned and sent to another thread.
`Stopper::stop` sets a flag and connects once to the listener, through the
loopback address of the same family when the listener is bound to an
unspecified address, so the blocking `accept` returns and `run` sees the
flag.

```mermaid
sequenceDiagram
    participant Guest
    participant Accept as thread of Server run
    participant Conn as dartel-remote thread
    participant Alive as dartel-remote-alive thread
    participant Table as Table behind a Mutex
    participant Read as dartel-remote-read thread
    participant Write as dartel-remote-write thread
    participant Shell as Shell process

    Guest->>Accept: TCP connection
    Accept->>Conn: one thread per connection, under the handshake limit
    Conn->>Conn: transport accept, reads authorized-keys.txt
    Conn->>Alive: starts the keeper of the connection
    Alive-->>Guest: Alive, every alive
    Guest->>Conn: List, Open, Attach, Kill, Alive
    Conn->>Table: lock, find or insert a session
    Conn-->>Guest: Sessions, Attached and Snapshot, or Error
    Guest->>Conn: Input
    Conn->>Write: input bytes
    Write->>Shell: input bytes to the PTY
    Shell->>Read: output bytes from the PTY
    Read->>Read: lock the Term and run Parser advance
    Read-->>Guest: Output, while a guest is attached
    Read->>Write: replies of the Term, while no guest is attached
    Read->>Table: remove the session when the PTY closes
    Read-->>Guest: Exit
```

### Connections

The thread of `run` takes each connection from the listener and counts the
connections whose handshake has not finished. A connection over the limit is
dropped at once, before any thread starts for it, so peers that never finish
the handshake hold at most that many threads, each for at most the 10 seconds
of `transport::DEADLINE`. Under the limit, the connection gets an id and a
thread named `dartel-remote`, and a clone of its socket goes into a map of
open connections. The thread calls `transport::accept` with a check that reads
`authorized-keys.txt` again and parses it with `Authorized::parse`, so a key
that `dartel serve allow` adds later is accepted without a restart. A missing
or unreadable file, or one that does not parse, accepts no key. When the
handshake ends, accepted or not, the count drops by one.

The thread then splits the `Channel`, keeps the `Writer` behind a `Mutex` in a
`Link` with the id of the connection, and reads one frame after another. A
frame that does not read, because the guest left, the channel broke, or the
guest stayed silent, ends the loop. The thread then releases the session it
is attached to, if that session still names this connection as its guest,
and removes the socket from the map, so the session keeps running detached.

| Request | Answer |
| --- | --- |
| `List` | `Sessions` with every session in the order of its id, its title from the host `Term`, whether a guest is attached, and whether a command runs, which is the mark of a running command in the `Term` or a foreground job of the PTY, as in the window |
| `Open` | starts a shell in a PTY of the given size with a `Term` of the same size, adds it to the table with the next id, and attaches the guest as `Attach` does. A shell that does not start gives `Error` |
| `Attach` | `Attached` and `Snapshot`, or `Error` for an id that names no session and for a session that already has a guest |
| `Input` | writes the bytes to the PTY of the attached session, with no answer |
| `Resize` | resizes the `Term` and then the PTY of the attached session, with no answer |
| `Detach` | releases the attached session, with no answer |
| `Kill` | sends `SIGHUP` to the process group of the shell with no answer, or `Error` for an id that names no session. The attached guest of that session gets `Exit` when the shell ends |
| `Alive` | nothing, it only shows that the guest is there |
| a frame of the host other than `Alive` | `Error`, and the connection stays open |

`Open` and `Attach` release the session that the connection is attached to
first, so one connection is attached to at most one session, and one session
has at most one guest.

### Silent connections

A guest whose machine sleeps or loses its network never closes its TCP
connection, so the host finds it by its silence. `transport::ALIVE` and
`transport::SILENCE` are the durations that both sides use, the host through
the defaults of `Settings` and the guest through `client::dial` and the
`dartel-remote` thread of its tab, so a guest that keeps its own pace never
looks silent to the host. After the handshake the connection thread sets the
read timeout and the write timeout of its socket, through the clone in the map
of open connections, to `silence`, and starts a thread named
`dartel-remote-alive`, which writes `Alive` through the `Writer` of the `Link`
every `alive`, whether a guest is attached or not. The keeper takes only the
lock of the `Writer`, so the order of the locks stays the `Screen` first and
the `Writer` second. It waits on a channel whose sender the connection thread
holds, and ends when that thread ends.

Any frame from the guest, `Alive` among them, counts as a sign of life. A read
that gets no byte within `silence` fails, which ends the loop of the
connection thread as a closed connection does. The thread releases the
session, which keeps running detached, shuts the socket down, and ends. A
write that cannot finish within `silence`, from the reader thread of a session,
the keeper, or the connection thread, fails the same way. The reader thread of
a session then releases the guest and shuts its socket down, so it never stays
blocked on a dead guest, and its `Term` keeps parsing the output of the shell
for the next attach.

### Sessions

The table is a `BTreeMap` from the id to the session behind a `Mutex`, with
the next id, which starts at 1, and a flag that `run` sets when it stops.
`Open` holds the lock of the table while the shell starts, so the reader thread
of a shell that ends at once removes the session only after it is in the
table. Each session holds its `Pty` behind a `Mutex`, its `Foreground`, the
sender of the channel of its writer thread, and a `Screen` behind a `Mutex`,
which holds the `Term`, the `Link` of the attached guest, and a flag that the
shell ended. The `Term` ignores OSC 52 queries through
`Term::set_clipboard_read(false)`, and the reader thread drops every OSC 52
write with `take_clipboard`, so the host never touches a clipboard.

The reader thread, `dartel-remote-read`, reads the PTY into a buffer of 65514
bytes, the body of a frame that fills one transport message, and parses each
read with `Parser::advance` under the lock of the `Screen`, whether a guest is
attached or not. Then it takes the replies of the `Term`.

- With a guest, the thread locks the `Writer` of the guest before it unlocks
  the `Screen`, writes the read bytes as one `Output`, and drops the replies,
  because the `Term` of the guest answers the same queries and its answer
  arrives as `Input`. A write that fails releases the guest and shuts its
  socket down.
- Without a guest, it unlocks the `Screen` and sends the replies to the writer
  thread, so a program that queries the terminal while no guest is attached
  gets its answer.

The writer thread, `dartel-remote-write`, writes the input of the guest and the
replies to the PTY, so a full input queue of the PTY never stops the reader.

`Attach` locks the `Screen`, resizes the `Term` and the PTY to the size of the
guest, takes `Term::snapshot`, writes `Attached` and `Snapshot`, and registers
the guest, all under that lock. A read of the PTY is parsed either before the
snapshot, and then it is in the snapshot, or after the guest is registered,
and then it goes out as `Output` after the snapshot, so no byte is lost or sent
twice. The reader thread takes the `Writer` before it releases the `Screen`,
so an `Output` of a read before a detach goes out before the `Attached` of a
new attach on the same connection, never between the snapshot and the live
output. A snapshot longer than `frame::LIMIT` gives `Error` instead, before
`Attached` is written.

When the read of the PTY ends, the reader thread waits for the exit of the
shell with `Leader::wait`, removes the session from the table, marks the
`Screen` as ended and takes the guest under its lock, and sends that guest
`Exit` with the exit code, or 128 and the number of the signal that ended the
shell, or -1 when the status cannot be read. An `Attach` that found the session
in the table before it left sees the mark and gets `Error`. The thread then
reaps the shell with `Pty::wait`. A session whose shell ends while no guest is
attached leaves the table the same way.

### Stopping

When `run` sees the flag of the `Stopper`, it leaves the loop, marks the table
as closed and takes every session out of it, shuts down every socket in the
map of connections, which ends the thread of each connection, and sends
`SIGHUP` to every shell. The listener closes when `run` returns. An `Open`
that comes after the table is closed gets `Error`.

## dartel serve

`serve` turns the server library into the `dartel serve` subcommand, and
`main.rs` only reads the environment, the settings, and the locations and
calls in. `serve::parse` takes the words after `serve`: none is
`Action::Start`, `--foreground` `Action::Foreground`, `stop` `Action::Stop`,
`install` `Action::Install`, and `allow KEY [NAME]` `Action::Allow` with the
parsed `PublicKey`. A key that does not parse gives `Refusal::Key` with its
`Reason`, which the binary prints with status 1, and any other words give
`Refusal::Usage`, which prints the usage with status 2. `serve::settings` is
the one place that builds `server::Settings`, with `authorized-keys.txt` of the
directory, the scrollback of the settings, the login shell, the `Starter` that
it is given,
`server::HANDSHAKES`, and `transport::ALIVE` and `transport::SILENCE`.

Every file of the subcommand sits in the directory of the key files, the
parent of `Locations::state`.

```mermaid
flowchart TD
    start["dartel serve"] -->|status on serve.sock| check{"a host answers?"}
    check -->|yes| already["prints a host already listens on ADDRESS, status 0"]
    check -->|no| spawn["spawns dartel serve --foreground in its own process group"]
    spawn --> foreground["foreground: probe serve.sock, identity::load, bind remote.bind:remote.port, bind serve.sock"]
    foreground -->|first line on the stdout pipe| ready["the starter prints the line, status 0"]
    foreground -->|exits without a line| failed["the starter prints the first line of its stderr pipe, status 1"]
    foreground --> run["Server::run on the main thread, dartel-serve thread on serve.sock"]
    stop["dartel serve stop"] -->|stop on serve.sock| run
    run -->|Stopper::stop, run returns| gone["removes serve.sock, answers stopped, exits"]
```

### The control socket

The foreground host listens on the Unix socket `serve.sock`. It creates the
directory with mode `0700` when it is missing and sets that mode on it, binds
the socket, and sets the socket to mode `0600`, as the reload socket does, so
only the owner reaches it. A request is one line, `status` or `stop`, and the
answer is one line. `status` gets the address that the host listens on, such
as `0.0.0.0:7422`. `stop` hands the connection to the main thread and calls
`Stopper::stop`. When `Server::run` returns, which ends every connection and
sends `SIGHUP` to every shell, the main thread removes `serve.sock`, answers
`stopped`, and the process exits. Any other line closes the connection without
an answer. A thread named `dartel-serve` takes the connections, so a request
never waits for the server.

`serve::running` and `serve::stop` connect to the socket first. A connection
that succeeds means a host runs. A missing file means none runs. A file that is
not a socket is refused with `Error::NotSocket` and left in place, because
Dartel did not make it. A socket that refuses the connection belongs to a host
that ended without removing it, after a `SIGKILL` or a reboot, and is removed
as stale, the way `reload::notify` removes a reload socket that refuses.

### The foreground host

`serve::foreground` calls `prepare`, which answers `Start::Running` with the
address of a running host, or loads the identity with `identity::load`, binds
the `TcpListener` on `remote.bind` and `remote.port`, builds the `Server` and
its `Stopper`, and binds `serve.sock`, in that order, so a damaged identity or
a port in use leaves no socket behind. `foreground` then prints
`the host listens on ADDRESS`, or `a host already listens on ADDRESS` for a
running host with status 0, so a second foreground host, a start at login
while a host runs, and two starts at the same moment all end quietly. A line
that cannot be written removes the socket before the error returns.

### The start in the background

`serve::start` checks the socket, and a running host prints
`a host already listens on ADDRESS` without a spawn. Otherwise it spawns the
command that `main.rs` builds, the running executable with
`serve --foreground`, with standard input on the null device, standard output
and standard error on pipes, and `CommandExt::process_group(0)`, so the host
leads a process group of its own. A thread reads the first line of the
standard output, and the start waits for it for 10 seconds, `serve::START`.
The foreground host prints that line only after both sockets are bound, so the
start returns once the host really listens, and prints the line. A host that
exits without a line, such as for a port in use, gives `Error::Failed` with the
first line of its standard error, with its `dartel: ` prefix removed, and a
host that stays silent past the deadline is killed and reaped and gives
`Error::Timeout`. `start_within` takes the deadline as an argument for the
tests. The starter then exits and drops the read ends of both pipes. The host
writes nothing more to standard output, and the standard library ignores
`SIGPIPE`, so a later write to standard error fails without a signal, and the
binary writes its last error with `writeln!` instead of `eprintln!`, which
would panic.

A closed terminal does not end the host. When the terminal or the window
closes, the kernel sends `SIGHUP` to the controlling process of the session
and to the foreground process group of the terminal, and the window sends it
to the process group of its shell. The host keeps the session of the shell
that started it but leads a background process group of its own that the shell
does not know as a job, so neither signal reaches it. A process group that
loses its parent gets `SIGHUP` only when a member is stopped, and the host is
never stopped. A check on Linux started `dartel serve` inside a pseudo terminal
of `script`, killed `script`, and saw the shell in the terminal end with
`SIGHUP` while the host kept listening. `setsid` would leave the session as
well, but a process group leader cannot call it, and calling it in the child
before `exec` needs `pre_exec`, which is `unsafe`.

### The window

The command palette and the Shell menu of macOS have Start Remote Host and
Stop Remote Host, the actions `start-host` and `stop-host`, without a default
shortcut. Each sets `Request::Host` with a `hosting::Job`, and `App::host`
starts a thread named `dartel-host`, so the event loop never waits for the
host. The start runs the executable of the window as `dartel serve` with
`Command::output` and waits for it to exit, and the stop calls `serve::stop`
with the directory of the state file. The starter, not the window, is the
parent of the host, so the host is reparented when the starter exits and the
window neither holds the child nor leaves a zombie after the host stops. The
host leads its own process group as with `dartel serve` in a terminal, so it
outlives the window.

```mermaid
sequenceDiagram
    participant UI as UI thread
    participant Host as dartel-host thread
    participant Starter as dartel serve
    UI->>Host: hosting::spawn with the Job
    alt start
        Host->>Starter: Command::output
        Starter-->>Host: the line or the error on standard error
    else stop
        Host->>Host: serve::stop on serve.sock
    end
    Host->>UI: Call::Hosted with the WindowId and the Outcome, Signal::Control
    UI->>UI: App::answer, View::notify
```

`hosting::read` turns the line into an `Outcome` by the text that
`serve::listening`, `serve::already`, `serve::STOPPED`, and `serve::IDLE`
give, and any other line or error becomes `Outcome::Failed` with the first
line of standard error without its `dartel: ` prefix. The thread sends
`Call::Hosted` on the channel of the control socket calls and
`Signal::Control`, which keeps `Signal` `Copy`, and `App::answer` shows
`hosting::text` as the notice of the window that asked, or of the window
used last when that one closed. The address, a running host, a stopped host,
and no host read in the language of the settings from `Words`, and a failure
stays in English after `the host could not be started: ` or
`the host could not be stopped: `.

### allow and install

`serve::allow` calls `keys::authorize` with the name as the comment and prints
`NAME may connect from now on`, or `the key may connect from now on` without a
name, never the key. The server reads `authorized-keys.txt` again for every
connection, so the running host needs no signal.

`autostart` holds the start at login as pure functions. `plist` is the text
of the LaunchAgent `com.tokidux.dartel.serve` that runs the executable with
`serve --foreground` at load, with `&`, `<`, `>`, `"`, and `'` of the path
escaped as `&amp;`, `&lt;`, `&gt;`, `&quot;`, and `&#39;`, and
`agent` its path under `~/Library/LaunchAgents`. `unit` is the text of the
systemd user unit `dartel-serve.service`, whose `ExecStart` quotes the path and
escapes `\`, `"`, `%`, and `$` for systemd, and `user_unit` its path under
`$XDG_CONFIG_HOME/systemd/user`, or `~/.config/systemd/user` when the variable
is unset, empty, or relative. Both take the home directory and the value of
the variable as arguments. `launchctl` returns `launchctl bootout gui/UID FILE`,
whose failure is ignored because no agent may be loaded yet, and
`launchctl bootstrap gui/UID FILE`, and `systemctl` returns
`systemctl --user daemon-reload` and
`systemctl --user enable --now dartel-serve.service`. `plan` picks the macOS or
the Linux variant with `cfg`. `install` writes the file, creating its
directories, runs each step through the runner it takes, which `main.rs` backs
with `std::process::Command`, stops at the first required step that fails,
and prints `the host starts at login from FILE`.

```mermaid
flowchart LR
    install["dartel serve install"] --> plan["autostart::plan"]
    plan -->|macOS| plist["~/Library/LaunchAgents/com.tokidux.dartel.serve.plist"] --> launchctl["launchctl bootout, then bootstrap gui/UID"]
    plan -->|Linux| unit["systemd/user/dartel-serve.service"] --> systemctl["systemctl --user daemon-reload, then enable --now"]
    launchctl --> login["dartel serve --foreground at every login"]
    systemctl --> login
```
