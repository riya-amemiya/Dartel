# Settings

Dartel reads a settings file only when asked. `load` parses a TOML file and keeps the result, and every later start uses the kept result without reading the TOML file again. `save` writes the settings in use to a TOML file, with every key.

```sh
dartel config save [FILE]
dartel config load [FILE]
```

`FILE` defaults to `$XDG_CONFIG_HOME/dartel/dartel.toml`, or `~/.config/dartel/dartel.toml` when the variable is unset. The kept result lives in `$XDG_STATE_HOME/dartel/settings.bin`, or `~/.local/state/dartel/settings.bin`. Both platforms use these paths. A result that an earlier version of Dartel kept, from 0.2.0 on, stays in use after an upgrade, and the first start rewrites it in the form of the running version. A setting that the kept result does not have, or holds in a form that cannot be read, takes the value that keeps Dartel behaving as the earlier version did, which is its default unless the table below says otherwise. A kept result is replaced whole, so a crash while it is written leaves the earlier one. `cell.txt` beside it holds the pixel size of a character cell from the last start, which lets the next start run the shell before the window is ready. It is no setting, and Dartel writes it again when it is missing.

`dartel config load` also reaches every Dartel that is running, whether it runs in one of their tabs or in another terminal, and each of them applies the kept result to all of its windows at once, as a load in a window does. A load from the prompt in a window and a change in the settings window reach every other running Dartel the same way. Each running Dartel listens on a socket of its own, `reload-PID.sock` in the directory of the kept result, where `PID` is its process id. Only the user can read and write the socket and the directory, which Dartel creates when it is missing. The command, or the Dartel that kept a load or a change, connects to every such socket other than its own after the result is kept. A connection carries no data and only tells that Dartel to read the kept result again, and Dartel changes nothing when it is the same as the settings in use. A Dartel that applies a result this way neither keeps it again nor connects to any socket, so nothing goes back and forth between two of them. The file of a socket whose Dartel is gone is removed, and a socket that cannot be reached never fails the load or the change. When a Dartel cannot open its socket, for example because the path is longer than a Unix socket path can be, it prints the reason to standard error at start and keeps its settings until a load or a change in one of its own windows or the next start. Dartel removes its socket file when it exits.

In the window, Command+S and Command+L on macOS, or Ctrl+Shift+S and Ctrl+Shift+L on Linux, open a prompt with the default path. Enter confirms and Escape cancels. A load in a window applies the font, the fallback fonts, the size of the cell, the ligatures, the OpenType features, the width of ambiguous characters, the padding, the cursor, hiding the pointer while typing, the colors, the shortcuts, clipboard reading, paste confirmation, the Option keys that are Meta, and what a tab does when its shell exits to every open window at once. The scrollback limit and the program, the arguments, and the start directory of the shell apply to tabs opened after the load, and the window size applies to windows opened after the load. Windows opened after the load use the loaded settings.

Command+, on macOS, or Ctrl+Shift+, on Linux, opens the settings window, and so does Settings… in the Dartel menu. It shows every key below as a control, except `keyboard.option-as-meta` and `keys.secure-input`, which it shows only on macOS.

- The language, Socket access under General, Option as Meta, the font family, the cursor shape, and When the shell exits under Shell are menus. The font family menu lists the installed monospaced fonts, and the fallback fonts are added from a menu of every installed font, moved up and down with the arrow buttons, and removed with a button. The OpenType features are added from a menu of the features that the chosen font has, with the name that the font gives a feature after its tag, and removed with a button. A feature that Dartel applies without being asked, such as `calt`, is in the menu as `-calt`, which turns it off.
- The control socket, clipboard reading, paste confirmation, the ligatures, Wide ambiguous characters under Font, the blinking of the cursor, and Hide while typing under Mouse are checkboxes.
- Claude Code skill under General has an Export button. It writes a Claude Code skill that describes the `dartel` subcommands to `.claude/skills/dartel/SKILL.md` in the directory named by `HOME`, creates the directories that are missing, and replaces the file when it exists, so pressing the button again puts back the text of the running Dartel. Under the button, the window shows the path it wrote, or the error in English. The button changes no setting.
- The sizes, the cell height and width, the scrollback limit, and the port under Remote are number fields that change by dragging or by typing.
- The program and the start directory under Shell and the listen address under Remote are text fields, applied when Enter is pressed or the field loses focus. Each host under Remote has a field for its name and a field for its address, applied the same way once both hold text, with a Remove button beside them, and Add a host adds an empty row until there are 64. A row with an empty name or address waits below the others and is not part of the setting until both hold text. Each argument has a text field of its own, applied the same way, with a Remove button beside it, and Add an argument adds an empty one until there are 32. A value that a load would refuse is put back, and the bottom of the window shows the reason in English.
- Each color is a swatch that opens a color picker, with a field beside it that holds its hex code. A code typed into the field, such as `#212733`, applies when Enter is pressed or the field loses focus. A code that a load would refuse shows the same message at the bottom of the window, and the field goes back to the color in use. A code with an alpha channel applies without it, and unless the alpha is `FF` or `ff`, the bottom of the window says that the alpha is ignored.
- Selected text has a checkbox that keeps the color of the text. Clearing it starts the selected text in the foreground color and shows its swatch, and an empty hex field checks the box again.
- Each shortcut is a text field in the form described in [Shortcuts](shortcuts.md), applied with Enter. A shortcut that a load would reject is put back, and the bottom of the window shows the reason in English.

The bottom of the window also lists the warnings described below about the contrast and the fonts of the settings in use, and the list follows every change.

A change reaches every open window of every running Dartel as a load does, and it is kept for the next start. A change other than the font size keeps the size that the font size shortcuts set, and a change of the font size sets every window to the new size. The settings window never writes the TOML file, and a save writes the changed settings to it.

Dartel also keeps a record of the keys that the settings window changed since the last load or save, each with the value it had before its first change. The record is kept with the settings, so it lasts across starts and reaches every running Dartel. A change back to that first value takes the key off the record, and the font size shortcuts never add to it. A load or a save, from `dartel config` or from a prompt in a window, clears it. When a save cannot keep the cleared record, for example because the directory of the kept result cannot be written, the TOML file is still written and the record stays. `dartel config save` then prints a warning such as `dartel: warning: settings were not kept: Permission denied (os error 13)` and exits with status 0, and the save prompt in a window shows `settings were not kept` with the reason as a notice.

A load that would give a key on the record a value other than the one in use replaces a change made in the settings window. The load prompt in a window then asks first, with a question that names those keys. Enter applies the load, and Escape cancels it and leaves the settings and the kept result as they were. A load that gives every key on the record the value in use, whether the file sets that value or leaves the key at a default equal to it, applies at once without the question. `dartel config load` never asks. It loads the file as before and prints a warning for each such key with the value in use and the value after the load, such as ``dartel: warning: the load replaces `font.size` = 14, changed in the settings window, with 12``.

`interface.language` chooses English or Japanese for the menu bar, the settings window, the prompts, the notices, and the warnings that a window shows. Error messages and the output of `dartel config load` stay in English. With `"ja"`, every shell that Dartel starts afterwards gets `LANG=ja_JP.UTF-8`, so programs in it that choose their language from `LANG` show Japanese too.

A file may leave out any key, and a missing key keeps its default. An unknown key, a wrong type, a value outside its range, an empty `font.family`, a font named twice in `font.fallback`, a feature named twice in `font.features`, a host name used twice or an address that `dartel connect` refuses in `remote.hosts`, two actions with the same shortcut, and a shortcut that would take a key from typing stop the load, and the kept result stays as it was. The load reports every such error of the file at once, each with its line number, in the order of the lines. A TOML syntax error ends the reading at its line, so it is reported alone. An unknown key, action, shade, modifier, key name, or language code that is close to a known one comes with the closest name, such as ``line 2: unknown key `font.szie`, did you mean `font.size`?``.

A load also reports warnings, which never stop it:

- A color written as `#RRGGBBAA`, with its line number, because the alpha is ignored. An alpha of `FF` or `ff` gives no warning, because the color is opaque with it or without it.
- `colors.foreground` on `colors.background` with a contrast ratio below 4.5:1, and `colors.cursor` on `colors.background` below 3:1. These are the thresholds of success criteria 1.4.3 Contrast (Minimum) and 1.4.11 Non-text Contrast of [WCAG 2.2](https://www.w3.org/TR/WCAG22/). The ANSI colors are not checked.
- A `font.family` or `font.fallback` name that is not installed, with the closest installed family when one is close. The name must match the installed name exactly, including its case.
- A feature in `font.features` that the regular face of the font does not have.

`dartel config load` prints each error, or each warning after `warning:`, on its own line of standard error, in English. A load in a window shows each error or warning as its own notice after the previous one, and the settings window lists the warnings at its bottom. The window shows the warnings in the language of `interface.language` and the errors in English. A notice wider than the window wraps onto as many lines as it needs at the bottom of the window, breaking at spaces where it can, and the error and the warnings at the bottom of the settings window wrap at its width, so neither is cut. To check the font names and the features, `dartel config load` scans the installed fonts, as the window does when it starts.

```toml
[interface]
language = "en"

[control]
enabled = false
scope = "all"

[clipboard]
read = false

[paste]
confirm = true

[font]
family = "Menlo"
fallback = []
size = 13.0
cell-height = 0
cell-width = 0
ligatures = true
features = []
ambiguous-wide = false

[window]
columns = 120
lines = 30
padding = 8.0

[scrollback]
lines = 10000

[keyboard]
option-as-meta = "left"

[cursor]
shape = "block"
blink = false

[shell]
program = ""
arguments = []
directory = ""
hold = "non-zero"

[mouse]
hide-while-typing = true

[remote]
port = 7422
bind = "0.0.0.0"
hosts = []

[colors]
foreground = "#E0E0E0"
background = "#191D27"
cursor = "#E0E0E0"

[colors.normal]
black = "#35424C"
red = "#B45648"
green = "#6CAA71"
yellow = "#C4AC62"
blue = "#6D96B4"
magenta = "#BD7BCD"
cyan = "#7CCBCD"
white = "#DEE5EB"

[colors.bright]
black = "#465C6D"
red = "#DF6C5A"
green = "#79BE7E"
yellow = "#E5C872"
blue = "#67B5ED"
magenta = "#D389E5"
cyan = "#84DDE0"
white = "#E5EFF5"

[colors.selection]
background = "#264F78"
foreground = ""

[keys]
paste = "cmd+v"
copy = "cmd+c"
copy-output = "cmd+o"
search = "cmd+f"
previous-prompt = "cmd+up"
next-prompt = "cmd+down"
new-tab = "cmd+t"
close-tab = "cmd+w"
new-window = "cmd+n"
previous-tab = "cmd+left"
next-tab = "cmd+right"
tab-1 = "cmd+1"
tab-2 = "cmd+2"
tab-3 = "cmd+3"
tab-4 = "cmd+4"
tab-5 = "cmd+5"
tab-6 = "cmd+6"
tab-7 = "cmd+7"
tab-8 = "cmd+8"
tab-9 = "cmd+9"
zoom-in = "cmd++"
zoom-out = "cmd+-"
zoom-reset = "cmd+0"
save-settings = "cmd+s"
load-settings = "cmd+l"
page-up = "shift+pageup"
page-down = "shift+pagedown"
mouse-reporting = "cmd+r"
settings = "cmd+,"
command-palette = "cmd+shift+p"
filter-output = ""
rerun-command = ""
copy-mode = "cmd+shift+x"
fullscreen = "cmd+ctrl+f"
secure-input = ""
start-host = ""
stop-host = ""
split-right = "cmd+d"
split-below = "cmd+shift+d"
focus-left = "cmd+alt+left"
focus-right = "cmd+alt+right"
focus-up = "cmd+alt+up"
focus-down = "cmd+alt+down"
enlarge-pane = "cmd+shift+enter"
equalize-panes = "cmd+ctrl++"
border-left = "cmd+ctrl+left"
border-right = "cmd+ctrl+right"
border-up = "cmd+ctrl+up"
border-down = "cmd+ctrl+down"
swap-left = "cmd+shift+alt+left"
swap-right = "cmd+shift+alt+right"
swap-up = "cmd+shift+alt+up"
swap-down = "cmd+shift+alt+down"
pane-to-new-tab = ""
pane-to-previous-tab = ""
pane-to-next-tab = ""
```

| Key | Range | Default |
| --- | --- | --- |
| `interface.language` | `"en"` for English or `"ja"` for Japanese | `"en"` |
| `control.enabled` | `true` opens the [control socket](control-socket.md), `false` keeps it closed | `false` |
| `control.scope` | What the control socket allows: `"read"` to list every tab, log the load, read its text and its commands, save it as an image, and wait for it, and change none, `"opened"` to use only the tabs opened through the socket, `"all"` to use every tab | `"all"` |
| `clipboard.read` | `true` answers an OSC 52 query with the clipboard, `false` ignores it | `false` |
| `paste.confirm` | `true` asks before a paste of text with a newline or another control character other than the tab character into a tab without bracketed paste, `false` pastes it at once | `true`, and `false` for a result kept by an earlier version |
| `font.family` | A font family name that is not empty | `Menlo` on macOS, `DejaVu Sans Mono` on Linux |
| `font.fallback` | An array of at most 16 different font family names, each 1 to 255 bytes of UTF-8 | `[]` |
| `font.size` | 4 to 96 | 13 |
| `font.cell-height` | An integer from -8 to 32, the pixels added to the height of the cell that the font gives | 0 |
| `font.cell-width` | An integer from -8 to 32, the pixels added to the width of the cell that the font gives | 0 |
| `font.ligatures` | `true` draws the ligatures of the font, `false` draws every character on its own | `true` |
| `font.features` | An array of at most 32 different OpenType features, each `"zero"` to turn a feature on, `"-calt"` to turn it off, or `"cv01=2"` to choose its second alternate | `[]` |
| `font.ambiguous-wide` | `true` counts characters whose East Asian Width is ambiguous, such as U+25CB, U+2605, and U+203B, as two cells, `false` as one | `false` |
| `window.columns` | 2 to 1000 | 120 |
| `window.lines` | 1 to 1000 | 30 |
| `window.padding` | 0 to 64 | 8 |
| `scrollback.lines` | 0 to 1000000 | 10000 |
| `keyboard.option-as-meta` | `"left"`, `"right"`, `"both"`, or `"none"`, the Option keys that are Meta on macOS, as described in [Keyboard](keyboard.md). Linux keeps it and ignores it | `"left"` |
| `cursor.shape` | `"block"`, `"bar"`, or `"underline"` | `"block"` |
| `cursor.blink` | `true` blinks the cursor, `false` keeps it steady | `false` |
| `shell.program` | The program that a new tab runs, such as `"/opt/homebrew/bin/fish"`, or `""` for `$SHELL` as a login shell. A name without a slash is looked up in the `PATH` that Dartel itself has | `""` |
| `shell.arguments` | An array of at most 32 strings, each 0 to 255 bytes of UTF-8, passed in its order to the program, or to the login shell when `shell.program` is `""` | `[]` |
| `shell.directory` | The directory that a new tab starts in when it does not take the directory of another tab, or `""` for the home directory. A leading `~/` or a lone `~` stands for the home directory | `""` |
| `shell.hold` | `"never"` closes a tab when its shell exits, `"non-zero"` keeps it open when the shell fails, `"always"` keeps it open | `"non-zero"`, and `"never"` for a result kept by an earlier version |
| `mouse.hide-while-typing` | `true` hides the mouse pointer over the window while typing, `false` keeps it | `true`, and `false` for settings kept by an earlier version |
| `remote.port` | An integer from 1 to 65535, the TCP port that `dartel serve` listens on and that `dartel connect HOST` uses when the host is given without a port | 7422 |
| `remote.bind` | An IPv4 or IPv6 address, such as `"0.0.0.0"`, `"127.0.0.1"`, `"::"`, or `"::1"`, that `dartel serve` binds its listener to. A host name, a port, and brackets are refused | `"0.0.0.0"` |
| `remote.hosts` | An array of at most 64 tables, each with exactly a `name` and an `address`, both strings of 1 to 255 bytes. The address is what `dartel connect` takes as `HOST`, with or without a port, and no two hosts share a name | `[]` |
| `colors.*` | `#RGB`, `#RRGGBB`, or `#RRGGBBAA` with the alpha ignored, and a warning unless the alpha is `FF` | The values above |
| `colors.selection.background` | `#RGB`, `#RRGGBB`, or `#RRGGBBAA` with the alpha ignored, and a warning unless the alpha is `FF` | `"#264F78"` |
| `colors.selection.foreground` | `#RGB`, `#RRGGBB`, or `#RRGGBBAA` with the alpha ignored, and a warning unless the alpha is `FF`, or `""` to keep the color of the text | `""` |
| `keys.*` | A shortcut as described in [Shortcuts](shortcuts.md), or `""` for none | The values above on macOS, with `ctrl+shift` in place of `cmd` on Linux, except `fullscreen`, which is `ctrl+shift+f11` there, `split-below`, which is `ctrl+shift+e`, and `equalize-panes`, the `border` keys, and the `swap` keys, which keep `cmd` and have both `ctrl` and `shift` too, such as `cmd+ctrl+shift+left` for `border-left` |

A program in a tab copies text to the clipboard with `OSC 52 ; c ; base64 ST`, whatever the setting. A program asks for the clipboard with `OSC 52 ; c ; ? ST`. While `clipboard.read` is `true`, Dartel answers from the system clipboard with `OSC 52 ; c ; base64 ST`, whatever selection the query names, where the base64 holds the clipboard text in UTF-8 and the answer ends with BEL when the query ended with BEL. The base64 is empty when the clipboard is empty or cannot be read. While the setting is `false`, a query gets no answer. It is `false` by default because any program that runs in a tab, including one on a remote host reached over ssh, can read what the user copied while it is `true`.

`paste.confirm` guards against a paste that runs commands. A shell that has not turned on bracketed paste with `CSI ? 2004 h`, such as `sh`, reads each newline of a pasted text as Enter and runs the line before it. While the setting is `true`, a paste of text that holds a newline, a carriage return, an escape, or another control character other than the tab character into such a tab first shows a question at the bottom of the window with the number of lines of the text, such as `the pasted text has 3 lines, Enter pastes them, Escape cancels`. Enter pastes the text into the tab where it was pasted, and Escape drops it. While the question shows, every other paste is dropped, so nothing reaches a tab and the question keeps the text it asks about until Enter or Escape answers it. A tab whose program turned on bracketed paste, as zsh 5.9, bash 5.2, and fish 3.7 do at their prompts, gets the text at once, because the program receives it as one paste and runs nothing by itself. Text whose only control characters are tab characters, text without control characters, text pasted into the search prompt, and text that `dartel send` types or pastes through the [control socket](control-socket.md) never ask. The Paste shortcut, Paste in the Edit menu on macOS and in the context menu, Paste in the command palette, and on Linux the middle click paste of the primary selection all ask the same way, and all are dropped the same way while the question shows.

`cursor.shape` and `cursor.blink` give the cursor of a tab when it starts. A program in the tab can change both with `CSI Ps SP q`, where 1 and 2 ask for a block, 3 and 4 for an underline, and 5 and 6 for a bar, an odd number blinking and an even one steady, and can start and stop the blinking with `CSI ? 12 h` and `CSI ? 12 l`. `CSI 0 SP q` and a full reset with `ESC c` return to the settings. A change of the settings reaches at once every open tab whose cursor still has the earlier settings, and a tab whose program set another cursor keeps it until the program sets one again. The cursor blinks every 500 ms only while the window has the focus, and a key press shows it again and restarts the blinking. A window without the focus draws a steady hollow block.

A new tab takes the directory of the active tab when its shell reported one with OSC 7, a new [pane](tabs-and-windows.md#panes) takes that of the pane that is split, and a tab of `dartel open --cwd` or a pane of `dartel split --cwd` takes the given directory, while that directory exists. Every other tab and pane starts in `shell.directory`, and in the home directory when the setting is `""` or names no directory that exists. In the second case the window shows a notice in the language of `interface.language`, such as `` `shell.directory` "~/src" does not exist, the shell started in the home directory ``, each time such a tab or pane opens. A program set in `shell.program` runs under its own name, not as a login shell, so a shell that should read its login files needs an argument such as `-l` or `--login` in `shell.arguments`. It gets `TERM`, `COLORTERM`, `LANG`, `DARTEL_BIN`, `DARTEL_SESSION`, and `DARTEL_SOCKET` the same way the login shell does. When the program cannot start, Dartel runs `/bin/sh` in the tab in its place, which prints `dartel: cannot start PROGRAM: REASON` and exits with status 127 when the program does not exist and 126 otherwise, so the tab ends as a tab whose shell failed, and with `shell.hold` at `"non-zero"` it stays open with the message.

`shell.hold` decides what a tab does when its shell exits. The shell fails when it exits with a status other than 0 or is ended by a signal, such as after `exit 3` or `kill -9 $$`, and a shell that stops at start with an error fails too. A tab that stays open prints a line with the exit status or the signal at the bottom of its text, and [Tabs and windows](tabs-and-windows.md) describes how it looks and closes. A tab whose output can no longer be read because the thread that reads it panicked stays open whatever the setting. A change applies at once to every open tab whose shell still runs.

While `mouse.hide-while-typing` is `true`, a key press that types into the tab hides the mouse pointer over the window, and so does text that an input method commits to the tab. A shortcut, a key that only presses a modifier, and typing into the context menu, the command palette, a prompt, the search prompt, or copy mode leave the pointer as it is. Moving the mouse or pressing any of its buttons shows the pointer again. Turning the setting off shows a hidden pointer at once. The setting is `true` for a fresh install, and settings kept by a version without it read as `false`, so an upgrade keeps the pointer as it was.

`remote.port` and `remote.bind` are the port and the address of `dartel serve`, which listens for guests over TCP, and `dartel connect HOST` reaches port `remote.port` of the host when `HOST` names no port. The default port 7422 lies in the range 7422 to 7425 that the IANA Service Name and Transport Protocol Port Number Registry lists as unassigned, and a fixed default lets a guest reach a host on a Tailscale network by its machine name alone. `"0.0.0.0"` listens on every IPv4 address of the host, `"::"` on every IPv6 address, and an address such as `"127.0.0.1"` or the Tailscale address of the host only on that address. Settings kept by an earlier version read as port 7422 and `"0.0.0.0"`.

`remote.hosts` lists the hosts that the command palette offers, each under its name, as described in [Remote mode](remote.md#saved-hosts). A save writes the array with one inline table for each host:

```toml
[remote]
hosts = [{ name = "work", address = "box.local:2200" }, { name = "nas", address = "[fd7a:115c:a1e0::1]" }]
```

A load also reads the same hosts written as an array of tables:

```toml
[[remote.hosts]]
name = "work"
address = "box.local:2200"

[[remote.hosts]]
name = "nas"
address = "[fd7a:115c:a1e0::1]"
```

An address that `dartel connect` refuses, such as `box:0` or `a b`, stops the load with the reason that `dartel connect` gives, and so do a table with another key and two hosts with one name. Settings kept by an earlier version read as `[]`.

`colors.selection.background` fills the selected cells, and `colors.selection.foreground` draws their text, underlines, and strikethrough. With `""`, the selected text keeps the color it has outside the selection. Color emoji and images keep their colors, and text hidden with `SGR 8` stays in the background color. The selected row of the command palette, and the highlighted row of the context menu that Dartel draws on Linux, use the same two colors.

`font.cell-height` and `font.cell-width` make the cell taller or shorter and wider or narrower than the font gives, by whole pixels at a scale of 1, so a display with a scale of 2 adds twice as many, as it does for `window.padding`. A taller cell adds half of the extra height above the text and the rest below it, so the text stays in the middle of the line, and a wider cell centers each character. Underlines and strikethrough move with the text. Box drawing characters, block elements, and the Powerline arrows fill the whole cell, so lines still join between cells and rows. The tab bar, the command palette, and the context menu use the same line height. A cell is at least one pixel in each direction. A change applies to every open window at once, and each window changes its size to keep the columns and lines it has, unless it is full screen or maximized, where it keeps its size and the number of columns and lines changes instead. A new window opens with `window.columns` and `window.lines` of the new cell.

`window.padding` is the space between the grid and every edge of the window. When the height of the window is not a whole number of lines, half of the height left over goes above the grid and the rest below it.

A variable font, one file that holds every weight, is drawn at weight 400 for regular text and 700 for bold text, or at the nearest weight that the file offers. This applies to `font.family` and to the fallback fonts.

When the font family is not installed, Dartel uses the first available of Menlo and Monaco on macOS or DejaVu Sans Mono and Liberation Mono on Linux.

Dartel reads the list of installed fonts once, when the first window opens. Every later window and every change of `font.family`, `font.fallback`, `font.ligatures`, or `font.features` uses that list, so a font installed while Dartel runs is found after Dartel starts again.

When the regular face of the font family has the `calt`, `liga`, or `clig` feature for the default or Latin script, Dartel shapes text with it and draws the ligatures that the font produces. A ligature takes the cells of the characters it replaces, so the columns of the text around it stay where they are. Only characters of one style in one row join, and a wide character, a character with a combining mark, a box drawing character, a block element, or a Powerline arrow ends the sequence. Selection, search, copy, and the cursor keep working on the cells. `font.ligatures = false` turns this off, and every character is drawn on its own.

`font.features` chooses among the OpenType features of the font family, such as `features = ["zero", "ss01", "-calt", "cv01=2"]`. A feature is a tag of four ASCII letters or digits. The tag alone turns the feature on, a leading `-` turns it off, and `=` with a number from 0 to 65535 chooses the alternate of that number where the feature offers several, with 0 the same as `-`. What a tag draws is up to the font: `zero` is a zero with a slash or a dot, `ss01` to `ss20` are stylistic sets, and `cv01` to `cv99` are variants of single characters. The settings window lists the features that the chosen font has.

- A feature that replaces one character with another form applies to every character of the font family, also while `font.ligatures` is `false`.
- A feature that joins characters or looks at the characters around one, such as a stylistic set that holds more ligatures, applies while `font.ligatures` is `true`, to the same sequences as the ligatures.
- The ligatures come from the features `calt`, `liga`, and `clig`, which are on without being named. `"-calt"`, `"-liga"`, or `"-clig"` turns one of them off and keeps the others.

The features apply to the regular, bold, and italic faces of the font family and never to a fallback font. A font that has its features only in the `morx` table of Apple and none in `GSUB` offers none. A feature that the font does not have changes nothing and gives a warning at a load. A change applies to every open window at once.

Unicode gives some characters an East Asian Width of ambiguous, because East Asian fonts and terminals draw them in two cells and others in one. While `font.ambiguous-wide` is `true`, Dartel writes the symbols among them, such as U+25CB, U+2605, U+203B, U+2460, U+00B1, and U+00D7, and the characters of the Private Use Area, Nerd Font icons included, into two cells. Letters keep one cell, such as U+03B1, U+00E9, and U+0416, and so do box drawing characters, block elements, the Powerline arrows, and the line drawing of the DEC special graphics set, because Dartel draws them to fill one cell. The width decides where a character is written, so selection, search, copy, and the cursor follow it. A change applies to the text written after it, and the text already on the screen keeps the width it was written with. A program measures text on its own, so a program that counts these characters as one cell can misplace its text while the setting is `true`, and the setting fits programs that count them as two cells, such as Vim with `ambiwidth=double`. A character that takes two cells only through this setting is drawn from the fonts that a character in one cell uses, so U+2605 keeps its text form. The setting is `false` for a fresh install and for settings kept by an earlier version.

Dartel draws an emoji sequence as one emoji when the first color emoji font that has its first character, or the font that draws that character when no color emoji font has it, shapes the whole sequence into one glyph. A sequence is characters joined by the zero width joiner U+200D, an emoji followed by a skin tone modifier from U+1F3FB to U+1F3FF, two regional indicators that form a flag, paired from the left, or a character followed by the emoji presentation selector U+FE0F, such as U+26A0 U+FE0F and the keycaps. The emoji is drawn from the first cell of the sequence, and the other cells of the sequence stay empty. The cells do not change, so the cursor, selection, search, copy, and the columns of the text after the sequence stay where they are. A sequence that the font does not join, and a joined glyph wider than the cells of the sequence, are drawn one character at a time, except that the emoji of a character in one cell with U+FE0F after it may reach into the next cell. A program that turns on mode 2027 with `CSI ? 2027 h` puts each grapheme cluster into the cells of one character instead, so a family or a flag takes the two cells of one emoji, an emoji of one cell with U+FE0F after it takes two, and the cursor and the text after it move by those cells. There is no setting for this.

A character that the font family does not have is drawn from the first font in `font.fallback` that has it, in the order of the array, such as `fallback = ["IPAGothic", "Noto Sans CJK JP"]`. A name that is not installed is skipped. When none of them has the character, Dartel looks in Hiragino Sans, Apple Color Emoji, and Apple Symbols on macOS, or in Noto Sans Mono CJK JP, Noto Sans CJK JP, IPAGothic, Noto Color Emoji, and DejaVu Sans Mono on Linux, then in the installed monospaced fonts, and then in every installed font. A character that takes one cell, such as the symbols U+23FA and U+26A0 that Claude Code prints, is drawn from the first of these fonts without color glyphs that has it, and from a color emoji font only when none does, so it keeps its text form. A character that takes two cells, such as U+1F600, is drawn from the first font that has it. Bold and italic text takes the bold or italic face of that font when one is installed and has the character, such as the bold face of Noto Sans CJK JP for bold Japanese text, and its regular face otherwise.

## Defaults outside the settings file

| Setting | Value |
| --- | --- |
| Shell | `$SHELL` as a login shell, or `/bin/zsh` on macOS and `/bin/sh` on Linux when it is unset, while `shell.program` is `""` |
| Start directory | `$HOME`, as `cd` without an argument, while `shell.directory` is `""` |
| `TERM` | `xterm-256color` |
| `COLORTERM` | `truecolor` |
| `LANG` | `ja_JP.UTF-8` while `interface.language` is `"ja"`. Otherwise `en_US.UTF-8` on macOS when Dartel itself has none of `LC_ALL`, `LC_CTYPE`, and `LANG`, so `pbcopy`, `pbpaste`, and other programs in the shell read and write UTF-8. Otherwise the shell keeps the variables Dartel has |

## Queries about the terminal

ssh hands `TERM` to the other machine, and `COLORTERM` only when the client and the server are both set up to pass it. A program that asks the terminal itself needs neither. Neovim, for example, turns on true color when one of the two queries below is answered.

`DCS + q names ST`, known as XTGETTCAP, asks for terminfo capabilities. The names are in hexadecimal, separated by `;`. Dartel answers each name on its own, in order, with `DCS 1 + r name = value ST` and the value in hexadecimal, with `DCS 1 + r name ST` for a flag, and with `DCS 0 + r name ST` for any other name. A name that is not hexadecimal is answered with `DCS 0 + r ST`.

| Name | Value |
| --- | --- |
| `TN`, `name` | `xterm-256color` |
| `Co`, `colors` | `256` |
| `Tc` | A flag, true color |
| `RGB` | `8/8/8`, the bits of red, green, and blue |
| `setrgbf`, `setrgbb` | The sequences that set a true color as the text color and as the background |
| `Su` | A flag, styled underlines |
| `Smulx`, `Setulc` | The sequences that set the style and the color of the underline |
| `indn` | The sequence that scrolls the screen up by a number of lines |

`DCS $ q setting ST`, known as DECRQSS, asks for the current value of a setting. Dartel answers with `DCS 1 $ r value ST` for the settings in the table, and with `DCS 0 $ r ST` for any other.

| Setting | Value |
| --- | --- |
| `m` | The text attributes and colors, such as `0;1;38:2::255:128:0m` |
| `r` | The first and the last line of the scroll region, such as `1;30r` |
| `SP q` | The cursor, such as `2 q` for a steady block |

A query longer than 4096 bytes is refused as a whole.
