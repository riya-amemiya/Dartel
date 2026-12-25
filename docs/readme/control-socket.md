# Control socket

Programs such as coding agents can list the tabs, log what Dartel and the programs in its tabs cost, read their text, save them as images, type into them, open new ones, split them into panes, run a command in them and get its output, wait for their commands, list the commands that ran in them, bring them to the front, close them, and name them, from a shell inside Dartel or from anywhere else on the machine. The `list`, `stats`, `read`, `history`, `screenshot`, `send`, `open`, `split`, `run`, `wait`, `focus`, `close`, `title`, and `connect` subcommands of `dartel` talk to the running Dartel through a Unix domain socket. The socket is closed by default. Turn on Control socket under General in the settings window, or load a settings file with this table:

```toml
[control]
enabled = true
scope = "all"
```

A change in the settings window or a load opens or closes the socket in the running Dartel at once.

While the socket is open, any program that runs as your user can use it. `scope`, Socket access under General in the settings window, says what the socket allows:

| `control.scope` | `list`, `stats`, `read`, `history`, `screenshot`, `wait` | `send`, `split`, `run`, `focus`, `close`, `title` | `open`, `connect` |
| --- | --- | --- | --- |
| `"read"` | Every tab | Refused | Refused |
| `"opened"` | The tabs opened through the socket | The tabs opened through the socket | Allowed |
| `"all"`, the default | Every tab | Every tab | Allowed |

A tab counts as opened through the socket when `dartel open` or `dartel connect` opened it, whoever types into it later, and until it closes. Each [pane](tabs-and-windows.md#panes) of a split tab counts for itself, so a pane that `dartel split` opened counts, and a pane that you split off from it does not. With `"opened"`, `dartel list` and `dartel stats` print only those tabs, and `dartel read --selection` without an id finds text selected in those tabs alone. With `"all"`, a program can type commands into every shell you have open, so turn the socket off when you do not use it. A change applies at once, to every later command, and a `wait` that has started goes on. A refused command prints the setting that refuses it and exits with status 1:

```console
$ dartel send 3 --enter make
dartel: the setting control.scope is "opened", and tab 3 was not opened through the control socket
```

The setting keeps an agent to the tabs that you gave it, also when text that it reads tells it to type somewhere else. It is no wall against a program that runs as your user and means harm, because such a program can change the settings of Dartel.

A tab that got text or keys through the socket, by `dartel send`, by `dartel run`, or by `dartel open` or `dartel split` with a command, has a line in `colors.normal.magenta` along its top edge in the tab bar, or along the top of the window while the window has one tab. The line stays until the tab closes, and in a split tab until the pane that got the text closes.

- Dartel listens on `control-PID.sock` in the directory of the kept settings, `$XDG_STATE_HOME/dartel` or `~/.local/state/dartel`, where `PID` is the process id of Dartel. The socket file has mode 0600, and the directory is created with mode 0700 when it is missing. A file left at the same path is replaced, and the file is removed when the socket closes and when Dartel exits.
- macOS allows 104 bytes in the path of a socket and Linux 108, so a long `XDG_STATE_HOME` keeps the socket from opening, and the error names the path.
- A shell that Dartel starts has `DARTEL_SESSION` set to the id of its tab, or of its pane in a split tab. While the socket is open, it also has `DARTEL_SOCKET` set to the path of the socket. A shell that started before the socket opened has no `DARTEL_SOCKET`.
- The subcommands find the socket through `--socket PATH`, then `DARTEL_SOCKET`, and otherwise take the only `control-*.sock` in the directory above. With none or several there, they stop and ask for `DARTEL_SOCKET`.
- An unknown id, a closed tab, a command that `control.scope` refuses, a closed socket, and a malformed request print one line on standard error and exit with status 1, or 125 for `run`.

```sh
dartel list
dartel stats
dartel read ID [--lines N] [--position]
dartel read ID --since POSITION
dartel read ID [--output | --command N | --json | --visible]
dartel read [ID] --selection
dartel history ID
dartel screenshot ID FILE
dartel send ID [--keys | --paste] [--enter] TEXT...
dartel open [--background] [--cwd DIR] [COMMAND...]
dartel split ID [--below] [--background] [--cwd DIR] [COMMAND...]
dartel run ID [--timeout SECONDS] COMMAND...
dartel wait ID [--text TEXT] [--idle SECONDS] [--password] [--timeout SECONDS]
dartel focus ID
dartel close ID
dartel title ID [TEXT...]
dartel connect HOST[:PORT]
```

Each of them also takes `--socket PATH`. Options of `send`, `open`, `split`, `run`, and `title` come before the text and the command, and `--` ends the options.

For Claude Code, the Export button of Claude Code skill under General in the settings window writes a skill that describes these subcommands and the others of `dartel`. See [Settings](settings.md).

Dartel puts no `dartel` command on `PATH`. On macOS the executable is `Dartel.app/Contents/MacOS/dartel`, and a shell that Dartel starts has its absolute path in `DARTEL_BIN`. With fish set up by Home Manager, this `programs.fish.interactiveShellInit` loads the shell integration and, only in a shell that Dartel started, defines a `dartel` function that runs the executable with its arguments:

```nix
interactiveShellInit = ''
  test -n "$DARTEL_BIN"; and "$DARTEL_BIN" shell fish | source
  if test -n "$DARTEL_BIN"
      function dartel
          "$DARTEL_BIN" $argv
      end
  end
'';
```

`dartel list` prints one line per tab of every window. The fields are separated by tabs: the id of the tab, the number of its window counted from 1 in the order the windows opened, the number of the tab counted from 1 in its window, `1` for the active tab of its window and `0` otherwise, `1` while a command runs in the tab and `0` otherwise, the working directory that the shell reported with OSC 7 or nothing, the title, which is the one set with `dartel title` while there is one and the one the shell set otherwise, `1` for every tab of the window that has the focus, or that had it last while another program has it, and `0` otherwise, the rows that the tab shows, and the whole seconds since text was selected in the tab, or nothing. The rows are written as `FIRST-LAST/TOTAL` and counted from 1 at the oldest row of the scrollback, so `LAST` is less than `TOTAL` while the tab is scrolled back by a row or more. A row that the tab shows only in part counts too. The tab with `1` in the fourth and the eighth field is the one in use. Control characters in the directory and the title become spaces. A command runs by the rule of the blue dot of a tab in [Tabs and windows](tabs-and-windows.md): while the foreground process group of the terminal is not the shell, so a program such as `vim` counts without shell integration, and with [shell integration](shell-integration.md) also from `OSC 133 ; C` to the next `OSC 133 ; D` or `OSC 133 ; A`. A tab whose shell has exited and that stays open, as `shell.hold` in the [settings](settings.md) decides, is listed with `0` in the fifth field.

```console
$ dartel list
0	1	1	0	0	/Users/me/src/app		1	1-50/50	
3	1	2	1	1	/Users/me/src/app	make test	1	101-150/900	4
```

A tab that is split into [panes](tabs-and-windows.md#panes) has one line per pane, with the same window number and tab number. Every pane has an id of its own, and each command below that takes the id of a tab takes the id of a pane and works on that pane alone. The fourth field is `1` only for the pane that has the focus in the active tab, so one line still has `1` in the fourth and the eighth field. Here the tab 2 has two panes:

```console
$ dartel list
0	1	1	0	0	/Users/me/src/app		1	1-50/50	
3	1	2	1	1	/Users/me/src/app	make test	1	101-150/900	4
5	1	2	0	1	/Users/me/src/app	npm run dev	1	1-50/50	
```

`dartel stats` prints what the running Dartel and the programs in its tabs cost, as a few lines for every second until you stop it with Ctrl+C. Send the lines to a file while something feels slow, and look afterwards at what was busy at that time:

```sh
dartel stats > load.log
```

```console
$ dartel stats
2026-12-25T07:20:31Z dartel cpu=31.4% memory=312MB busy=196.2ms busy_max=11.8ms
2026-12-25T07:20:31Z window=1 frames=58 compose=48.7ms compose_max=2.1ms draw=121.0ms draw_max=9.6ms answer_max=34.9ms echo_max=6.2ms
2026-12-25T07:20:31Z tab=0 window=1 reads=61 output=184.3KB parse=9.9ms parse_max=0.8ms cpu=102.5% memory=841MB top=97.3% claude
2026-12-25T07:20:31Z tab=3 window=1 reads=44 output=96.0KB parse=5.1ms parse_max=0.6ms cpu=64.0% memory=790MB top=61.8% claude
2026-12-25T07:20:31Z others cpu=88.2% memory=9120MB top=41.5% WindowServer
```

Each line starts with the time in UTC and names what it is about. The values are those of the last second, and a name that ends in `_max` gives the longest single run in it.

| Line | Values |
| --- | --- |
| `dartel` | `cpu` and `memory` of the process of Dartel. `busy` is the time that the thread of the windows worked. Close to 1000 ms means that keys and frames wait for that thread. |
| `window=N` | `N` is the number of the window in `dartel list`. `frames` counts the frames drawn, `compose` is the time to lay them out, and `draw` is the time to hand them to the GPU, with the wait for the display. After you typed a key in that second, `answer_max` is the longest wait for the output of a program after a key, and `echo_max` the longest time from that output to its frame. |
| `tab=ID` | One line for each tab, or for each pane of a split tab. `reads` and `output` count what its programs printed, and `parse` is the time that Dartel took to read it. `cpu`, `memory`, and `top` are about the shell of the tab and every program started from it. |
| `others` | `cpu`, `memory`, and `top` of every other program of the computer. |

- `cpu` is 100% for one core in full use. `memory` adds up the resident memory of the processes, so memory that they share counts more than once. `top` is the program that used the most CPU, with its share.
- A high `answer_max` with a low `echo_max` means that the program took the time, and a high `echo_max`, `compose_max`, or `draw_max` means that Dartel did. A key that a program answers with nothing, as a password prompt does, counts until the next output of the tab.
- A program that starts and ends between two lines is not counted. A tab opened with `dartel connect` has no `cpu`, `memory`, and `top`, because its programs run on the other machine, and the programs inside [`dartel mux`](mux.md) count as `others`, because its server runs them.
- When the windows do not answer for 10 seconds, the line `the window did not answer` stands in place of the values.
- Dartel measures its own work only while `dartel stats` runs. On macOS it runs `/bin/ps` once a second for the values of the processes, and on Linux it reads `/proc`. Several `dartel stats` can run at the same time.
- `dartel stats` ends with status 0 when Dartel or the socket closes.

`dartel read ID` prints the last lines of the tab, as many as the screen has, and `--lines N` prints the last `N` lines, reaching into the scrollback. Blank lines at the bottom of the screen are left out. `N` counts rows, and a line that wraps onto the next row is printed without a break. `--output` prints the output of the last command instead, as the copy output shortcut copies it while the view is at the bottom, and fails when the tab has none. It needs [shell integration](shell-integration.md).

The output of the last command can be read from its first line even when that line has left the scrollback. While the control socket is open, Dartel keeps the first 16 MiB of that output for each tab, or for each pane of a split tab, including its color and cursor sequences, and `--output` prints the text of them as the tab showed it. Of a longer output, the lines after the first 16 MiB are printed as far as the scrollback holds them. When some of them are missing, the line `[dartel: lines after the first 16 MiB left out]` stands in their place. A command that was already running when the socket opened can be read only while its first line is still in the scrollback.

An output can hold secrets such as tokens. The kept output is written to a file in the directory of the kept settings with mode 0600, and Dartel removes the name of the file as soon as it has created it, so no other program finds it there and the system frees its space when Dartel closes it. That happens when the next command starts in the tab or pane, when that tab or pane closes, when the control socket closes, and when Dartel exits or crashes. An output of less than 1 MiB stays in memory. When the file cannot be written, `--output` fails for that command and prints the reason.

```sh
dartel read 3 --output | head -n 50
```

```console
$ dartel read 3 --lines 2
ok 41 tests
/Users/me/src/app %
```

`dartel read ID --position` prints the position of the tab, a number, on a line of its own before the text, and `--lines N` can go with it. `dartel read ID --since POSITION` prints the next position on the first line, and then only the text from the first line that was written or changed after `POSITION` to the last line with text. A program that watches a log or a server passes each position to the next read, and reads no finished line twice.

```console
$ dartel read 3 --lines 2 --position
41
GET /index.html 200
GET /app.js 200
$ dartel read 3 --since 41
42
GET /missing.png 404
$ dartel read 3 --since 42
43
```

- A line that was not finished at `POSITION`, such as a prompt or a progress bar, is printed again as a whole once it has changed.
- Position 0 stands before all output of the tab, so `--since 0` prints everything that the tab still holds.
- When lines written after `POSITION` left the scrollback before the read, `dartel` prints the lines that are left, warns on standard error, and exits with status 0. `scrollback.lines` of the [settings](settings.md) is the number of lines that the scrollback keeps.
- Several programs can read the same tab, each with its own position. Positions stay valid through a resize of the window, a cleared screen, and a reset of the terminal.
- While a full-screen program such as `vim` shows its own screen, the changed lines of that screen follow the new lines of the shell.
- A position holds for its tab alone, and a number that the tab has not printed yet fails with status 1.

`dartel history ID` prints one line per command that ran in the tab, the oldest first, with fields separated by tabs:

1. The number of the command, counted from 1 in its tab
2. The time when it started, in UTC
3. How long it ran in seconds, or how long it has run so far
4. Its exit code, or nothing while it runs and when the shell reported none
5. `1` while it runs and `0` otherwise
6. The command line, or nothing when it is unknown

```console
$ dartel history 3
1	2026-12-22T01:20:30Z	0.014	0	0	git status --short
2	2026-12-22T01:21:02Z	41.870	101	0	cargo test
3	2026-12-22T01:23:45Z	12.305		1	npm run dev
$ dartel read 3 --command 2
error[E0425]: cannot find value `cout` in this scope
```

The tab keeps its last 1,000 commands, and a command keeps its number when older ones are dropped. The list stays after `clear` and a reset of the terminal, and a tab of `dartel connect` lists the commands that ran in its session before it was attached. The commands come from the `OSC 133` marks of [shell integration](shell-integration.md), so the list is empty without it, and the commands of a full-screen program such as `vim` or `tmux` are not in it. Control characters in the command line, such as the line breaks of a command of several lines, become spaces. In bash, the command line is the text that the screen shows after the prompt, so a command of several lines also holds the `>` of its later prompts.

`dartel read ID --command N` prints the output of the command with the number `N` in that list, up to now while the command runs. It reads the output from the scrollback, so it fails when the first line of the output has left the scrollback, whose size is `scrollback.lines` in the [settings](settings.md), or was cleared from the screen.

`dartel read ID --visible` prints the rows that the tab shows, which are rows of the scrollback while the tab is scrolled back, and leaves out blank rows at the bottom. `dartel read ID --selection` prints only the text selected in the tab, and `dartel read --selection` the text selected last in any tab of any window. So after you select an error, Claude Code with the exported skill can read what "fix this" means.

```console
$ dartel read --selection
error[E0425]: cannot find value `cout` in this scope
```

Dartel copies the text when the selection ends, whether by the mouse, by y or Enter in [copy mode](selection.md), or by a line picked in the command palette, and only while the control socket is open. Output that arrives later, typing, scrolling, and a change of the window size do not change the copy, even when they remove the highlight. It stays until you select other text in that tab or click in its text without selecting any. While text is marked in copy mode, `--selection` prints the marked text, and the last field of `dartel list` is `0`. Without any selected text, `--selection` prints one line on standard error and exits with status 1.

`dartel read ID --json` prints the screen of the tab as one line of JSON, so a program can tell where the cursor is and which item of a menu is selected. It prints the screen that the program in the tab writes to, also while the window shows the scrollback. The output is broken into lines here:

```console
$ dartel read 3 --json
{"lines":24,"columns":80,"alternate_screen":false,
 "cursor":{"line":3,"column":1,"visible":false},
 "rows":[{"line":1,"text":"Pick a framework","runs":[{"column":1,"text":"Pick a framework","bold":true}]},
         {"line":2,"text":"  React","runs":[]},
         {"line":3,"text":"> Svelte","runs":[{"column":1,"text":"> Svelte","foreground":6,"reverse":true}]}]}
```

| Field | Value |
| --- | --- |
| `lines`, `columns` | The size of the screen |
| `alternate_screen` | `true` while a full-screen program such as `vim` shows its own screen |
| `cursor` | `line` and `column` of the cursor, and `visible`, which is `false` while the program hides it |
| `rows` | The rows that hold text, each with its `line`, its `text`, and its `runs` |
| `runs` | The parts of the row that have a color or an attribute, each with the `column` where it starts and its `text` |
| `foreground`, `background` | The color of a run when it is not the default color, as the number of a palette color from 0 to 255 or as a string such as `"#ff8700"` |
| `bold`, `dim`, `italic`, `underline`, `blink`, `reverse`, `hidden`, `strikethrough` | `true` for each attribute of a run, and left out otherwise |

Lines and columns are counted from 1, and a wide character takes two columns. Colored blanks after the last character of a row are left out.

```sh
dartel read 3 --json | jq '.rows[].runs[] | select(.reverse).text'
```

`dartel screenshot ID FILE` saves the tab to `FILE` as a PNG image, drawn as its window draws it, with the same font, size, and colors, so a program that reads images can check the colors, the box drawing characters, and the images of a tab. It prints nothing and replaces a file that exists.

```sh
dartel screenshot 3 tab.png
```

- The image holds the text area of the tab with the padding around it, one pixel for each pixel of the display, so on a Retina display it is twice as wide and as high as the window. It shows the text, the images, the selection, and the cursor, at the place that the tab is scrolled to.
- The cursor is a filled shape in the active tab of the window that has the focus and an outline otherwise, as in the window. It is in the image also while it blinks in the window.
- The tab bar, the line of a tab that got input through the socket, a prompt, the marks of a search, the command palette, and menus are left out.
- In a split tab, the image holds the pane `ID` alone, without the borders, and the cursor is a filled shape only in the pane that has the focus.
- The tab can be in the background, and its window can be covered or on another desktop. No tab comes to the front, and nothing changes on the screen.
- A program that redraws its screen in one synchronized update gets up to 150 ms to finish it, as in the window, so the image does not show half of the update.
- A file that cannot be written and an image that is larger than the GPU can draw fail with status 1.

`dartel send ID TEXT...` types the words, joined by single spaces, into the tab as if they were typed on the keyboard, byte for byte. `--enter` adds a carriage return, which runs the command line in a shell. Control characters go in as they are. A tab whose shell has exited, or whose output is no longer read after a [panic](crash-log.md), takes no text, and `send` fails for it with status 1.

```sh
dartel send 3 --enter 'git status --short'
```

`dartel send ID --keys KEY...` presses keys instead, one for each word. The bytes of a key depend on what the program in the tab has turned on, such as application cursor keys or the kitty keyboard protocol, and Dartel sends the ones that its keyboard would send at that moment. The names are those of the `[keys]` table of the [settings](settings.md): one character of a US keyboard, or `up`, `down`, `left`, `right`, `pageup`, `pagedown`, `home`, `end`, `enter`, `tab`, `escape`, `space`, `backspace`, `delete`, `insert`, or `f1` to `f12`, after any of `cmd+`, `ctrl+`, `shift+`, and `alt+`. Case makes no difference, except that a capital letter alone, such as `G`, is `shift+g`. `--enter` presses Enter after the keys. The keys go to the program and never run a shortcut of Dartel. When a name is unknown, or a key such as `cmd+k` or `ctrl+1` needs the kitty keyboard protocol and the program has not turned it on, `send` fails with status 1 and presses no key at all. Many programs read an escape right before another key as that key with Alt, so press `escape` in a `send` of its own.

```sh
dartel send 3 --keys ctrl+c
dartel send 3 --keys down down enter
```

`dartel send ID --paste TEXT...` pastes the text. A program that has turned on bracketed paste gets it as one paste between the markers, without the escape characters in it, and any other program gets each line break as a carriage return, as with the Paste shortcut. `--enter` presses Enter after the paste. The question of `paste.confirm` is never asked, so a shell without bracketed paste, such as `sh`, runs every line of the text that ends in a line break.

```sh
dartel send 3 --paste --enter "$(cat prompt.txt)"
```

`dartel open` opens a tab and prints its id. The tab opens in the window that holds the tab named by `DARTEL_SESSION`, and otherwise in the window that had the focus last, right of the active tab of that window, and becomes the active tab, as a new tab of the shortcut does. With `--background`, the tab opens after the last tab of that window instead, and the active tab stays active, so the keys that you type still go to it, and its selection and search stay as they were. When the window had one tab, the tab bar appears and takes a line from the text, which clears the selection and moves an open search to its last match, as a resize of the window does. The tab starts in `DIR` with `--cwd DIR`, and otherwise where a new tab of that window would start. A `COMMAND` is typed into the new tab with a carriage return as soon as it starts.

```console
$ dartel open --cwd ~/src/app -- npm run dev
7
$ dartel open --background -- cargo test
8
```

`dartel split ID` splits a tab into two [panes](tabs-and-windows.md#panes) and prints the id of the new pane, which starts a shell of its own. In a tab that is split already, `ID` names the pane to split. The new pane takes the right half of the space, or the lower half with `--below`, and gets the focus of its tab, while the active tab of the window stays. With `--background`, the focus stays on the pane that has it, so the keys that you type still go there. The shell starts in `DIR` with `--cwd DIR`, and otherwise in the directory of the pane that is split. A `COMMAND` is typed into the new pane with a carriage return as soon as it starts. When one of the two panes would have less than 10 columns or 3 lines, `split` opens nothing and fails with status 1. A command in a shell inside Dartel opens a pane next to itself with the id in `DARTEL_SESSION`:

```console
$ dartel split "$DARTEL_SESSION" --below --background -- npm run dev
9
```

`dartel run ID COMMAND...` runs a command in a tab, waits until it ends, and prints its output. The words are joined by single spaces and typed at the prompt of the shell in the tab, so an alias, a `cd`, or a variable works as it does when you type it, and what that shell has to expand needs quotes. `run` exits with the exit status of the command, and one line on standard error gives the status and the duration. It needs [shell integration](shell-integration.md) in the tab.

```console
$ dartel run 3 'cd ~/src/app && ls *.rs | wc -l'
12
dartel: exit status 0 after 0.018 s
```

- `run` types nothing and fails while a command runs in the tab, while the input line holds text, and in a tab that shows no prompt with shell integration. So it never adds to a line that you are typing. A shell that is still starting gets 5 seconds to show its prompt, so a `run` can follow a `dartel open` at once.
- The output is only that of the command, also when you run another command right after it. What a full-screen program such as `vim` draws is not part of it. When the start of the output has left the scrollback, `run` prints the rest, and the line on standard error says so. `dartel read ID --output` then prints the output of the last command from its first line, until the next command starts in the tab.
- `--timeout SECONDS` stops waiting, prints the output so far, and exits with status 124. The command keeps running in the tab.
- A command can have several lines, and the shell gets them as one paste. A control character other than a tab and a newline is refused.
- Status 125 means that the command was not typed or did not start, that the shell reported no exit status, or that the socket did not answer. A command can also exit with 124 or 125 itself, and the line on standard error tells them apart.

`dartel wait ID` waits until no command runs in the tab and prints the exit code that the shell reported for the last command, or nothing when it reported none. It returns as soon as the command ends, and up to 100 ms later in a tab without shell integration whose shell does not edit its command line, such as `dash`. It exits with status 0 when the command ended and with 2 when `--timeout SECONDS` passed first. A command runs by the same rule as the running field of `dartel list`, so without shell integration `wait` waits for a program such as `vim` to exit and prints nothing, because only shell integration reports exit codes. A program that keeps the terminal, such as a shell started inside the tab or `ssh`, holds such a `wait` until it exits. A `wait` that starts after a `send`, or after an `open` or `split` with a command, before a command ended after that input, waits instead for a command to end after that input, as shell integration reports it with `OSC 133 ; D`, and then until `OSC 133` shows no command running. So it does not return before the shell has started the command, and it returns when that command ends, even inside a shell started in the tab. Without shell integration, or after input that ends no command, such as an empty line or text without `--enter`, such a `wait` waits until its timeout. For a tab whose shell has exited and that stays open, `wait` returns at once with status 0 and prints the exit status of the shell, or 128 plus the number of the signal that ended it, as `dartel record` does. It prints 1 for a tab whose output is no longer read after a [panic](crash-log.md).

```console
$ dartel wait 3 --timeout 600
0
```

Three options end the wait before the command does, for a command that keeps running, such as a server, or that stops to ask something. They can be given together, and the first one that is met ends the wait. `wait` then prints its name and exits with status 0. When the command ends before any of them is met, `wait` prints the exit code and exits with status 3.

| Option | The wait ends when | It prints |
| --- | --- | --- |
| `--text TEXT` | `TEXT` is printed | `text` |
| `--idle SECONDS` | no output has come for `SECONDS`, which can have a fraction | `idle` |
| `--password` | a program reads a password | `password` |

```console
$ dartel open --background -- npm run dev
9
$ dartel wait 9 --text 'Local:' --timeout 60
text
```

- `--text` looks for `TEXT` as it is, in the same case and within one line, which can wrap at the right edge. It counts what was printed after the last `send` or `run`, or after an `open` or `split` with a command, also before `wait` started, so a server that is ready before `wait` runs is not missed. Text that an earlier `wait --text` found does not count again, so several waits can follow the steps of one command. When nothing was sent to the tab, the text has to come after the start of the first such `wait`.
- With [shell integration](shell-integration.md), the command line itself does not count for `--text`. Without it, the echo of the command counts too, so choose a text that the command line does not hold.
- `--text` looks at the screen and the scrollback every 100 ms. Text that is erased, or that leaves the scrollback, between two looks is missed. Text that a program draws again at another place counts again.
- `--idle` counts from the start of the wait, or from the last output when some came after it. A program that draws a clock or a spinner is never idle.
- `--password` sees a program that has turned off the echo of the terminal while it reads a line, as `sudo` and `ssh` do for a password, and the `sudo` of sudo-rs, which shows an asterisk for each key. A program that reads key by key in another way, as `sudo` does with the option `pwfeedback`, looks like an editor, so wait for its prompt with `--text`. The same holds for a program on another machine, such as `sudo` inside `ssh`, which turns off the echo only there, and a tab of `dartel connect` refuses `--password` for that reason.

`dartel focus ID` makes the tab the active tab of its window and asks the system to bring that window to the front. With the id of a pane, that pane gets the focus of its tab. It prints nothing.

```sh
dartel focus 3
```

`dartel close ID` closes the tab as the close shortcut closes the active tab, without the question that the shortcut asks while a command runs, so a running command is killed. With the id of a pane, it closes that pane alone, and its neighbor takes the space. A tab closes with its last pane, and the window with its last tab. It prints nothing.

```sh
dartel close 7
```

`dartel title ID TEXT...` sets the title that the tab bar shows for the tab, with the words joined by single spaces, and the window shows it while the tab is active. Control characters in the text become spaces. The title stays when the shell sets its own, until `dartel title ID` without text clears it and the tab shows the title of the shell again. The panes of a split tab share the title, so the id of any of them names the tab. It prints nothing. A double click on the tab edits the same title in a prompt at the bottom of the window.

```sh
dartel title 3 tests
dartel title 3
```

`dartel connect HOST` opens a tab whose terminal shows a shell on `HOST`, another machine that runs `dartel serve`, and prints its id. The tab opens in the window that `dartel open` would choose, at once, and connects in the background, so `connect` returns before the connection is made. `HOST` is a name or an address, `HOST:PORT` names the port, and an IPv6 address is written as `[ADDR]` or `[ADDR]:PORT`. Without a port the tab reaches `remote.port` of the [settings](settings.md) of the running Dartel, 7422 by default. A port of 0 or above 65535, a host with a space, and a bracket that is not closed are refused with status 1, as is a socket that does not answer.

The connection and its handshake get 10 seconds. The first connection makes the key pair of this machine in `identity.key`, next to the state file, and remembers the key of the host in `known-hosts.txt` there, under the host and the port as they were typed, so `box` and `box:7422` are two entries. A later connection to a host whose key differs from the remembered one is refused before anything is sent, and the tab names both keys. Remove the line of the host from `known-hosts.txt` when it really has a new key.

When the host keeps sessions that no guest is attached to, the tab lists the first nine of them with their titles, numbered from 1, and a last line, 0, for a new shell. A number key chooses, and other keys are ignored. Without such sessions, the tab opens a new shell at once. The size of the window of the guest sets the size of the terminal on the host, and a resize of the window resizes it. Closing the tab detaches the session, and its shell keeps running on the host for the next `dartel connect`. A session has no foreground process on this machine, so the blue dot of the tab, the running field of `dartel list`, `dartel run`, and `dartel wait` follow only the `OSC 133` marks of [shell integration](shell-integration.md) on the host.

A failure, such as a host that cannot be reached, a key that the host does not authorize, a host key that changed, a timeout, or an error that the host sends, is shown inside the tab, and the tab then ends as a tab whose shell exited with status 1, so `shell.hold` decides whether it stays open. When the shell on the host exits, the tab ends with its exit status in the same way.

```console
$ dartel connect devbox
8
$ dartel connect '[fd7a:115c:a1e0::1]:2222'
9
```
