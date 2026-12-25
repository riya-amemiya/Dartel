macro_rules! socket {
    () => {
        r#"
The command talks to the running Dartel through its control socket, which is
open only while Control socket is on under General in the settings window, or
while a loaded settings file has enabled = true under [control]. The socket is
found through --socket PATH, then DARTEL_SOCKET, which a shell that Dartel
starts has while the socket is open, and otherwise as the only control-*.sock
in $XDG_STATE_HOME/dartel or ~/.local/state/dartel.

control.scope in the settings says what the socket allows. "all", the default,
allows every command on every tab. "read" allows only list, stats, read,
history, screenshot, and wait, on every tab. "opened" allows every command, but
only on tabs that dartel open or dartel connect opened and on panes that dartel
split opened, and list, stats, and a read --selection without ID know only
those. A command that it does not allow fails with a message that names the
setting.
"#
    };
}

macro_rules! failure {
    () => {
        r"  1  The tab is unknown or closed, control.scope does not allow the command,
     the socket was not found or did not answer, or an argument is wrong, with
     one line on standard error
"
    };
}

const LIST: &str = concat!(
    r"Usage: dartel list [--socket PATH]

Print one line for each tab of every window of the running Dartel, with these
fields separated by tabs:

  1. The id of the tab, which read, history, screenshot, send, split, run,
     wait, focus, close, and title take
  2. The number of its window, counted from 1 in the order the windows opened
  3. The number of the tab, counted from 1 in its window
  4. 1 for the active tab of its window, and 0 otherwise. In a split tab only
     the pane with the focus has 1.
  5. 1 while a command runs in the tab, and 0 otherwise, which includes a tab
     whose shell has exited
  6. The working directory that the shell reported with OSC 7, or nothing
  7. The title set with dartel title while there is one, and the title that the
     shell set otherwise
  8. 1 for every tab of the window that has the focus, or that had it last
     while another program has it, and 0 otherwise. With 1 in field 4 too, it
     is the tab that the user looks at.
  9. The rows that the tab shows, as FIRST-LAST/TOTAL, counted from 1 at the
     oldest row of the scrollback. LAST is less than TOTAL while the user has
     scrolled back by a row or more.
  10. The whole seconds since the user selected text in the tab, or nothing.
     dartel read ID --selection prints that text.

A split tab prints one line for each of its panes, with the same number in
field 3. Every pane has an id of its own, and a command that takes the id of a
tab takes the id of a pane and works on that pane alone.

Control characters in the directory and the title become spaces. A command
runs while the foreground process group of the terminal is not the shell, so a
program such as vim counts without shell integration, which dartel shell --help
explains. With shell integration, a command also runs from OSC 133 ; C to the
next OSC 133 ; D or OSC 133 ; A.

Options:
  --socket PATH  Talk to the control socket at PATH
  --help         Print this help
",
    socket!(),
    r"
Exit status:
  0  The tabs were printed
  1  The socket was not found or did not answer, or an argument is wrong, with
     one line on standard error
"
);

const STATS: &str = concat!(
    r"Usage: dartel stats [--socket PATH]

Print what the running Dartel and the programs in its tabs cost, as a few lines
for every second until the command is stopped, for example with Ctrl+C. Each
line starts with the time in UTC and names what it is about. The values are
those of the last second, and a name that ends in _max gives the longest single
run in it. Dartel measures its own work only while dartel stats runs.

  dartel    The process of Dartel. busy is the time that the thread of the
            windows worked, so close to 1000 ms means that keys and frames
            wait for it.
  window=N  A window, with the number that dartel list prints. frames counts
            the frames drawn. compose is the time to lay them out, and draw the
            time to hand them to the GPU, with the wait for the display. After
            a key was typed in the last second, answer_max is the longest wait
            for the output of a program after a key, and echo_max the longest
            time from that output to its frame.
  tab=ID    A tab, or a pane of a split tab. reads and output count what its
            programs printed, and parse is the time that Dartel took to read
            it. cpu, memory, and top are about the shell of the tab and every
            program started from it.
  others    Every other program of the computer

cpu is 100% for one core in full use. memory adds up the resident memory of the
processes, so memory that they share counts more than once. top is the program
that used the most CPU, with its share. A program that starts and ends between
two lines is not counted, and a tab opened with dartel connect has no cpu,
memory, and top, because its programs run on the other machine. Programs in
dartel mux count as others, because its server runs them.

When the windows do not answer for 10 seconds, a line says so instead.

Options:
  --socket PATH  Talk to the control socket at PATH
  --help         Print this help

Example:
  dartel stats > load.log
",
    socket!(),
    r"
Exit status:
  0  Dartel closed, or nothing reads the lines anymore
  1  The socket was not found or did not answer, or an argument is wrong, with
     one line on standard error
"
);

const READ: &str = concat!(
    r##"Usage: dartel read ID [--lines N] [--position] [--socket PATH]
       dartel read ID --since POSITION [--socket PATH]
       dartel read ID [--output | --command N | --json | --visible]
                      [--socket PATH]
       dartel read [ID] --selection [--socket PATH]

Print the text of the tab ID. Without an option, the last lines of the tab are
printed, as many as its screen has, and blank lines at the bottom of the screen
are left out.

Options:
  --lines N      Print the last N rows instead, reaching into the scrollback.
                 A line that wraps onto the next row is printed without a
                 break.
  --output       Print the output of the last command instead, as Copy Output
                 copies it while the view is at the bottom, and from its first
                 line even when that line has left the scrollback. Of an output
                 of more than 16 MiB, the lines after the first 16 MiB are
                 printed as far as the scrollback holds them, below the line
                 [dartel: lines after the first 16 MiB left out] when some of
                 them are missing. It needs shell integration, which
                 dartel shell --help explains, and fails when the tab has no
                 output.
  --command N    Print the output of the command with the number N in
                 dartel history instead, up to now while it runs. It fails
                 when the first line of the output has left the scrollback or
                 was cleared from the screen.
  --json         Print the screen of the tab instead, as one line of JSON with
                 its size, its cursor, and the colors and attributes of its
                 text
  --visible      Print the rows that the tab shows instead, which are rows of
                 the scrollback while the user has scrolled back. Blank rows at
                 the bottom are left out.
  --selection    Print only the text that the user selected in the tab ID, or
                 without ID the text selected last in any tab. It fails when no
                 text is selected.
  --position     Print the position of the tab on a line of its own before the
                 text, a number that --since of a later read takes
  --since POSITION
                 Print the next position on the first line, and then only the
                 lines written or changed since the read that printed POSITION
  --socket PATH  Talk to the control socket at PATH
  --help         Print this help

Only one of --lines, --since, --output, --command, --json, --visible, and
--selection can be given, and --position goes with --lines alone.

The selected text is copied when the selection ends and while the control
socket is open, so later output, typing, and scrolling do not change it. It
stays until the user selects other text in the tab or clicks in its text
without selecting any. While text is marked in copy mode, it is the marked
text.

To follow the output of a tab, pass the first line of each read to --since of
the next one. The text of --since goes from the first line that was written or
changed after POSITION to the last line with text, so nothing follows the
position when nothing is new. A line that was not finished at POSITION is
printed again as a whole once it has changed. While a full-screen program shows
its own screen, the changed lines of that screen follow those of the scrollback
and the shell. Position 0 stands before all output of the tab. When lines
written after POSITION left the scrollback before this read, a warning on
standard error says so, and the lines that are left are printed. A position
holds for its tab alone, and a number that the tab has not printed yet fails.

--json prints the screen that the program in the tab writes to, also while the
window shows the scrollback. Lines and columns are counted from 1, and a wide
character takes two columns. The object has these fields:

  lines, columns    The size of the screen
  alternate_screen  true while a full-screen program such as vim shows its own
                    screen
  cursor            The line and the column of the cursor, and visible, which is
                    false while the program hides it
  rows              The rows that hold text, each with its line, its text, and
                    its runs

runs lists the parts of a row that have a color or an attribute, each with the
column where it starts, its text, foreground and background when they are not
the default colors, and each of bold, dim, italic, underline, blink, reverse,
hidden, and strikethrough that is on, as true. A color is the number of a
palette color from 0 to 255, or a string such as "#ff8700". A menu usually
marks its selected item with reverse or a background of its own.

Examples:
  dartel read 3 --json | jq '.rows[].runs[] | select(.reverse).text'
  dartel read 3 --lines 20 --position
  dartel read 3 --since 41
"##,
    socket!(),
    r"
Exit status:
  0  The text was printed
",
    failure!()
);

const HISTORY: &str = concat!(
    r"Usage: dartel history ID [--socket PATH]

Print one line for each command that ran in the tab ID, the oldest first, with
these fields separated by tabs:

  1. The number of the command, counted from 1 in its tab, which
     dartel read ID --command N takes
  2. The time when it started, in UTC, such as 2026-12-22T01:20:30Z
  3. How long it ran in seconds, such as 12.345, or how long it has run so far
  4. Its exit code, or nothing while it runs and when the shell reported none
  5. 1 while it runs, and 0 otherwise
  6. The command line, or nothing when it is unknown

Control characters in the command line, such as the line breaks of a command
of several lines, become spaces. The tab keeps the last 1000 commands, and a
command keeps its number when older ones are dropped. The commands come from
shell integration, which dartel shell --help explains, so nothing is printed
for a tab without it. In bash, the command line is the text on the screen after
the prompt.

Options:
  --socket PATH  Talk to the control socket at PATH
  --help         Print this help

Example:
  dartel history 3 | tail -n 5
",
    socket!(),
    r"
Exit status:
  0  The commands were printed, also when there are none
",
    failure!()
);

const SCREENSHOT: &str = concat!(
    r"Usage: dartel screenshot ID FILE [--socket PATH]

Save the tab ID to FILE as a PNG image, drawn as its window draws it, with the
same font, size, and colors. A file that exists is replaced. Nothing is
printed.

The image holds the text area of the tab with the padding around it, at one
pixel of the image for one pixel of the display. It shows the text, the images,
the selection, and the cursor, at the place that the tab is scrolled to. The
cursor is a filled shape in the active tab of the window that has the focus,
and an outline otherwise, as in the window, and it never blinks out. The tab
bar, the line of a tab that got input through the socket, a prompt, the marks
of a search, the command palette, and menus are left out. In a split tab, the
image holds the pane ID alone, without the borders, and the cursor is filled
only in the pane that has the focus.

The tab can be in the background, and its window can be covered by another
window or be on another desktop. No tab comes to the front, and nothing changes
on the screen.

Options:
  --socket PATH  Talk to the control socket at PATH
  --help         Print this help

Example:
  dartel screenshot 3 tab.png
",
    socket!(),
    r"
Exit status:
  0  The image was saved
",
    failure!(),
    r"     FILE could not be written, or the GPU could not draw the image
"
);

const SEND: &str = concat!(
    r#"Usage: dartel send ID [--keys | --paste] [--enter] [--socket PATH] TEXT...

Type TEXT into the tab ID as if it were typed on the keyboard, byte for byte,
with the words joined by single spaces. Control characters go in as they are.
A tab whose shell has exited takes no text, and send fails for it. A magenta
line along the top of a tab in the tab bar, or of the window while it has one
tab, shows that send, run, or an open or split with a COMMAND has typed into
the tab.

With --keys, every word of TEXT is the name of a key to press, and the tab gets
the bytes that the keyboard sends for it in the mode that the program in the
tab has turned on, such as application cursor keys or the kitty keyboard
protocol. A name is one character of a US keyboard, or up, down, left, right,
pageup, pagedown, home, end, enter, tab, escape, space, backspace, delete,
insert, or f1 to f12, after any of cmd+, ctrl+, shift+, and alt+. Case makes no
difference, except that a capital letter alone, such as G, is shift+g. The keys
go to the program in the tab and never run a shortcut of Dartel. When a name is
unknown, or a key such as cmd+k or ctrl+1 needs the kitty keyboard protocol and
the program has not turned it on, send fails and presses no key at all. Many
programs read an escape right before another key as that key with Alt, so press
escape in a send of its own.

With --paste, TEXT is pasted. A program that has turned on bracketed paste, as
most shells do at their prompt, gets it as one paste, without the escapes in
it, and a shell runs none of its lines. Any other program gets each line break
as a carriage return, so sh runs every line that ends in one. send never shows
the question that paste.confirm in the settings asks before such a paste.

Options:
  --keys         Press the keys that the words name
  --paste        Paste the text instead of typing it
  --enter        Add a carriage return after the text, which runs the command
                 line in a shell, or press Enter after the keys or the paste.
                 With --enter, TEXT can be left out, except after --paste.
  --socket PATH  Talk to the control socket at PATH
  --help         Print this help

--keys and --paste cannot be given together. The options come before TEXT, and
-- ends them, so TEXT can start with --.

Examples:
  dartel send 3 --enter 'git status --short'
  dartel send 3 --keys ctrl+c
  dartel send 3 --keys down down enter
  dartel send 3 --paste --enter "$(cat notes.txt)"
"#,
    socket!(),
    r"
Exit status:
  0  The text or the keys were sent
",
    failure!()
);

const OPEN: &str = concat!(
    r"Usage: dartel open [--background] [--cwd DIR] [--socket PATH] [COMMAND...]

Open a tab and print its id. The tab opens in the window that holds the tab
named by DARTEL_SESSION, and otherwise in the window that had the focus last.
It takes the place right of the active tab and becomes the active tab.
COMMAND is typed into the new tab with a carriage return as soon as it starts.

Options:
  --background   Open the tab after the last tab and keep the active tab, so
                 the keys that the user types still go to that tab
  --cwd DIR      Start the tab in DIR, instead of where a new tab of that
                 window would start
  --socket PATH  Talk to the control socket at PATH
  --help         Print this help

The options come before COMMAND, and -- ends them.

Example:
  dartel open --cwd ~/src/app -- npm run dev
",
    socket!(),
    r"
Exit status:
  0  The tab was opened
  1  DIR is not a directory, control.scope does not allow the command, the
     socket was not found or did not answer, or an argument is wrong, with one
     line on standard error
"
);

const RUN: &str = concat!(
    r"Usage: dartel run ID [--timeout SECONDS] [--socket PATH] COMMAND...

Run COMMAND in the tab ID, wait until it ends, and print its output. One line
on standard error gives its exit status and how long it ran, and run exits with
that status. The words of COMMAND are joined by single spaces and typed at the
prompt of the shell in the tab, so quote what that shell has to expand, and an
assignment, a cd, or an alias works as it does when the user types it.

run needs shell integration in the tab, which dartel shell --help explains. It
types nothing and fails while a command runs in the tab, while the input line
holds text, or when the tab shows no prompt with shell integration. A shell that
is still starting gets 5 seconds to show its prompt, so run can follow open at
once. The output is only that of COMMAND, also when the user runs another
command right after it. What a full-screen program such as vim draws is not
part of the output, and output that has left the scrollback is missing at its
start, which the line on standard error says.

COMMAND can have several lines, and the shell gets them as one paste. A control
character other than a tab and a newline is refused.

Options:
  --timeout SECONDS  Stop waiting after SECONDS, which can have a fraction, and
                     print the output so far. COMMAND keeps running in the tab.
  --socket PATH      Talk to the control socket at PATH
  --help             Print this help

The options come before COMMAND, and -- ends them.

Examples:
  dartel run 3 make test
  dartel run 3 --timeout 60 'cd ~/src/app && ls *.rs | wc -l'
",
    socket!(),
    r"
Exit status:
  124  The timeout passed first
  125  COMMAND was not typed or did not start, its exit status is unknown,
       control.scope does not allow the command, the socket was not found or
       did not answer, or an argument is wrong, with one line on standard error
  Any other status is the exit status of COMMAND, which can be 124 or 125 too.
"
);

const SPLIT: &str = concat!(
    r"Usage: dartel split ID [--below] [--background] [--cwd DIR] [--socket PATH]
                    [COMMAND...]

Split the tab ID into two panes and print the id of the new pane, which starts
a shell of its own. In a tab that is split already, ID names the pane to split.
The new pane takes the right half of the space and gets the focus of its tab.
The active tab of the window stays the same. COMMAND is typed into the new pane
with a carriage return as soon as it starts.

The split fails when one of the two panes would have less than 10 columns or 3
lines.

Options:
  --below        Open the pane in the lower half instead of the right half
  --background   Keep the focus on the pane that has it, so the keys that the
                 user types still go to that pane
  --cwd DIR      Start the pane in DIR, instead of in the directory of the pane
                 that is split
  --socket PATH  Talk to the control socket at PATH
  --help         Print this help

The options come before COMMAND, and -- ends them.

Example:
  dartel split $DARTEL_SESSION --below --background -- npm run dev
",
    socket!(),
    r"
Exit status:
  0  The pane was opened
  1  The tab is unknown, closed, or too small, DIR is not a directory,
     control.scope does not allow the command, the socket was not found or did
     not answer, or an argument is wrong, with one line on standard error
"
);

const WAIT: &str = concat!(
    r"Usage: dartel wait ID [--text TEXT] [--idle SECONDS] [--password]
                      [--timeout SECONDS] [--socket PATH]

Wait until no command runs in the tab ID, and print the exit code that the
shell reported for the last command, or nothing when it reported none. wait
returns as soon as the command ends, and up to 100 ms later in a tab without
shell integration whose shell does not edit its command line, such as dash. A
command runs as the fifth field of dartel list says: while the foreground
process group of the terminal is not the shell, and with shell integration,
which dartel shell --help explains, also from OSC 133 ; C to the next
OSC 133 ; D or OSC 133 ; A. Without shell integration, wait waits for a program
such as vim to exit and prints nothing, because only shell integration reports
exit codes. A program that keeps the terminal, such as a shell started inside
the tab or ssh, holds such a wait until it exits.

A wait that starts after a send, or after an open or split with a command,
before a command ended after that input, waits instead for a command to end
after that input, as shell integration reports it, and then until OSC 133 shows
no command running. It returns when that command ends, even inside a shell
started in the tab. Without shell integration, or after input that ends no
command, such as an empty line or text without --enter, such a wait waits until
its timeout.

When the shell of the tab has exited and the tab stays open, as shell.hold in
the settings decides, wait returns at once and prints the exit status of the
shell, or 128 plus the number of the signal that ended it.

--text, --idle, and --password make wait return earlier. Each can be given
once and with the others, the first one that is met ends the wait, and wait
prints its name: text, idle, or password. When the command ends before any of
them is met, wait prints the exit code as above and exits with status 3.

--text looks for TEXT as it is, in the same case and within one line, in what
was printed after the last send or run, or after an open or split with a
command, also before wait started. Text that an earlier wait --text found does
not count again, so several waits can follow the steps of one command. When
nothing was sent to the tab, the text has to come after the start of the first
such wait. With shell integration the command line itself does not count, and
without it, the echo of the command counts too.

--idle counts from the start of the wait, or from the last output when some
came after it. A program that draws a clock or a spinner is never idle.

--password sees a program that has turned off the echo of the terminal to read
a line, as sudo and ssh do for a password. The prompt of sudo with pwfeedback
in sudoers, which looks like an editor, and of a program on another machine,
such as sudo inside ssh, needs --text, and a tab of dartel connect refuses
--password.

Options:
  --text TEXT        Return once TEXT is printed
  --idle SECONDS     Return once no output has come for SECONDS, which can have
                     a fraction
  --password         Return once a program reads a password
  --timeout SECONDS  Stop waiting after SECONDS, which can have a fraction
  --socket PATH      Talk to the control socket at PATH
  --help             Print this help
",
    socket!(),
    r"
Exit status:
  0  The command ended, or a condition that was given was met
",
    failure!(),
    r"  2  The timeout passed first
  3  The command ended before any condition that was given was met
"
);

const FOCUS: &str = concat!(
    r"Usage: dartel focus ID [--socket PATH]

Make the tab ID the active tab of its window, and ask the system to bring that
window to the front. In a split tab, the pane ID gets the focus. Nothing is
printed.

Options:
  --socket PATH  Talk to the control socket at PATH
  --help         Print this help
",
    socket!(),
    r"
Exit status:
  0  The tab was brought to the front
",
    failure!()
);

const CLOSE: &str = concat!(
    r"Usage: dartel close ID [--socket PATH]

Close the tab ID, or the pane ID of a split tab, as Close Pane or Tab does, but
without the question that it asks while a command runs, so a running command is
killed. A tab closes with its last pane, and the window with its last tab.
Nothing is printed.

Options:
  --socket PATH  Talk to the control socket at PATH
  --help         Print this help
",
    socket!(),
    r"
Exit status:
  0  The tab was closed
",
    failure!()
);

const TITLE: &str = concat!(
    r"Usage: dartel title ID [--socket PATH] [TEXT...]

Set the title that the tab bar shows for the tab ID to TEXT, with the words
joined by single spaces. The window shows it while the tab is active, and it
stays when the shell sets a title of its own. Without TEXT, the title is
cleared and the tab shows the title of the shell again. Control characters in
TEXT become spaces. The panes of a split tab share the title. Nothing is
printed.

Options:
  --socket PATH  Talk to the control socket at PATH
  --help         Print this help

The options come before TEXT, and -- ends them.
",
    socket!(),
    r"
Exit status:
  0  The title was set or cleared
",
    failure!()
);

const CONNECT: &str = concat!(
    r"Usage: dartel connect [--socket PATH] HOST[:PORT]

Open a tab whose terminal shows a shell on HOST, a machine that runs
dartel serve, and print its id. The tab opens in the window that holds the tab
named by DARTEL_SESSION, and otherwise in the window that had the focus last.
The tab opens at once and connects in the background within 10 seconds. Write
an IPv6 address in brackets, as [ADDR] or [ADDR]:PORT. Without PORT, the tab
uses remote.port of the settings of the running Dartel, 7422 by default.

The first connection makes the key pair of this machine in identity.key, and
remembers the key of HOST in known-hosts.txt, both next to the state file. A
later connection whose host shows another key is refused in the tab. When HOST
has detached sessions, the tab lists them and a number key chooses one, or 0
for a new shell. Closing the tab detaches the session, and its shell keeps
running on HOST. A failure, such as a refused key or no route to HOST, is
shown in the tab, which then ends as a tab whose shell exited with status 1.

Options:
  --socket PATH  Talk to the control socket at PATH
  --help         Print this help
",
    socket!(),
    r"
Exit status:
  0  The tab was opened
  1  control.scope does not allow the command, the socket was not found or did
     not answer, or an argument is wrong, with one line on standard error
"
);

pub(super) fn text(command: &str) -> Option<&'static str> {
    match command {
        "list" => Some(LIST),
        "stats" => Some(STATS),
        "read" => Some(READ),
        "history" => Some(HISTORY),
        "screenshot" => Some(SCREENSHOT),
        "send" => Some(SEND),
        "open" => Some(OPEN),
        "split" => Some(SPLIT),
        "run" => Some(RUN),
        "wait" => Some(WAIT),
        "focus" => Some(FOCUS),
        "close" => Some(CLOSE),
        "title" => Some(TITLE),
        "connect" => Some(CONNECT),
        _ => None,
    }
}
