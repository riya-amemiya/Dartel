# Terminal multiplexer

`dartel mux` runs shells in sessions that live on after the terminal that shows them closes, puts several windows in a session and several panes side by side in a window, and shows a session in any terminal, such as one over ssh. It needs no Dartel window. Dartel puts no `dartel` command on `PATH`, so run it as `"$DARTEL_BIN" mux` or through the `dartel` function under [Control socket](control-socket.md).

```sh
dartel mux [new [NAME]]
dartel mux attach [NAME]
dartel mux list
dartel mux kill NAME
dartel mux open [--name NAME] [--cwd DIR] [COMMAND...]
dartel mux read NAME [--lines N | --output]
dartel mux send NAME [--enter] TEXT...
dartel mux wait NAME [--timeout SECONDS]
```

`open`, `read`, `send`, and `wait` need no terminal, as [Without a terminal](#without-a-terminal) explains.

## Without Dartel

The multiplexer is also the `dartel-mux` crate on crates.io, for a machine
without Dartel, such as a server reached over ssh. It runs on macOS and
Linux.

```sh
cargo install dartel-mux
dartel-mux [new [NAME]]
dartel-mux attach [NAME]
dartel-mux list
dartel-mux kill NAME
dartel-mux open [--name NAME] [--cwd DIR] [COMMAND...]
dartel-mux read NAME [--lines N | --output]
dartel-mux send NAME [--enter] TEXT...
dartel-mux wait NAME [--timeout SECONDS]
```

`dartel-mux` takes the same arguments as `dartel mux`, and everything below
holds for it with three differences.

- It reads no settings of Dartel, so a pane keeps 10000 lines of history.
- `DARTEL_BIN` is unset in its shells, because no Dartel executable starts
  them.
- Its messages start with `dartel-mux:`.

Both commands use the same socket, so a session that one of them started
shows in the other.

## Sessions

`dartel mux` and `dartel mux new` start a session and show it in the terminal that runs the command. `dartel mux new work` names the session `work`, and a session without a name takes the lowest number that no session has, such as `0`. A name has at most 255 bytes and no control characters, and a name that a session already has is refused.

- The first session starts a server in the background, which holds every session of the user. The server runs in a session of its own, so closing the terminal or the ssh connection leaves the shells running. It ends when its last session ends, or 10 seconds after it started when no session came.
- `dartel mux attach work` shows the session `work`. `dartel mux attach` shows the session used last among the sessions that no terminal shows, or the session used last when every session is shown.
- A session shows in one terminal at a time. Attaching it in a second terminal detaches the first.
- `dartel mux list` prints one line for each session, such as `work: 2 windows (attached)`, where `(attached)` marks a session that a terminal shows. It prints nothing when no server runs.
- `dartel mux kill work` ends the session `work` and hangs up every shell in it.
- The session takes the size of the terminal that shows it, and follows that terminal when it changes size.
- When the terminal stops showing the session, the command prints why in brackets, such as `[detached from session work]`, `[session work exited]`, or `[session work was killed]`.

## Without a terminal

`open`, `read`, `send`, and `wait` start a session, read it, type into it, and wait for its commands from a script, an ssh command, or a machine without a screen. They also work inside a shell of a session, and `dartel mux attach` shows the same session in a terminal at any time.

```sh
name=$(dartel mux open --cwd ~/src/app -- make test)
dartel mux wait "$name" --timeout 600
dartel mux read "$name" --lines 100
dartel mux send "$name" --enter 'git status --short'
dartel mux kill "$name"
```

- `open` starts a session that no terminal shows and prints its name. The session has 80 columns and 23 lines until a terminal shows it. `--name NAME` names it, `--cwd DIR` starts its shell in `DIR` instead of the current directory, and `COMMAND` is typed into the shell with a carriage return as soon as the shell starts. The shell keeps running after `COMMAND` ends, so `dartel mux kill` ends the session.
- `read` prints the last lines of the pane, as many as its screen has, without blank lines at the bottom. `--lines N` prints the last `N` rows, reaching into the history, and a line that wraps is printed without a break. `--output` prints the output of the last command, which needs [shell integration](shell-integration.md).
- `send` types `TEXT` byte for byte, with the words joined by single spaces, and `--enter` adds a carriage return, which runs the command line. Control characters go in as they are, so `dartel mux send build $'\x03'` in zsh or bash sends Ctrl+C, and Ctrl+B goes to the shell. The text has at most 1000000 bytes.
- `wait` waits until no command runs in the pane and prints the exit code that the shell reported for the last command, or nothing when it reported none. `--timeout SECONDS` stops it after that time with exit status 2.

All of them act on the active pane of the window shown. Options come before the text and the command, and `--` ends the options. `dartel mux open --help` and the same option of the other three print the help of that command.

A command runs while the foreground process group of the pane is not the shell, so a program that keeps the terminal, such as vim or ssh, holds a wait until it exits. After a `send` or an `open` with a command, the shell decides when a wait ends.

| Shell | The wait ends |
| --- | --- |
| Any shell with shell integration | When a command ended after that input |
| bash, fish, or zsh without shell integration | When the shell has read its command line again for 0.3 seconds, or for 1 second when it printed nothing after the input |
| A shell without line editing, such as dash | When no command has run and nothing was printed for 1 second |

- With shell integration, input that ends no command, such as an empty line or text without `--enter`, holds a wait until its timeout.
- When the shell exits during a wait, `wait` prints the exit status of the shell, or 128 plus the number of the signal that ended it. `dartel mux kill` ends a wait with exit status 1.

## Keys

Every key goes to the shell in the active pane, except Ctrl+B, which runs a command with the next key. Ctrl+B is recognized both as the byte it sends by default and in the form of the kitty keyboard protocol, and Ctrl+B inside a bracketed paste goes to the shell.

| Keys after Ctrl+B | Command |
| --- | --- |
| `d` | Detach this terminal and leave the session running |
| `c` | Open a window |
| `n`, `p` | Show the next or the previous window |
| `0` to `9` | Show the window of that number |
| `%` | Split the pane side by side |
| `"` | Split the pane top and bottom |
| `o` | Move to the next pane |
| Arrows | Move to the pane in that direction |
| Ctrl+Arrows, Alt+Arrows | Move the border of the pane by 1 or by 5 columns or lines, and again without Ctrl+B within half a second |
| `x` | Hang up the shell in the pane, which closes the pane |
| `[` | Scroll the history of the pane |
| Ctrl+B | Send Ctrl+B to the shell |

In the history, `k` and `j` or the up and down arrows move by one line, `b` and `f`, Ctrl+B and Ctrl+F, the space bar, or Page Up and Page Down move by a page, `g` goes to the top, `G` to the bottom, and `q` or Escape leave. Other keys do nothing while the history is shown.

Ctrl and Alt with an arrow move the border on the right of the pane for the left and right arrows, or the one below it for the up and down arrows. A pane with no border on that side moves the one on its other side. Only that border moves, unless a pane next to it is down to 2 columns or 1 line, which pushes the border behind it.

A pane closes when its shell exits, a window with its last pane, and a session with its last window. A pane keeps the number of lines of history that the `scrollback` setting names.

## Mouse

| Mouse | Command |
| --- | --- |
| Click in a pane | Move to that pane |
| Drag a border with the left button | Move the border |
| Wheel over a pane | Scroll its history by line, until the next key goes to the shell |

- A program that turned on mouse reporting, such as vim with `mouse=a`, gets the clicks, the drags, and the wheel over its pane, with positions that count from the corner of the pane. A click in another pane also moves to that pane.
- The wheel sends arrow keys to a program that uses the alternate screen without mouse reporting, such as less, unless it turned that off with `CSI ? 1007 l`.
- The terminal that shows the session passes the mouse to it, so selecting text there needs the way of that terminal around mouse reporting, which is Shift with the drag in most terminals. In Dartel, Command+R on macOS, or Ctrl+Shift+R on Linux, stops and resumes passing the mouse too, as [Selection](selection.md) explains.
- An OSC 8 link in a pane is a link in the terminal that shows the session, so the click that opens links there opens it. In Dartel that is a click with Command on macOS, or with Ctrl+Shift on Linux, as [Links](links.md) explains.

## The screen

The last line of the screen lists the windows of the session after its name in brackets, such as `[work] 0:zsh 1:vim*`. Each window shows its number and the title of its active pane, which is the title the program set or else the name of the program, cut to 24 characters, and a star marks the window shown. The right end of the line shows a notice until the next key, such as `the pane is too small to split`, and the position in the history while it is scrolled, such as `[12/840]`, the lines scrolled back and the lines of history.

- A split gives each pane half of the space, and a line of `│` or `─` separates them. The border next to the active pane is green. A border that was moved keeps its share of the space when the terminal changes size.
- A pane splits side by side when it has 5 columns or more, and top and bottom when it has 3 lines or more.
- Colors, attributes, wide characters, combining marks, the cursor with its shape, the bell, OSC 8 links, and copies through OSC 52 reach the terminal that shows the session. Application cursor keys, the application keypad, bracketed paste, focus events, and the kitty keyboard flags of the active pane are set in that terminal too.
- Images stay inside the pane and are not shown.
- The screen is sent as the cells that changed since the last frame, inside synchronized output, at most once every 8 milliseconds.

## The shells

A shell in a session is the shell named by `SHELL`, started as a login shell. The first shell of a session starts in the directory where `dartel mux` ran, and a new window or pane starts in the directory that the active pane reported through OSC 7, or in the home directory.

- `DARTEL_MUX` holds the path of the socket of the server, and `dartel mux` refuses to show a session inside such a shell with `dartel: this shell runs in a session of dartel mux, as DARTEL_MUX says, so no session shows here; unset DARTEL_MUX to show one inside it anyway`.
- `DARTEL_BIN` names the Dartel executable, and `TERM` is `xterm-256color` and `COLORTERM` is `truecolor`.
- `DARTEL_SESSION` and `DARTEL_SOCKET` are unset, because no Dartel tab holds the shell.

The socket is `mux.sock`, next to the kept settings in `$XDG_STATE_HOME/dartel`, or `~/.local/state/dartel` when the variable is unset. The directory has mode `0700` and the socket mode `0600`, so only the user reaches the server. A socket that no server listens on, left by a server that was killed, is removed by the next command.

## Exit status

| Status | Meaning |
| --- | --- |
| 0 | The session was detached or ended, the list was printed, the session was killed or started, the text was printed or typed, or the command ended |
| 1 | The terminal cannot be opened, the server cannot start, no session has the name, a session already has it, the pane has no output, the session was killed during a `wait`, or an argument of `open`, `read`, `send`, or `wait` is wrong, with one line on standard error |
| 2 | The timeout of `wait` passed first, or the arguments of another command are wrong, with the usage on standard error |
