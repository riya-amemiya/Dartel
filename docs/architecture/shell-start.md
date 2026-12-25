# The start of a shell

A shell needs a session of its own whose controlling terminal is its PTY.
Both are set in the new process before it runs the shell. `Pty::spawn` of
`dartel-pty` does so in a `pre_exec` closure, for which the standard library
copies the whole address space of the parent with `fork`. The time of a `fork`
grows with the memory of the parent, from about 0.5 ms for a process that has
just started to 30 ms and more for one that holds 1000 MiB, and a window draws
nothing in that time.

The first shell of a process starts with this `fork`. Every later one goes to a
small helper, which was started ahead, already leads a session with a PTY,
waits for the program to run, and becomes it. The standard library starts the
helper with `posix_spawn`, whose time does not grow with the memory, and the
shell does not wait for the start of the helper either.

```mermaid
sequenceDiagram
    participant C as Caller
    participant H as Helper, then the shell
    C->>H: posix_spawn with a socket as standard input and /dev/null as the rest
    C->>C: open a PTY while the helper loads
    C->>H: the PTY, through the socket with SCM_RIGHTS
    H->>H: setsid, TIOCSCTTY, standard input, output, and error to the PTY
    Note over C,H: the helper waits until a tab or a pane needs it
    C->>C: set the size of the PTY
    C->>H: the program, its arguments, variables, and directory
    alt the program starts
        H->>H: exec of the program in the same process
    else the program cannot start
        H-->>C: the error, in the PTY or through the socket
        H->>H: exit with 127 or 126
    end
```

## Which way a start takes

`Starter` holds the helper that waits, which its clones share. The window,
`dartel mux`, and `dartel serve` each have one `Starter`, and
`Starter::spawn` and `Starter::begin` take the first way of this table that
applies:

| Case | Way |
| --- | --- |
| A helper waits | The request goes to it |
| None waits, the `Starter` has started a program before, the system is Linux, and a `dartel-start` lies beside the executable | A `dartel-start` of its own, which gets the variables of the program, a PTY, and the request at once |
| Anything else, such as the first shell | `Pty::spawn` with its `fork` |

The first shell takes the `fork`, because the process holds little memory then
and a helper that starts at the same time would only take processor time from
it. The second of two tabs that open within 200 ms has no waiting helper, and
neither has a start whose helper has ended. The constant `COLD_HELPER` sends
such a start to the `fork` on macOS, where the loader takes about 2 ms to load
a helper. A static `dartel-start` on Linux takes no longer than the `fork` of a
small process, and the executable itself as the helper would, so only
`dartel-start` is used there.

`dartel record` starts one program and has no `Starter`. It calls `Pty::spawn`.

## The helper

The helper is `dartel-start`, a second executable of the `dartel` package that
lies beside `dartel`, in `Dartel.app/Contents/MacOS` and in the packages for
Linux. Its `main` only calls `dartel_pty::start`. The process keeps its pid
through the `exec`, so the child of the caller is the shell.

The Linux packages hold a `dartel-start` that is built for the
`x86_64-unknown-linux-musl` or `aarch64-unknown-linux-musl` target. It is a
static executable, so no loader runs before its `main`, and it becomes the
shell about 0.9 ms earlier than one that links glibc. A `cargo build` of the
workspace gives the glibc one, which does the same.

An executable without `dartel-start` beside it is its own helper in a hidden
mode. `dartel` and `dartel-mux` look at their arguments before anything else,
and when the only one is `dartel_pty::MODE`, `start-in-pty`, `main` ends with
the status of `dartel_pty::start`. `cargo install dartel-mux` installs no
`dartel-start`, and somebody may copy `dartel` alone into a directory of
`PATH`. The mode is in no help text, because nothing but `dartel-pty` calls
it.

`Starter::helper` takes `dartel-start` while that file exists and the other
helper otherwise. `Starter::current` looks beside the running executable, and
its other helper is the running executable with the mode. On Linux that path
is `/proc/self/exe`, which still names the running executable after an update
replaced its file. macOS has no such path, so there the path is the one of
`std::env::current_exe`, made absolute.

## The helper that waits

`Starter::prepare` starts a helper, gives it a new PTY, and keeps both, unless
a helper waits already. `Starter::prepare_next` does the same 200 ms later on a
short-lived `dartel-start` thread, so the start of the next helper takes no
time from the shell that starts right now. The window, `dartel mux`, and
`dartel serve` call `prepare_next` after each shell.

The PTY is opened after the start of the helper, because the opening takes
between 0.5 and 1 ms on macOS and the loading of the helper about 2 ms, and the
two run at the same time. The caller closes its slave side once the socket
holds it, so the helper has the only one, and the PTY ends with the helper.

The helper reads its standard input to the end. When the process that started
it ends without a PTY or without a request, the socket closes and the helper
exits, so no helper is left behind.

## The request

`dartel_pty::login_shell` builds the start of the login shell of the user with
a dash before its name, and `dartel_pty::program` the start of any other
program, both with the environment of Dartel. Each returns a `Program`, whose
public `command` takes the arguments and further variables, and a `Command`
turns into a `Program` with `into`. `Starter` writes it to the helper as fields
that each end with a NUL byte:

| Field | Content |
| --- | --- |
| Answer | `report` for `Starter::spawn`, `notice` for `Starter::begin` |
| Directory | The start directory, or nothing for the one of the caller |
| Variables | `KEY=VALUE` for each variable that the program sets and `KEY` for each that it removes, then an empty field |
| Name | The name that the program sees as its own |
| Program | The path or the name of the program |
| Arguments | One field for each |

The helper inherits every other variable, and leaves a variable alone that has
the requested value, because the standard library passes an untouched
environment to `exec` as it is, while one changed variable makes it build the
whole environment anew. A program with a NUL byte in a field goes to
`Pty::spawn`, which refuses it with `InvalidInput`. A program that the kernel
refuses with `ENOEXEC`, such as a script without a `#!` line, runs through
`/bin/sh`. The `execvp` of glibc and of macOS does that on its own, and the one
of musl returns the error, so `dartel_pty::start` does it there. An update that
replaces `Dartel.app` while Dartel runs makes the new executables the helpers
of the old one, so the way the PTY arrives, the fields, `dartel-start`, and the
mode stay the same from release to release.

## Errors

- `Starter::spawn` returns when the program runs, and returns the error of a
  program that cannot start. The helper writes `+` to the socket when it has
  read the request, and the number of the error when the `exec` fails. The
  socket closes at the `exec`, so `+` alone means that the program runs. A
  helper that ends without the `+` has started nothing, and the program starts
  with `Pty::spawn` then. `dartel mux` and `dartel serve` use it, because each
  of them has its own way to report the error.
- `Starter::begin` returns as soon as the helper has the request. The helper
  prints `dartel: cannot start PROGRAM: REASON` in the PTY. When `Pty::spawn`
  takes the start and fails, a `/bin/sh` in a new PTY prints the same line.
  `Session::spawn` uses it for the panes of a window, so with a waiting helper
  the UI thread waits neither for the program nor for its error.

A helper that cannot start or whose PTY cannot be opened leaves the start to
`Pty::spawn`, which returns the error of its own opening.

Between the start of a helper and its `setsid`, the PTY has no foreground
process group, so `Pty::busy` is false, and `Pty::hangup` signals the process
when no process group has its pid yet.
