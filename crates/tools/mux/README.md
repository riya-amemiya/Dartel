# dartel-mux

A terminal multiplexer that keeps shells running in sessions of a background
server after the terminal that shows them closes, puts several windows in a
session and several panes side by side in a window, and shows a session in any
terminal, such as one over ssh. It is the `dartel mux` subcommand of
[Dartel](https://github.com/riya-amemiya/Dartel), a terminal emulator written in Rust, as a command of its
own, so it needs no Dartel. It runs on macOS and Linux.

## Install

```sh
cargo install dartel-mux
```

## Usage

```sh
dartel-mux [new [NAME]]
dartel-mux attach [NAME]
dartel-mux list
dartel-mux kill NAME
dartel-mux open [--name NAME] [--cwd DIR] [COMMAND...]
dartel-mux read NAME [--lines N | --output]
dartel-mux send NAME [--enter] TEXT...
dartel-mux wait NAME [--timeout SECONDS]
```

`dartel-mux` and `dartel-mux new` start a session and show it in this
terminal. The first session starts the server, which holds every session of
the user and ends with the last one. `attach` shows a session again, `list`
prints every session, and `kill` ends a session and hangs up every shell in
it. A session shows in one terminal at a time.

`open`, `read`, `send`, and `wait` work without a terminal, such as in a
script, over ssh, or on a machine without a screen. `open` starts a session
that no terminal shows and prints its name, `read` prints its text, `send`
types into it, and `wait` waits until its command ends:

```sh
name=$(dartel-mux open --cwd ~/src/app -- make test)
dartel-mux wait "$name" --timeout 600
dartel-mux read "$name" --lines 100
dartel-mux kill "$name"
```

With a shell that marks its commands with OSC 133, `wait` prints the exit code
of the command and `read --output` prints its output alone. `wait` ends with
exit status 2 when its timeout passes first. `dartel-mux wait --help` and the
same option of the other three print the details.

Every key goes to the shell in the active pane, except Ctrl+B, which runs a
command with the next key:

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

A click moves to the pane under it, a drag with the left button moves a
border, and the wheel scrolls the history of the pane under it. A program that
turned on mouse reporting gets the mouse over its pane. Hold Shift to select
text with the terminal itself in most terminals. An OSC 8 link in a pane opens
with the click that opens links in the terminal that shows the session.

A pane keeps 10000 lines of history. The socket of the server is `mux.sock`
in `$XDG_STATE_HOME/dartel`, or in `~/.local/state/dartel` when the variable
is unset, the same socket as `dartel mux`, so either command shows the
sessions of the other. `dartel-mux --help` prints the whole help, and
[Terminal multiplexer](https://github.com/riya-amemiya/Dartel/blob/main/docs/readme/mux.md) describes the
sessions, the keys, the screen, and the shells in full.

## License

MIT, as in the [license of Dartel](https://github.com/riya-amemiya/Dartel/blob/main/LICENSE).
