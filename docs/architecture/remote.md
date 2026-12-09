# Remote mode

The remote mode lets a guest open a tab on a shell that runs on another
machine, the host, with no relay server between them. `dartel-remote` holds
its foundation: the frames that the two sides exchange in `frame` and the
three key files in `keys`. The encrypted transport, the `dartel serve`
process on the host, and the `dartel connect` tab on the guest arrive in later
changes, and the transport adds the cryptography and the generation of a key
pair. Until then the crate has no dependency outside the workspace and depends
only on `dartel-base64`.

## Frames

`frame::write` writes one `Frame` to any `std::io::Write`, and `frame::read`
reads one from any `std::io::Read`, so the frames can travel over a plain byte
stream now and over the encrypted stream later. One frame is one kind byte, a
little-endian `u32` length, and that many bytes of body.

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
  `write_identity` replaces it. This change writes an identity it is given,
  and the change that brings the cryptography generates one.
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
