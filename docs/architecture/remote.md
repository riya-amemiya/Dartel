# Remote mode

The remote mode lets a guest open a tab on a shell that runs on another
machine, the host, with no relay server between them. `dartel-remote` holds
its foundation: the frames that the two sides exchange in `frame`, the three
key files in `keys`, the encrypted connection between the two sides in
`transport`, the steps of the guest in `client`, and the `dartel key`
subcommand in `identity`. The `dartel connect` tab on the guest is described
under [Guest](#guest), and the `dartel serve` process on the host arrives in a
later change. The crate depends on
`dartel-base64` and on `snow` 0.10.3, a Noise Protocol implementation built
with BLAKE2s, ChaCha20-Poly1305, Curve25519, and the random numbers of the
operating system, and nothing else outside the workspace.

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
`0x80` and the host sends kinds from `0x81`.

| Kind | Frame | Body |
| --- | --- | --- |
| `0x01` | `List` | empty |
| `0x02` | `Open` | `cols` and `rows`, `u16` each |
| `0x03` | `Attach` | `id` as `u64`, then `cols` and `rows` |
| `0x04` | `Input` | the typed bytes, the whole body |
| `0x05` | `Resize` | `cols` and `rows` |
| `0x06` | `Detach` | empty |
| `0x07` | `Kill` | `id` as `u64` |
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
through `dartel-base64`. `PublicKey` prints that text through `Display`, and
both parse it through `FromStr`, which returns `keys::Reason::Base64` for text
that is not base64 and `keys::Reason::Length` with the decoded length for a
key of another size. The `Debug` form of `SecretKey` is `SecretKey(..)`, so its
bytes never reach a log or a panic message.

The three files sit in the directory of the state file, the parent of
`Locations::state`, as `control-PID.sock`, `reload-PID.sock`, and `crash.log`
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
  `transport` so that `keys` stays free of `snow`, makes a new key pair with
  `Builder::generate_keypair` of `snow` for the Noise parameters of the
  transport, so the file can be created on first use.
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
Protocol through `snow`. The parameters are `Noise_XX_25519_ChaChaPoly_BLAKE2s`,
in `transport::PATTERN`. The guest is the initiator and the host is the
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

After the handshake the channel holds the `StatelessTransportState` of `snow`
behind an `Arc`, which keeps no nonce of its own, and the counters live in the
halves. The verdict is the message of nonce 0 from the host to the guest, so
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
deadline. Both timeouts are cleared before the `Channel` is returned.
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
| `Io` and `Noise` | any other failure of the socket or of `snow` |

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
`dartel open`. `parse` in `dartel-control` splits `HOST`, `HOST:PORT`,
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
never waits for the network.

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
        UI->>Remote: the bytes of a key press
    end
    Remote->>Host: Open or Attach with the size of the window
    Host-->>Remote: Attached
    Remote->>Read: starts it with the Reader
    Host-->>Read: Snapshot, then Output
    Read->>UI: Signal Wake, then Signal Exit after Exit
    UI->>Remote: Input, Resize, Detach
    Remote->>Host: Input, Resize, Detach and shutdown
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
- `dial` runs `dial_within` with `transport::DEADLINE`. It resolves the host,
  connects to each address in turn with the time that is left, and runs
  `transport::connect_within` with the rest of the 10 seconds. `verify` then
  looks the key of the host up before any frame is written: `Unknown` is
  remembered, `Same` goes on, and `Changed` returns `Error::Changed` with
  both keys, which drops the channel unused.
- `sessions` sends `List` and keeps the entries whose `attached` is false,
  because a second guest on one session is out of scope. `start` sends
  `Open` or `Attach` with the size and returns the id of `Attached`. `next`
  reads one frame of a running session and returns the bytes of `Snapshot`
  and `Output` or the status of `Exit`.
- A `Frame::Error` of the host becomes `Error::Host`, a frame that the step
  does not expect `Error::Unexpected`, and a stream that ends between frames
  `Error::Closed`. No variant holds a secret key, and the `Display` of every
  variant is the text that the tab shows.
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
`Out::Resize` with the columns and lines of the window, and `Session::close`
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
- The `dartel-read` thread feeds the bytes of `next` to its `Parser` through
  `Shared::feed`, the same path as the reader of a PTY, so replies of the
  terminal go back as `Frame::Input` and OSC 52 jobs reach the clipboard
  thread. `Exit` ends the session through `Shared::finish` with
  `Exit::Code(status)`, under the rules of `shell.hold`.
- A failure of any step, and a home directory that is unknown, is written
  into the `Term` by `report`, the inverse-video line of `Session::report`,
  and `Shared::fail` ends the session with `Exit::Code(1)`, so `shell.hold`
  decides whether the tab stays, as for a local shell that could not start.
- A remote session has no `Foreground`, so `Shared::running` rests on the
  marks of `OSC 133` alone.
