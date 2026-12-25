---
name: dartel
description: Drive the tabs of the Dartel terminal with the dartel subcommands, to list tabs, read what they show, save them as a PNG image, read the text the user selected or the rows the user is looking at, type into them, press keys in them, open new tabs, split a tab into panes, run a command in a tab and get its output and exit status, wait for their commands, for a text, or for a password prompt, list the commands that ran in them with their exit codes and durations and read the output of any of them, and focus, close, or name them, and to start, read, type into, and wait for shells in dartel mux sessions, which need no window, no terminal, and no control socket. Use it also when the user points at something in the terminal without quoting it, such as "fix this" or "what does this error mean" after selecting text there. Also covers showing images, copying to the clipboard, searching files, listing files by name, recording a shell, and the settings and shell integration commands.
---

# Dartel

Dartel is a terminal emulator. Its executable is also a command line tool with subcommands that drive the tabs of a running Dartel and talk to the terminal they run in.

## Reaching the executable

Dartel puts no `dartel` command on `PATH`. A shell that Dartel starts has these variables:

- `DARTEL_BIN` is the absolute path of the Dartel executable. Run every subcommand as `"$DARTEL_BIN" ...`.
- `DARTEL_SESSION` is the id of the tab the shell runs in, or of its pane in a split tab.
- `DARTEL_SOCKET` is the path of the control socket. It is set only while the socket is open, and a shell that started before the socket opened has none.

On macOS the executable is `Dartel.app/Contents/MacOS/dartel`.

A subcommand that fails prints one line that starts with `dartel:` on standard error and exits with status 1, unless its section below says otherwise. A subcommand this executable does not know prints the usage and exits with status 2. `"$DARTEL_BIN" --help` prints every subcommand, and `--help` among the options of a subcommand prints its arguments, options, and exit status on standard output and exits with status 0. `"$DARTEL_BIN" --version` prints `dartel` and the version of the executable on one line on standard output and exits with status 0.

## Tabs through the control socket

```sh
"$DARTEL_BIN" list [--socket PATH]
"$DARTEL_BIN" stats [--socket PATH]
"$DARTEL_BIN" read ID [--lines N] [--position] [--socket PATH]
"$DARTEL_BIN" read ID --since POSITION [--socket PATH]
"$DARTEL_BIN" read ID [--output | --command N | --json | --visible] [--socket PATH]
"$DARTEL_BIN" read [ID] --selection [--socket PATH]
"$DARTEL_BIN" history ID [--socket PATH]
"$DARTEL_BIN" screenshot ID FILE [--socket PATH]
"$DARTEL_BIN" send ID [--keys | --paste] [--enter] [--socket PATH] TEXT...
"$DARTEL_BIN" open [--background] [--cwd DIR] [--socket PATH] [COMMAND...]
"$DARTEL_BIN" split ID [--below] [--background] [--cwd DIR] [--socket PATH] [COMMAND...]
"$DARTEL_BIN" run ID [--timeout SECONDS] [--socket PATH] COMMAND...
"$DARTEL_BIN" wait ID [--text TEXT] [--idle SECONDS] [--password] [--timeout SECONDS] [--socket PATH]
"$DARTEL_BIN" focus ID [--socket PATH]
"$DARTEL_BIN" close ID [--socket PATH]
"$DARTEL_BIN" title ID [--socket PATH] [TEXT...]
"$DARTEL_BIN" connect [--socket PATH] HOST[:PORT]
```

These talk to the running Dartel through a Unix domain socket, which is closed by default. The user opens it with Control socket under General in the settings window, or with `enabled = true` under `[control]` in a settings file loaded with `config load`. While it is open, any program of the user can use it as far as the setting `control.scope` allows, by default to read every tab and type into it, so ask the user before turning it on.

The user chooses in `control.scope`, Socket access in the settings window, what these commands can do:

- `"all"`, the default, allows every command on every tab.
- `"read"` allows `list`, `stats`, `read`, `history`, `screenshot`, and `wait` on every tab. `send`, `open`, `split`, `run`, `connect`, `focus`, `close`, and `title` fail with `the setting control.scope is "read", which refuses commands that open or change a tab`.
- `"opened"` allows every command, but only on the tabs that `open` and `connect` opened and the panes that `split` opened. `list` and `stats` print only those, and `read --selection` without an id finds text selected in those alone. `split` works there only on a tab or pane that was opened that way, so not on the one of `DARTEL_SESSION`. For another tab, a command fails with `the setting control.scope is "opened", and tab 3 was not opened through the control socket`. Open a tab with `open --background` and work in that one.

The setting is the limit that the user has set for you. When it refuses a command, do the work within it or tell the user what you need, and never change it with `config set`, `config load`, or an edit of the settings file unless the user asks for that change.

- The socket is found through `--socket PATH`, then `DARTEL_SOCKET`, and otherwise as the only `control-*.sock` in `$XDG_STATE_HOME/dartel` or `~/.local/state/dartel`. With none or several there, the command stops and asks for `DARTEL_SOCKET`.
- An unknown id, a closed tab, a command that `control.scope` refuses, a closed socket, and a malformed request print one line on standard error and exit with status 1, or 125 for `run`.
- Options of `send`, `open`, `split`, `run`, and `title` come before the text and the command, and `--` ends the options.

`list` prints one line per tab of every window, with fields separated by tabs: the tab id, the window number counted from 1, the tab number in its window counted from 1, `1` for the active tab of its window or `0`, `1` while a command runs in the tab or `0`, the working directory the shell reported with OSC 7 or nothing, the title, `1` for every tab of the window that has the focus or had it last or `0`, the rows the tab shows as `FIRST-LAST/TOTAL` counted from 1 at the oldest row of the scrollback, and the whole seconds since the user selected text in the tab or nothing. The tab with `1` in both the fourth and the eighth field is the one the user looks at, and `LAST` is less than `TOTAL` while the user has scrolled back by a row or more. A command runs while the foreground process group of the terminal is not the shell, so a program such as `vim` counts without shell integration, and with shell integration also from `OSC 133 ; C` to the next `OSC 133 ; D` or `OSC 133 ; A`. A tab whose shell has exited and that stays open shows `0` there.

A tab can be split into panes, each with a shell and an id of its own. `list` prints one line per pane, with the same window number and tab number, and only the pane with the focus in the active tab has `1` in the fourth field. Every command that takes the id of a tab takes the id of a pane and works on that pane alone.

`stats` prints what the running Dartel and the programs in its tabs cost, as a few lines for every second until it is stopped, so run it in the background with its output in a file, or with a time limit, and use it to find out why the terminal or a tab is slow. Each line starts with the time in UTC, and a name that ends in `_max` gives the longest single run in that second.

- `dartel` has the `cpu` and `memory` of Dartel and `busy`, the time that the thread of the windows worked. Close to 1000 ms means that keys and frames wait for it.
- `window=N` has `frames`, the time `compose` to lay them out, and the time `draw` to hand them to the GPU with the wait for the display. After a key was typed, `answer_max` is the longest wait for the output of a program and `echo_max` the longest time from that output to its frame, so a high `answer_max` with a low `echo_max` means that the program is slow and not Dartel.
- `tab=ID` has the `reads` and the `output` of a tab or pane, the time `parse` that Dartel took to read it, and the `cpu`, `memory`, and busiest program `top` of the programs in it. A tab of `connect` has no values of programs.
- `others` has the `cpu`, `memory`, and `top` of every other program of the computer, with the programs in `mux` among them.

`cpu` is 100% for one core in full use. The line `the window did not answer` stands in place of the values when the windows gave no answer for 10 seconds.

`read ID` prints the last lines of the tab, as many as the screen has, without blank lines at the bottom. `--lines N` prints the last `N` rows, reaching into the scrollback, and a wrapped line is printed without a break. `--output` prints the output of the last command instead and fails when the tab has none. It needs shell integration.

`read ID --since POSITION` prints only what is new since an earlier read, so use it whenever you read the same tab again, such as a server, a log, or a long build. `read ID --position`, also with `--lines N`, prints the position of the tab, a number, on the first line and the text after it. `--since` with that number prints the next position on the first line, and then the text from the first line that was written or changed after the earlier read to the last line with text. Pass each new position to the next `--since`.

- When nothing is new, the position is the only line.
- A line that was not finished at the earlier read, such as a prompt or a progress bar, is printed again as a whole once it has changed.
- `--since 0` prints everything the tab still holds.
- When new lines left the scrollback before this read, `dartel: warning: lines written after that position left the scrollback before this read` appears on standard error, the lines that are left are printed, and the exit status is 0.
- A position holds for its tab alone, and a number that the tab has not printed yet exits with status 1.

`history ID` prints one line per command that ran in the tab, the oldest first, with fields separated by tabs: the number of the command, the time when it started in UTC, such as `2026-12-22T01:20:30Z`, how long it ran in seconds, such as `12.345`, or how long it has run so far, its exit code or nothing while it runs and when the shell reported none, `1` while it runs or `0`, and the command line or nothing when it is unknown. Use it to see what the user ran before, which command failed, and how long a build took. Numbers count from 1 in each tab and never change, and the tab keeps the last 1000 commands. The list needs shell integration and is empty without it. In bash, the command line is the text on the screen after the prompt, so a command of several lines holds the `>` of the later prompts.

`read ID --command N` prints the output of the command with the number `N` in `history`, up to now while it runs, and nothing when the command printed nothing. It fails with status 1 when the first line of that output has left the scrollback or was cleared from the screen, as with `clear`, and when `history` has no such number.

`read ID --visible` prints the rows the tab shows at its scroll position, without blank rows at the bottom, so it prints what the user sees also while the user has scrolled back.

`read --selection` prints only the text the user selected last in any tab, and `read ID --selection` the text selected in that tab. Run it first when the user refers to something in the terminal without quoting it, such as "fix this". The text is copied when the selection ends, so later output and typing do not change it, and it stays until the user selects other text in that tab or clicks in its text without selecting any. The last field of `list` tells how old it is, so check it when the text does not fit the request. The command fails with status 1 when no text is selected, and then `read ID --visible` of the tab the user looks at is the next place to look. When you run inside Dartel yourself, that tab can be your own, `DARTEL_SESSION`.

`read ID --json` prints the screen as one line of JSON. Use it when the plain text does not show what matters, such as the selected item of a menu, the position of the cursor, or whether a full-screen program runs. Lines and columns are counted from 1, and a wide character takes two columns.

- `lines` and `columns` are the size of the screen, and `alternate_screen` is `true` while a full-screen program such as `vim` shows its own screen.
- `cursor` has `line`, `column`, and `visible`, which is `false` while the program hides the cursor.
- `rows` lists the rows that hold text, each with `line`, `text`, and `runs`.
- `runs` lists the parts of the row that have a color or an attribute, each with the `column` where it starts and its `text`. `foreground` and `background` are there when they are not the default color, as the number of a palette color from 0 to 255 or as a string such as `"#ff8700"`. `bold`, `dim`, `italic`, `underline`, `blink`, `reverse`, `hidden`, and `strikethrough` are `true` when they are on and left out otherwise.

`screenshot ID FILE` saves the tab to `FILE` as a PNG image, drawn as its window draws it, and prints nothing. Use it to look at what no text shows, such as the colors as they appear, the gaps between box drawing characters, the width of a glyph, or an image that a program drew, and use `read` for the words, which costs far less than looking at an image. A file that exists is replaced. The image holds the text area with the padding around it, at the place that the tab is scrolled to, with the selection and the cursor, which is an outline unless the keys of the user go to that tab. In a split tab, it holds the pane `ID` alone, without the borders. The tab bar, a prompt, menus, and the magenta line of `send` are left out. It works for a tab that is not the active one and changes nothing in the window. A program that redraws its screen with synchronized updates is caught between two of them.

`send ID TEXT...` types the words, joined by single spaces, into the tab byte for byte, as if typed on the keyboard. `--enter` adds a carriage return, which runs the command line in a shell. Control characters go in as they are. It fails for a tab whose shell has exited. From the first `send` or `run` on, and after `open` or `split` with a `COMMAND`, a magenta line along the top of the tab shows the user that the tab was typed into through the socket.

`send ID --keys KEY...` presses keys instead, one per word, such as `ctrl+c`, `up`, `shift+tab`, or `f5`. Use it for every key that is not text, because the bytes of a key depend on the mode of the program in the tab, and Dartel picks them for that mode. A name is one character of a US keyboard, or `up`, `down`, `left`, `right`, `pageup`, `pagedown`, `home`, `end`, `enter`, `tab`, `escape`, `space`, `backspace`, `delete`, `insert`, or `f1` to `f12`, after any of `cmd+`, `ctrl+`, `shift+`, and `alt+`. Case makes no difference, except that a capital letter alone, such as `G`, is `shift+g`. An unknown name fails, and so does a key such as `cmd+k` or `ctrl+1` while the program has not turned on the kitty keyboard protocol, and then no key is pressed at all. Send `escape` in a call of its own, because many programs read an escape right before another key as that key with Alt. `--enter` presses Enter after the keys.

`send ID --paste TEXT...` pastes the text. Use it for text with more than one line. A program that has turned on bracketed paste, as zsh, bash, and fish do at their prompts and most programs with a text field do, gets it as one paste and runs none of its lines, and `--enter` presses Enter after it. Any other program, such as `sh`, gets each line break as a carriage return and runs every line. The question that the setting `paste.confirm` asks before a paste in the window never stops `send`.

`open` opens a tab and prints its id. The tab opens in the window that holds the tab named by `DARTEL_SESSION`, and otherwise in the window that had the focus last. Without `--background`, the new tab becomes the active tab, and the keys that the user is typing go to it from then on. `--background` opens the tab after the last tab and keeps the active tab, so pass it unless the user asked to be taken to the new tab. `--cwd DIR` starts it in `DIR`. A `COMMAND` is typed into the new tab with a carriage return as soon as it starts.

`split ID` splits a tab into two panes, so both show at once, and prints the id of the new pane. In a tab that is split already, `ID` names the pane to split. The new pane takes the right half, or the lower half with `--below`. Without `--background`, it gets the focus of its tab, and the keys that the user is typing in that tab go to it from then on, so pass `--background` unless the user asked for the focus to move. It starts in the directory of the pane that is split, or in `DIR` with `--cwd DIR`, and a `COMMAND` is typed into it as `open` does. It fails when one of the two panes would have less than 10 columns or 3 lines, so use `open` then. A split makes the pane of the user smaller, so use it when the user wants to watch something next to their work, such as a server or a log, and `open --background` for work of your own.

`run ID COMMAND...` types the command at the prompt of the shell in the tab, waits until it ends, and prints its output on standard output. It exits with the exit status of the command, and one line on standard error, such as `dartel: exit status 0 after 1.234 s`, gives the status and the duration. Use it for every command in another tab that ends on its own, instead of `send`, `wait`, and `read --output`, because the output is only that of this command, also when the user runs another one right after it. The words are joined by single spaces and read by the shell in the tab, so put a command with `$`, quotes, `|`, or `&&` in single quotes. A command can have several lines.

- It needs shell integration in the tab. It fails with status 125 and types nothing while a command runs in the tab, while the input line holds text, which may be something the user is typing, and in a tab that shows no prompt with shell integration. Open a tab of your own with `open --background` then. A shell that is still starting gets 5 seconds to show its prompt, so `run` can follow `open` at once.
- `run` in the tab of `DARTEL_SESSION`, the one you run in yourself, always fails, because your own command runs there.
- `--timeout SECONDS` stops waiting, prints the output so far, and exits with status 124. The command keeps running in the tab, so follow it with `wait` and `read`, or stop it with `send ID --keys ctrl+c`.
- Without `--timeout`, a command that never ends, such as a server or an editor, holds `run`. Start it with `open --background -- COMMAND` instead.
- When a program asks a question, such as a password, `run` waits for the answer in the tab. What a full-screen program such as `vim` draws is not part of the output.
- When the start of the output has left the scrollback, the line on standard error says so, and only the rest is printed. `read ID --output` then prints the output of the last command from its first line, until the next command starts in the tab.

`wait ID` waits until no command runs in the tab and prints the exit code the shell reported for the last command, or nothing when it reported none. It exits with status 0 when the command ended and with 2 when `--timeout SECONDS` passed first. A command runs by the same rule as in `list`, so without shell integration it waits for a program such as `vim` to exit and prints nothing. A program that keeps the terminal, such as a shell started inside the tab or `ssh`, holds such a `wait` until that program exits. A `wait` that starts after a `send`, or after an `open` or `split` with a command, before a command ended after that input, waits instead for a command to end after that input, which only shell integration reports, and returns when it ends, even inside a shell started in the tab. Without shell integration, or after input that ends no command, such as text without `--enter`, such a `wait` lasts until its timeout, so give it a `--timeout`. For a tab whose shell has exited and that stays open, it returns at once with the exit status of the shell, or 128 plus the signal that ended it.

Three options end the wait before the command does. Use them for a command that keeps running, such as a server, or that can stop to ask something. They can be given together, and the first one that is met ends the wait, prints its name, `text`, `idle`, or `password`, and exits with status 0. When the command ends before any of them is met, `wait` prints the exit code and exits with status 3, so a server that failed to start does not hold the wait. Give a `--timeout` with them.

- `--text TEXT` waits until `TEXT` is printed, as it is, in the same case and within one line. What was printed after the last `send` or `run`, or after an `open` or `split` with a command, counts, also before `wait` started. Text that an earlier `wait --text` found does not count again, so call `wait` once for each step of a command. Choose a text that the command line does not hold, because without shell integration the echo of the command counts too.
- `--idle SECONDS` waits until no output has come for `SECONDS`. Use it when you do not know what the program prints, such as at the first screen of a full-screen program, and then read the tab. A program that draws a clock or a spinner is never idle.
- `--password` waits until a program reads a password with the echo of the terminal turned off, as `sudo` and `ssh` do. It does not see `sudo` with `pwfeedback` or a program on another machine, such as `sudo` inside `ssh`, so wait for the text of those prompts, and a tab of `connect` refuses the option. Never ask the user for the password and never type one. Tell the user which tab waits for it and what for, bring that tab to the front with `focus` when the user agrees, and then `wait` without the option, because the prompt is still there.

`focus ID` makes the tab the active tab of its window and brings the window to the front, and with the id of a pane that pane gets the focus of its tab. `close ID` closes the tab, or only the pane that `ID` names in a split tab, and the window closes with its last tab. `title ID TEXT...` sets the title that the tab bar shows for the tab, which its panes share, and `title ID` without text clears it. These three print nothing.

`connect HOST` opens a tab on a shell of another machine that runs `dartel serve`, in the window that `open` would choose, and prints its id at once, before the connection is made. Write an IPv6 address as `[ADDR]` or `[ADDR]:PORT`, and without a port the tab uses `remote.port` of the settings, 7422 by default. When the host has detached sessions, the tab lists them and waits for a number key, so read the tab and send the number. A failure, such as a refused key or a host key that changed, shows in the tab, which then ends as a shell that exited with status 1. Closing the tab detaches the session and leaves its shell running on the host.

## Other subcommands

These run in the terminal that runs them and need no control socket.

### icat

```sh
"$DARTEL_BIN" icat FILE...
```

Shows PNG, GIF, JPEG, and WebP files one below the other with the kitty graphics protocol. It reads no reply, so a terminal without the protocol shows nothing. An image wider than the window is scaled to its width, and an animated GIF or WebP plays. A file in another format, or one it cannot read, stops the command with a message and status 1, and the images before it stay on the screen.

### clipboard copy and clipboard paste

```sh
"$DARTEL_BIN" clipboard copy
"$DARTEL_BIN" clipboard paste
```

Both talk to the controlling terminal through OSC 52. `clipboard copy` puts its standard input on the clipboard. The input must be UTF-8 and at most 12582906 bytes. `clipboard paste` writes the clipboard to standard output without a newline after it. In Dartel, paste needs the setting `clipboard.read`, which is off by default, and without an answer for two seconds it fails. Both exit with status 0 on success and 1 otherwise.

### grep

```sh
"$DARTEL_BIN" grep [-i] [-F] [--] PATTERN [PATH...]
```

Searches the files under each `PATH`, or under the current directory, for lines that match the regular expression `PATTERN`, and prints each match as `path:line:text`. Hidden files and the files that `.ignore` and, inside a Git repository, `.gitignore` name are skipped. `-i` ignores case, `-F` takes the pattern as a fixed string, and `--` ends the options. When standard output is a terminal, the path and line number of each match are an OSC 8 `file://` link that a click opens, and in a pipe the output is plain text. The order of files can change from one run to the next, and the lines of one file stay together. It exits with 0 for a match, 1 for none, and 2 for an error.

### find

```sh
"$DARTEL_BIN" find [OPTIONS] [PATTERN] [PATH...]
```

Lists the entries under each `PATH`, or under the current directory, whose name matches the regular expression `PATTERN`, with the options of fd 10.4.2, such as `-e EXT` for an extension, `-t f` or `-t d` for files or directories, `-H` for hidden entries, `-I` to read no ignore file, and `-x COMMAND` to run a command for each result. Without `-H` and `-I`, hidden entries and the paths that `.ignore`, `.fdignore`, and, inside a Git repository, `.gitignore` name are skipped. A pattern with an uppercase letter is case sensitive, and a directory is printed with a trailing `/`. A command line that holds a find primary such as `-name` or `-type` is read as find syntax, as in `"$DARTEL_BIN" find src -type f -name '*.rs'`, and `--` before a word searches for it as a pattern. `--help` prints every option. In fd syntax it exits with 0 when the search finished, also without results, 1 after an error or when `-q` found nothing, and 2 when the options do not parse.

### key

```sh
"$DARTEL_BIN" key
```

Prints the public key of this machine on one line of base64, the form that a line of `authorized-keys.txt` on a host starts with, so the user gives the line to `dartel serve allow` on the host as it is. The key pair lives in `identity.key` in `$XDG_STATE_HOME/dartel` or `~/.local/state/dartel`, and a missing file is created with a new key pair, so every later run prints the same key. It never prints the secret key. A file that cannot be read, parsed, or written exits with status 1.

### serve

```sh
"$DARTEL_BIN" serve
"$DARTEL_BIN" serve stop
"$DARTEL_BIN" serve allow KEY [NAME]
"$DARTEL_BIN" serve install
```

Hosts the shells of this machine for `dartel connect` on a guest. `serve` starts the host in the background, prints one line with the address and port it listens on, `remote.bind` and `remote.port` of the settings, and returns with status 0. The host keeps running after the terminal or the window that started it closes, until `serve stop` or a reboot. When a host already runs for this user, `serve` prints its address and starts no second one. `serve --foreground` runs the same host in this process. `serve stop` stops the host and every shell it started, and says whether one was running. `serve allow` adds the line that `dartel key` printed on the guest to `authorized-keys.txt`, with `NAME` as a comment, and a running host lets the guest in at its next connection without a restart. A key that does not parse exits with status 1. `serve install` starts the host at every login with a LaunchAgent on macOS or a systemd user unit on Linux. A host that cannot start, such as for a port in use, exits with the reason and status 1.

### record and replay

```sh
"$DARTEL_BIN" record FILE [COMMAND...]
"$DARTEL_BIN" replay FILE [--speed N] [--idle SECONDS]
```

`record` starts the shell named by `SHELL`, or `COMMAND` with its arguments, in a pseudo terminal and saves what it prints to `FILE` in the asciicast v2 format. The terminal is in raw mode while it runs, and every key goes to the shell. It exits with the exit status of the shell. An existing `FILE` is never replaced, and the command exits with status 1. It needs a controlling terminal.

`replay` writes the output of a recording to standard output with its pauses. `--speed N` divides every pause by `N`, and `--idle SECONDS` cuts every pause longer than `SECONDS`, so `--idle 0` writes the whole output at once. A file that is not a recording is refused with the line number and status 1.

### mux

```sh
"$DARTEL_BIN" mux [new [NAME]]
"$DARTEL_BIN" mux attach [NAME]
"$DARTEL_BIN" mux list
"$DARTEL_BIN" mux kill NAME
"$DARTEL_BIN" mux open [--name NAME] [--cwd DIR] [COMMAND...]
"$DARTEL_BIN" mux read NAME [--lines N | --output]
"$DARTEL_BIN" mux send NAME [--enter] TEXT...
"$DARTEL_BIN" mux wait NAME [--timeout SECONDS]
```

Runs shells in sessions, like tmux, inside the terminal it runs in, which may be any terminal. `mux` and `mux new` start a session named `NAME`, or the lowest free number, and show it in raw mode until it is detached with Ctrl+B then d or its last shell exits, then print `[detached from session NAME]` or `[session NAME exited]`. The first session starts a server in the background that holds every session of the user and ends with the last one. `mux attach` shows the session named `NAME`, or the most recently used one that no terminal shows, and detaches it from any other terminal. `mux list` prints one line per session, `NAME: N windows`, with ` (attached)` when a terminal shows it, and prints nothing when no session runs. `mux kill` hangs up every shell of the session. Ctrl+B then c opens a window, n and p switch windows, 0 to 9 show the window of that number, % and " split the pane, o and the arrows move between panes, Ctrl or Alt with an arrow moves the border of the pane, x closes a pane, and [ scrolls its history. With the mouse, a click moves to a pane, a drag moves a border, and the wheel scrolls the history. A shell in a session has `DARTEL_MUX` set, and `mux` and `mux attach` exit with status 1 there, as for a name in use, an unknown name, or no controlling terminal.

`mux open`, `mux read`, `mux send`, and `mux wait` drive a session by command alone. They need no terminal, no Dartel window, and no control socket, so they work in a script, over ssh, and on a machine without a screen, and also inside a shell of a session. They act on the active pane of the window shown, and the user can watch or take over the session at any time with `mux attach NAME`. On a machine without Dartel, `cargo install dartel-mux` installs the same commands as `dartel-mux open`, `dartel-mux read`, `dartel-mux send`, and `dartel-mux wait`.

- `mux open` starts a session of 80 columns and 23 lines that no terminal shows, and prints its name. `COMMAND` is typed into its shell with a carriage return as soon as the shell starts. The shell keeps running after `COMMAND` ends, so end the session with `mux kill NAME` when it is no longer needed.
- `mux read NAME` prints the last lines of the pane, as many as its screen has, without blank lines at the bottom. `--lines N` prints the last `N` rows, reaching into the history, and `--output` prints the output of the last command, which needs shell integration.
- `mux send NAME TEXT...` types the words, joined by single spaces, byte for byte, and `--enter` adds a carriage return. Ctrl+B goes to the shell and runs no command of the multiplexer.
- `mux wait NAME` waits until no command runs in the pane and prints the exit code that the shell reported, or nothing when it reported none. It exits with status 0 when the command ended and with 2 when `--timeout SECONDS` passed first. After a `mux send` or a `mux open` with a command it waits for the end of that command, also without shell integration, and then it prints no exit code. A program that keeps the terminal, such as `vim` or `ssh`, holds it until that program exits. With shell integration, input that ends no command, such as text without `--enter`, holds it until its timeout, so give it a `--timeout`. When the shell exits, it prints the exit status of the shell, or 128 plus the signal that ended it.
- Options come before the text and the command, and `--` ends them. A wrong argument, an unknown name, and a name in use print one line on standard error and exit with status 1.

### show-key

```sh
"$DARTEL_BIN" show-key [--kitty]
```

Prints the bytes that the terminal sends for each key press, one line per read, until Ctrl+C or Ctrl+D. `--kitty` reports every key in the `CSI u` form of the kitty keyboard protocol. When standard input is not a terminal, it exits with status 1.

### config save and config load

```sh
"$DARTEL_BIN" config save [FILE]
"$DARTEL_BIN" config load [FILE]
```

`config save` writes the settings in use to a TOML file, and `config load` reads a TOML file, keeps the result for every later start, and applies it at once to every window of every running Dartel. `FILE` defaults to `$XDG_CONFIG_HOME/dartel/dartel.toml` or `~/.config/dartel/dartel.toml`. A load is refused for an unknown key, a wrong type, a value outside its range, an empty font family, a font named twice in `font.fallback`, a feature named twice in `font.features`, a host name used twice or an address that `connect` refuses in `remote.hosts`, or a shortcut of a typing key without `cmd`, `ctrl`, or `alt`. It then prints every error of the file with its line number, and the closest known name for a misspelled one, exits with status 1, and keeps the settings as they were. A load that succeeds still prints a line starting with `dartel: warning:` on standard error for a color with an alpha channel other than `FF`, low contrast of the foreground or the cursor on the background, a font that is not installed, with the closest installed family, a feature in `font.features` that the font does not have, and each key changed in the settings window since the last load or save that the load gives another value, with the value in use and the value after the load. Warnings do not change the exit status. Both commands clear the record of changes made in the settings window. When `config save` cannot keep the cleared record, it still writes the TOML file, prints `dartel: warning: settings were not kept:` with the reason, leaves the record as it was, and exits with status 0.

### shell

```sh
"$DARTEL_BIN" shell zsh
"$DARTEL_BIN" shell bash
"$DARTEL_BIN" shell fish
```

Prints the shell integration script for zsh, bash, or fish. The script marks prompts, commands, and their exit codes with OSC 133 and reports the working directory with OSC 7. `run`, `read --output`, `history`, and `read --command` need it, and `wait` needs it for exit codes and for the end of a command after `send`, `open`, or `split`. The user adds one line to the startup file of the shell, such as `[[ -n $DARTEL_BIN ]] && eval "$("$DARTEL_BIN" shell zsh)"` in `~/.zshrc`.

## Recipes

Run a command in another tab and collect its output:

```sh
id=$("$DARTEL_BIN" open --background --cwd "$PWD")
"$DARTEL_BIN" run "$id" --timeout 600 make test
"$DARTEL_BIN" run "$id" 'git status --short | wc -l'
```

The exit status of `run` is that of the command. Without shell integration in the new tab, `run` fails with status 125, so type the command with `send "$id" --enter` and read the screen with `read "$id" --lines 100` instead.

`read --output` prints an output from its first line even when it is longer than the scrollback, so take the part that matters from a long one, such as its first lines or its first errors with their line numbers, instead of printing all of it:

```sh
"$DARTEL_BIN" read "$id" --output | head -n 50
"$DARTEL_BIN" read "$id" --output | awk '/error/ { print NR ": " $0 }' | head -n 20
```

An output longer than the scrollback can be read only while its command is the last one of the tab, so read it before the next command starts or the tab or pane closes. Of an output of more than 16 MiB, `read --output` prints the first 16 MiB and the lines that the scrollback still holds, with the line `[dartel: lines after the first 16 MiB left out]` between them when lines are missing there.

Read what a tab shows:

```sh
"$DARTEL_BIN" list
"$DARTEL_BIN" read 3 --lines 50
```

List the last ten commands of a tab, then read the output of the last one that failed:

```sh
"$DARTEL_BIN" history 3 | tail -n 10
"$DARTEL_BIN" read 3 --command "$("$DARTEL_BIN" history 3 | awk -F '\t' '$4 != "" && $4 != 0 { n = $1 } END { print n }')"
```

Read what the user means by "this": the selected text, then the tab it is in and the rows that tab shows. The `awk` line prints the id of the tab whose text was selected last:

```sh
"$DARTEL_BIN" read --selection
"$DARTEL_BIN" list | awk -F '\t' '$10 != "" { print $10 "\t" $1 }' | sort -n | head -n 1 | cut -f 2
"$DARTEL_BIN" read 3 --visible
```

Read the tab the user looks at when no text is selected:

```sh
"$DARTEL_BIN" read "$("$DARTEL_BIN" list | awk -F '\t' '$4 == 1 && $8 == 1 { print $1 }')" --visible
```

Start a server and go on once it is ready. An exit status of 3 means that it ended first, and 2 that the text did not come in time, so read the tab in both cases:

```sh
id=$("$DARTEL_BIN" open --background --cwd "$PWD" -- npm run dev)
"$DARTEL_BIN" wait "$id" --text 'Local:' --timeout 60
"$DARTEL_BIN" read "$id" --lines 50
```

Show the user a log below the shell you run in, and close that pane again later:

```sh
id=$("$DARTEL_BIN" split "$DARTEL_SESSION" --below --background -- tail -f server.log)
"$DARTEL_BIN" close "$id"
```

Run a command that may ask for a password. When `wait` prints `password`, tell the user to type it in that tab, and run the second `wait` to get the exit code:

```sh
id=$("$DARTEL_BIN" open --background -- sudo make install)
"$DARTEL_BIN" wait "$id" --password --timeout 600
"$DARTEL_BIN" wait "$id" --timeout 600
```

Watch a log and read only its new lines each time. The first line of each read, here `1`, is the position for the next one:

```sh
id=$("$DARTEL_BIN" open --background --cwd "$PWD" -- tail -f server.log)
"$DARTEL_BIN" read "$id" --since 0
"$DARTEL_BIN" read "$id" --since 1
```

Find the selected item of a menu that marks it with reverse video. When nothing is printed, compare the `foreground` and `background` of the runs instead:

```sh
"$DARTEL_BIN" read 3 --json | jq -r '.rows[].runs[] | select(.reverse).text'
```

Look at the colors and the borders of a full-screen program that you work on. Read the file as an image afterwards:

```sh
"$DARTEL_BIN" screenshot 3 "${TMPDIR:-/tmp}/tab.png"
```

Answer a question of the program in a tab, and wait until its command ends:

```sh
"$DARTEL_BIN" send 3 --enter yes
"$DARTEL_BIN" wait 3 --timeout 60
```

Stop a command, choose the third item of a menu, or leave `vim`:

```sh
"$DARTEL_BIN" send 3 --keys ctrl+c
"$DARTEL_BIN" send 3 --keys down down enter
"$DARTEL_BIN" send 3 --keys escape
"$DARTEL_BIN" send 3 --enter ':q'
```

Give a program several lines at once:

```sh
"$DARTEL_BIN" send 3 --paste --enter "$(cat prompt.txt)"
```

Run a command without a window or a terminal, such as over ssh or on a machine in the cloud:

```sh
name=$("$DARTEL_BIN" mux open --cwd "$PWD" -- make test)
"$DARTEL_BIN" mux wait "$name" --timeout 600
"$DARTEL_BIN" mux read "$name" --lines 100
"$DARTEL_BIN" mux send "$name" --enter 'git status --short'
"$DARTEL_BIN" mux wait "$name" --timeout 60
"$DARTEL_BIN" mux read "$name"
"$DARTEL_BIN" mux kill "$name"
```

Without shell integration in the session, `mux wait` prints no exit code, so let the shell print it, as in `mux open -- 'make test; echo "exit $?"'`, and read it from the text.

Label a tab and bring it to the front:

```sh
"$DARTEL_BIN" title 3 dev server
"$DARTEL_BIN" focus 3
```

Show an image in the current terminal:

```sh
"$DARTEL_BIN" icat diagram.png
```

Copy text to the user's clipboard:

```sh
printf '%s' "$text" | "$DARTEL_BIN" clipboard copy
```
