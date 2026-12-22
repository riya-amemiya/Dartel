pub(crate) const MUX: &str = r#"Usage: dartel mux [new [NAME]]
       dartel mux attach [NAME]
       dartel mux list
       dartel mux kill NAME
       dartel mux open [--name NAME] [--cwd DIR] [COMMAND...]
       dartel mux read NAME [--lines N | --output]
       dartel mux send NAME [--enter] TEXT...
       dartel mux wait NAME [--timeout SECONDS]

Run shells in sessions that live on after the terminal that shows them
closes, with windows and panes side by side, and show a session in any
terminal, such as one over ssh. No running Dartel is needed.

dartel mux and dartel mux new start a session named NAME, or named by the
lowest free number when NAME is left out, and show it in this terminal. The
first session starts a server in the background, which holds every session of
this user and ends with the last one. attach shows the session named NAME, or
the most recently used session that no terminal shows. A session shows in one
terminal at a time, so attaching it in another terminal detaches the first.
list prints every session with its number of windows, and kill ends the
session named NAME and hangs up every shell in it.

open, read, send, and wait work without a terminal, such as in a script or on
a machine without a screen. open starts a session that no terminal shows and
prints its name, read prints the text of a session, send types into it, and
wait waits until its command ends. Each prints its own help with --help, such
as dartel mux wait --help.

The last line of the screen lists the windows of the session, with a star on
the one shown. Every key goes to the shell in the active pane, except Ctrl+B,
which runs a command with the next key:

  d       Detach this terminal and leave the session running
  c       Open a window
  n, p    Show the next or the previous window
  0 to 9  Show the window of that number
  %       Split the pane side by side
  "       Split the pane top and bottom
  o       Move to the next pane
  Arrows  Move to the pane in that direction, or with Ctrl or Alt move the
          border of the pane by 1 or by 5 columns or lines, and again
          without Ctrl+B within half a second
  x       Hang up the shell in the pane, which closes the pane
  [       Scroll the history of the pane: k and j or the arrows move by line,
          b and f or Page Up and Page Down by page, g to the top, G to the
          bottom, and q or Escape leave
  Ctrl+B  Send Ctrl+B to the shell

A click moves to the pane under it, a drag with the left button moves a
border, and the wheel scrolls the history of the pane under it until the next
key goes to the shell. A program that turned on mouse reporting gets the mouse
over its pane. Most terminals select text while Shift is held. An OSC 8 link
in a pane opens with the click that opens links in this terminal.

A pane closes when its shell exits, a window with its last pane, and a session
with its last window. A pane keeps the number of lines of history that the
scrollback setting names.

A shell in a session has DARTEL_MUX set to the socket of the server, and
dartel mux shows no session inside such a shell. The socket is mux.sock, next
to the kept settings in $XDG_STATE_HOME/dartel, or ~/.local/state/dartel when
the variable is unset.

Options:
  --help  Print this help

Exit status:
  0  The session was detached or ended, the list was printed, or the session
     was killed
  1  The terminal cannot be opened, the server cannot start, no session has
     the name, or a session already has it, with one line on standard error
  2  The arguments are wrong, with the usage on standard error

open, read, send, and wait end with 1 for wrong arguments, and wait ends with
2 when its timeout passes.
"#;

pub(crate) const OPEN: &str = r"Usage: dartel mux open [--name NAME] [--cwd DIR] [COMMAND...]

Start a session that no terminal shows, and print its name. The session has 80
columns and 23 lines until dartel mux attach shows it in a terminal. The first
session starts the server in the background, as dartel mux new does. COMMAND is
typed into the shell with a carriage return as soon as the shell starts, and
the shell keeps running after COMMAND ends.

Options:
  --name NAME  Name the session NAME, instead of the lowest free number
  --cwd DIR    Start the shell in DIR, instead of the current directory
  --help       Print this help

The options come before COMMAND, and -- ends them.

Example:
  dartel mux open --name build --cwd ~/src/app -- make test

Exit status:
  0  The session was started
  1  A session already has the name, DIR is not a directory, the server cannot
     start, or an argument is wrong, with one line on standard error
";

pub(crate) const READ: &str = r"Usage: dartel mux read NAME [--lines N | --output]

Print the text of the active pane in the window shown of the session NAME.
Without an option, the last lines of the pane are printed, as many as its
screen has, and blank lines at the bottom of the screen are left out.

Options:
  --lines N  Print the last N rows instead, reaching into the history. A line
             that wraps onto the next row is printed without a break.
  --output   Print the output of the last command instead. It needs shell
             integration, which marks each command with OSC 133, and fails
             when the pane has no output.
  --help     Print this help

--lines and --output cannot be given together.

Exit status:
  0  The text was printed
  1  No session has the name, the pane has no output, or an argument is wrong,
     with one line on standard error
";

pub(crate) const SEND: &str = r"Usage: dartel mux send NAME [--enter] TEXT...

Type TEXT into the active pane in the window shown of the session NAME as if
it were typed on the keyboard, byte for byte, with the words joined by single
spaces. Control characters go in as they are, so $'\x03' in zsh or bash sends
Ctrl+C. Ctrl+B goes to the shell too and runs no command of dartel mux. TEXT
has at most 1000000 bytes.

Options:
  --enter  Add a carriage return after the text, which runs the command line in
           a shell. With --enter, TEXT can be left out.
  --help   Print this help

The options come before TEXT, and -- ends them, so TEXT can start with --.

Example:
  dartel mux send build --enter 'git status --short'

Exit status:
  0  The text was typed
  1  No session has the name, or an argument is wrong, with one line on
     standard error
";

pub(crate) const WAIT: &str = r"Usage: dartel mux wait NAME [--timeout SECONDS]

Wait until no command runs in the active pane in the window shown of the
session NAME, looking every 100 ms, and print the exit code that the shell
reported for the last command, or nothing when it reported none. Only a shell
with shell integration, which marks the start and the end of each command with
OSC 133, reports exit codes.

A command runs while the foreground process group of the pane is not the
shell, so a program that keeps the terminal, such as vim or ssh, holds a wait
until it exits.

With shell integration, a wait that starts after a send or an open with a
command, before a command ended after that input, waits for a command to end
after that input. After input that ends no command, such as an empty line or
text without --enter, such a wait lasts until its timeout.

Without shell integration, a command also runs while a shell that edits its
command line, such as bash or zsh, is not reading one, which covers a loop of
the shell and its startup files. After a send or an open with a command, the
wait ends when no command has run for 0.3 seconds since the shell answered the
input, or for 1 second when the shell stayed silent. For a shell without line
editing, such as dash, it ends when no command has run and nothing was printed
for 1 second.

When the shell exits during the wait, wait prints the exit status of the
shell, or 128 plus the number of the signal that ended it.

Options:
  --timeout SECONDS  Stop waiting after SECONDS, which can have a fraction
  --help             Print this help

Exit status:
  0  The command ended
  1  No session has the name, the session was killed, or an argument is wrong,
     with one line on standard error
  2  The timeout passed first
";
