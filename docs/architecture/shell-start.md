# The start of a shell

A shell needs a session of its own whose controlling terminal is its PTY.
Both are set in the new process before it runs the shell, and the standard
library runs code there only through `pre_exec`, which is `unsafe` and makes
it copy the whole address space of the parent with `fork`. The time of a
`fork` grows with the memory of the parent. `dartel-pty` starts a small helper
instead, which takes the PTY, sets the session, waits for the program to run,
and becomes it.
The standard library starts the helper with `posix_spawn`, whose time does not
grow with the memory, and one helper waits before the shell is asked for, so
the shell does not wait for the start of the helper either.

```mermaid
sequenceDiagram
    participant C as Caller
    participant H as Helper, then the shell
    C->>H: posix_spawn with a socket as standard input and /dev/null as the rest
    C->>C: open a PTY while the helper loads
    C->>H: the PTY, through the socket with SCM_RIGHTS
    H->>H: setsid, TIOCSCTTY, standard input, output, and error to the PTY
    Note over C,H: the helper waits until a tab, a pane, or a command needs it
    C->>C: set the size of the PTY
    C->>H: the program, its arguments, variables, and directory
    alt the program starts
        H->>H: exec of the program in the same process
    else the program cannot start
        H-->>C: the error, in the PTY or through the socket
        H->>H: exit with 127 or 126
    end
```

## The helper

The helper is `dartel-start`, a second executable of the `dartel` package that
lies beside `dartel`, in `Dartel.app/Contents/MacOS` and in the packages for
Linux. Its `main` only calls `dartel_pty::start`. The process keeps its pid
through the `exec`, so the child of the caller is the shell. The loader maps
every library that an executable links before `main` runs, and `dartel` links
AppKit and Metal on macOS, so `dartel-start`, which links only the C library,
is ready several milliseconds earlier there.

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

`Starter` holds the path of a helper with its arguments, the path at which
`dartel-start` may lie, and the helper that waits, which its clones share.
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
time from the shell that starts right now. The window calls `Early::prepare`
before it reads its state file and `prepare_next` after each shell, `dartel
mux` and `dartel serve` call `prepare` when their server starts and
`prepare_next` after each shell, and `dartel record` prepares its helper before
it opens the terminal. A start that finds no waiting helper, such as the second
of two tabs that open within those 200 ms, starts a helper of its own.

`Program::prepare` starts the waiting helper with the variables of that program
already set. The helper leaves a variable alone that has the requested value,
and the standard library passes an untouched environment to `exec` as it is,
while one changed variable makes it build the whole environment anew, which
takes about 0.2 ms. `dartel record` prepares its program this way, and
`Early::prepare` the login shell of the first tab without a control socket,
which is the default. A program that does not mention every variable that the
waiting helper was started with ends that helper and starts one of its own, so
no variable of one program reaches another.

The PTY is opened after the start of the helper, because the opening takes
between 0.5 and 1 ms on macOS and the loading of the helper about 2 ms, and the
two run at the same time. The caller closes its slave side once the socket
holds it, so the helper has the only one, and the PTY ends with the helper.

The helper reads its standard input to the end. When the process that started
it ends without a PTY or without a request, the socket closes and the helper
exits, so no helper is left behind. A start that finds that the waiting helper
is gone starts another one.

## The request

`Starter::login_shell` builds the start of the login shell of the user with a
dash before its name, `Starter::program` the start of any other program, both
with the environment of Dartel, and `Starter::command` the start of a program
with the environment of the caller. Each returns a `Program`, whose public
`command` takes the arguments and further variables. `Pty::spawn` and
`Pty::begin` write it to the helper as fields that each end with a NUL byte:

| Field | Content |
| --- | --- |
| Answer | `report` for `Pty::spawn`, `notice` for `Pty::begin` |
| Directory | The start directory, or nothing for the one of the caller |
| Variables | `KEY=VALUE` for each variable that the program sets and `KEY` for each that it removes, then an empty field |
| Name | The name that the program sees as its own |
| Program | The path or the name of the program |
| Arguments | One field for each |

The helper inherits every other variable. A variable that holds a NUL byte
fails the start with `InvalidInput`. A program that the kernel refuses with
`ENOEXEC`, such as a script without a `#!` line, runs through `/bin/sh`. The
`execvp` of glibc and of macOS does that on its own, and the one of musl
returns the error, so `dartel_pty::start` does it there. An update that
replaces `Dartel.app` while Dartel runs makes the new executables the helpers
of the old one, so the way the PTY arrives, the fields, `dartel-start`, and the
mode stay the same from release to release.

## Errors

- `Pty::spawn` returns when the program runs, and returns the error of a
  program that cannot start. The helper writes `+` to the socket when it has
  read the request, and the number of the error when the `exec` fails. The
  socket closes at the `exec`, so `+` alone means that the program runs.
  `dartel record`, `dartel mux`, and `dartel serve` use it, because each of
  them has its own way to report the error.
- `Pty::begin` returns as soon as the helper has the request. The helper
  prints `dartel: cannot start PROGRAM: REASON` in the PTY. When the helper
  itself cannot start, for example because its file is gone on macOS, a
  `/bin/sh` prints the reason there. `Session::spawn` uses it for the panes of
  a window, so the UI thread waits neither for the program nor for its error.

A PTY that cannot be opened ends the helper that was started for it, and
`Pty::spawn` and `Pty::begin` return the error of the opening.

Between the start of a helper and its `setsid`, the PTY has no foreground
process group, so `Pty::busy` is false, and `Pty::hangup` signals the process
when no process group has its pid yet.
