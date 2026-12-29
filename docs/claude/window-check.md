# Checking the Window on Linux Without a Display

These commands exercised the window in a headless Linux container. They
install a software Vulkan driver and X11 tools, start a virtual display, and
drive the window with `xdotool`. `Xvfb` and ImageMagick, which provides
`import`, were already installed there.

```sh
apt-get install -y -qq libegl1 libegl-mesa0 mesa-vulkan-drivers libxkbcommon-x11-0 libgles2 vulkan-tools
apt-get install -y -qq xdotool x11-utils xclip
Xvfb :99 -screen 0 1280x800x24 &
export DISPLAY=:99
cargo build -p dartel
./target/debug/dartel &
xdotool search --name Dartel
xdotool type --delay 20 'echo hello dartel'
xdotool key Return
import -window root shot.png
```

Without a window manager the window has no focus, so run
`xdotool windowfocus` with the id that `xdotool search` printed before typing.
`xdotool key ctrl+shift+f` opens the search prompt, `ctrl+shift+c` copies the
selection, `ctrl+shift+v` pastes, `ctrl+shift+t` opens a tab, and
`ctrl+shift+s` and `ctrl+shift+l` open the settings prompts.
`ctrl+shift+w` closes the pane with the focus and the tab with its last pane,
`ctrl+shift+d` and `ctrl+shift+e` open a pane on the right and below,
`ctrl+shift+alt+Left` and the other arrow keys move the focus between panes,
`ctrl+shift+Return` enlarges a pane to the whole tab and back,
`super+ctrl+shift+plus` makes the panes equal, `super+ctrl+shift+Left` and the
other arrow keys move a border, `super+ctrl+shift+alt+Left` and the other arrow
keys swap two panes,
`ctrl+shift+n` opens a window, `ctrl+shift+1` selects the first tab,
`ctrl+shift+Left` and `ctrl+shift+Right` select the previous and the next
tab, `ctrl+shift+equal`, `ctrl+shift+minus`, and `ctrl+shift+0` change the
font size, `ctrl+shift+o` copies the last output, `ctrl+shift+r` stops or
resumes mouse reporting for the pane with the focus, `ctrl+shift+p` opens the
command palette, `ctrl+shift+x` enters or leaves copy mode, `ctrl+shift+F11` enters or leaves full screen, and
`ctrl+shift+comma` opens the settings window. Full screen was checked with
`openbox`, from `apt-get install -y -qq openbox`, running on the display as
the window manager. `xwininfo -id` then printed the size of the screen for the window, and
`xprop -id` printed `_NET_WM_STATE_FULLSCREEN` in its `_NET_WM_STATE`. The settings
window opens at the same place as the terminal window, so move it with
`xdotool windowmove` before clicking its controls. `xdotool search --name` does not match the
Japanese title, so list the windows with `xdotool search --name .` and take
the last id.
`xdotool search --name Dartel` prints one id for each window, and
`xdotool windowmove` puts them side by side. These are the default
shortcuts, and a loaded `[keys]` table replaces them. Set `HOME` to a
scratch directory and unset `XDG_CONFIG_HOME` and `XDG_STATE_HOME` for the
run, so the settings files stay out of the real home directory. Running on
macOS itself, with Metal, the system fonts, `pbcopy`, and the IME, cannot be
checked this way.

`xdotool click --repeat 2 --delay 120 1` over a tab opens the prompt with its
title, and `xdotool mousemove` onto the right end of a tab or of the bar
shows the close button or the new tab button for a click. `import` leaves
the pointer out of a capture, so its shape was checked with
`ffmpeg -f x11grab -draw_mouse 1 -grab_x X -grab_y Y -video_size 80x60 -i :99 -frames:v 1 pointer.png`,
which draws it. Giving the offset as `:99+X,Y` failed there. Running with
`WINIT_X11_SCALE_FACTOR=2` doubles the size of the window and its cells, so
shrink the window with `xdotool windowsize` when it is wider than the
virtual screen.

Japanese input was checked in that window with Mozc through the XIM server of
`ibus`. `mozc_server` does not start as root, so the bus, `ibus-daemon`, and
Dartel ran as another user through `setpriv`, with a home directory and a
state directory that this user owns. A long text at the end of the screen
wrapped onto the next row and moved the pane up, `space` converted it, and
`Escape` brought the pane back. The candidates of Mozc open over the text,
because winit passes only the top left corner of the cell to XIM. After the
first commit, winit 0.30.13 drops the composed text until the input method
starts it anew, which `ibus` does not do, so check with the first text of a
window. XIM passes no clause, so its underline was checked with a build that
took the range from a file:

```sh
apt-get install -y -qq ibus ibus-mozc dbus-x11 fonts-noto-cjk locales
locale-gen ja_JP.UTF-8
mkdir -p "$HOME/.config/mozc"
printf 'engines {\n name : "mozc-jp"\n longname : "Mozc"\n layout : "default"\n rank : 80\n}\nactive_on_launch: True\n' > "$HOME/.config/mozc/ibus_config.textproto"
export LC_ALL=ja_JP.UTF-8 XMODIFIERS=@im=ibus DBUS_SESSION_BUS_ADDRESS=unix:path=/tmp/check/bus
setpriv --reuid 1000 --regid 1000 --clear-groups dbus-daemon --session --nofork --address=unix:path=/tmp/check/bus &
setpriv --reuid 1000 --regid 1000 --clear-groups ibus-daemon --xim --panel disable &
setpriv --reuid 1000 --regid 1000 --clear-groups ./target/debug/dartel &
setpriv --reuid 1000 --regid 1000 --clear-groups ibus engine mozc-jp
xdotool type --delay 40 'nihongonohenkanwotamesu'
xdotool key space
```

The context menu was checked with `xdotool click 3`. A `PATH` that puts a
script named `xdg-open` first, which appends its argument to a file, showed
what Open Link launched, and `xclip -o -selection clipboard` showed what Copy
Link and Copy Output copied. A right click near the right and the bottom
edges showed the box moved inside the window. `xdotool key Down Down Return`
ran Paste, and `xdotool key Escape` and a click outside closed the menu. In
`vim -u NONE -N -c 'set mouse=a'`, a plain right click extended the visual
selection of vim, and Shift with the right click opened the menu. In
`printf '\e[?1000h\e[?1006h'; cat -v`, a plain right click printed the press
and the release, and a Shift+right press released after Shift printed
nothing:

```sh
xdotool mousemove 200 150 click 3
xdotool keydown shift
xdotool mousemove 200 150 click 3
xdotool keyup shift
```

The control subcommands were checked against that window from a shell outside
it. A Unix socket path holds at most 108 bytes on Linux, so when `HOME` is a
long scratch path, set `XDG_STATE_HOME` to a short scratch directory instead
of unsetting it, or the socket does not open:

```sh
printf '[control]\nenabled = true\n' > on.toml
./target/debug/dartel config load on.toml
./target/debug/dartel &
./target/debug/dartel list
./target/debug/dartel open -- echo hello
./target/debug/dartel read 1
./target/debug/dartel send 1 --enter 'sleep 2; (exit 3)'
./target/debug/dartel wait 1
./target/debug/dartel run 1 'seq 3; (exit 4)'
./target/debug/dartel run 1 --timeout 1 'echo started; sleep 5'
./target/debug/dartel focus 0
./target/debug/dartel title 1 build logs
./target/debug/dartel title 1
./target/debug/dartel close 1
```

`wait` after `send` waits for a command that ends after the input, so it
needs shell integration in the tab and prints `3` here. With `SHELL=/bin/bash`
and no startup file, so without shell integration, `vim` typed with `xdotool`
makes `list` print `1` in the running field, a `wait` started then returns
after `:q!` with nothing printed, and Run Command Again from the command
palette shows the notice of a running command. The first `run` prints three
lines and exits with 4, the second prints `started` and exits with 124, and a
`run` before its `sleep` has ended, with text on the input line, or in the tab
without shell integration exits with 125 and types nothing. `focus`, `title`,
and `close` print nothing, and `list` and a screenshot show the active tab,
the label, and the tabs left. Without a window manager the window does not
take the input focus after `focus`, so only the change of the active tab can
be checked this way.

The scroll position bar was checked after `seq 1 500` and ten wheel clicks
with `xdotool click --repeat 10 4`. A screenshot showed the rows of pixels
that the bar takes at the right edge, `xdotool mousemove`, `mousedown 1`,
`mousemove`, and `mouseup 1` dragged it, and `dartel read ID --visible` after
each move printed the rows on the screen. A left press on the bar without a
move kept them, a drag past the top and past the bottom of the window ended at
the oldest and the newest row, and a drag that started one pixel left of the
padding selected text. In a split tab, a drag from the bar of the left pane
scrolled that pane, and a drag from the border beside the bar moved the
border. The bar was twice as wide and brighter in a screenshot while the
pointer was over it and while it was dragged with the pointer beside it, and
narrow again after the pointer left the bar or the window and after the wheel
moved the bar away from the pointer.

A split tab was checked in the same window with the shortcuts above and with
`dartel split`. `list` printed one line per pane with the same tab number and
`1` in the fourth field for the pane with the focus alone, `xdotool` typed
into that pane, and `run`, `read`, and `close` with the id of a pane worked on
that pane. A drag of the border changed the size that `stty size` printed in
the panes on both sides, `xdotool windowsize` kept their proportions, and
repeated splits of one pane ended with
`dartel: tab 0 is too small to split`:

```sh
xdotool key ctrl+shift+d
xdotool key ctrl+shift+e
./target/debug/dartel split 0 --below --background -- echo hi
./target/debug/dartel list
xdotool key ctrl+shift+alt+Left
xdotool key ctrl+shift+Return
xdotool mousemove 488 100 mousedown 1 mousemove 600 100 mousemove 640 100 mouseup 1
./target/debug/dartel send 0 --enter 'stty size'
import -window root shot.png
```

Equal panes, the border keys, swaps, and the moves to another tab were checked
in a tab with 4 panes, with a loaded `[keys]` table that gives the 3 moves a
shortcut. After each key, `list` printed the panes in their new order with the
number of their tab, and `read --json` the new `columns` and `lines` of each
pane:

```sh
xdotool key super+ctrl+shift+plus
xdotool key super+ctrl+shift+Left
xdotool key super+ctrl+shift+alt+Left
./target/debug/dartel list
./target/debug/dartel read 0 --json
```

`control.scope` was checked in the same window by loading a file with each
value and running every subcommand on tab 0, which the window opened itself,
and on a tab of `dartel open`. With `"opened"`, `list` left out tab 0 and
every command that names it failed, and with `"read"` only the commands that
change no tab worked, such as `list`, `read`, `screenshot`, and `wait`. A tab
that got text from `send` or `open` had a magenta line of 2 pixels along its
top edge, a tab typed into with `xdotool` had none, and with one tab the line
ran along the top of the window with the progress line right below it:

```sh
printf '[control]\nenabled = true\nscope = "opened"\n' > opened.toml
./target/debug/dartel config load opened.toml
./target/debug/dartel open --background -- echo hi
./target/debug/dartel list
./target/debug/dartel send 0 ls
./target/debug/dartel send 1 --enter "printf '\e]9;4;1;50\e\\\\'"
import -window root shot.png
```

`dartel screenshot` was checked against `import` of the same window. A window
with one tab, at the size that it opens with, has no tab bar and no leftover
height, so the two pictures have the same size, and
`compare` printed 0 for colored text, box drawing characters, wide characters,
an emoji, a kitty image, a selection, and a tab scrolled back with its scroll
thumb. With a second tab the picture starts below the tab bar, so the capture
is cropped by its height first. A second `import` after `dartel screenshot` of
a tab in the background, and one with the search prompt open, showed that the
window did not change. In a tab split into 3 panes, the picture of each pane
matched its part of the window up to the magenta line, and the window did not
change either:

```sh
./target/debug/dartel screenshot 0 tab.png
import -window "$(xdotool search --name Dartel | tail -1)" window.png
compare -metric AE tab.png window.png null:
```

The reload socket was checked with two Dartel processes on one display, the
first with two windows. `config load` with another background color, typed in
a tab of either process, changed the background of all three windows at once,
and `ls` of the state directory showed one
`reload-PID.sock` per process, which `config load` removed after `kill -9` of
its process and Dartel removed when it exited. With the settings window of
each process open, a background typed in the field of one changed the
windows of both and the field of the other, a load from the prompt of one
changed the other too, the state file kept the time of that one write, and
neither process used CPU afterwards:

```sh
printf '[colors]\nbackground = "#6A1E1E"\n' > red.toml
./target/debug/dartel &
./target/debug/dartel &
ls -l "$XDG_STATE_HOME/dartel"
xdotool type --delay 20 "\"\$DARTEL_BIN\" config load $PWD/red.toml"
xdotool key Return
```

An OSC 52 query was checked in that window with a script that puts the tab in
raw mode, sends the query, and saves what comes back. `xclip` filled the
clipboard first. The script takes the output file and, for a query that ends
with BEL, `bel` as its second argument:

```sh
cat > q.sh <<'EOF'
old=$(stty -g)
stty raw -echo min 0 time 30
if [ "$2" = bel ]; then printf '\033]52;c;?\007'; else printf '\033]52;c;?\033\\'; fi
dd bs=4096 count=1 2>/dev/null > "$1"
stty "$old"
EOF
printf 'hello' | xclip -selection clipboard
printf '[clipboard]\nread = true\n' > read.toml
./target/debug/dartel config load read.toml
./target/debug/dartel &
xdotool type --delay 20 'sh q.sh reply.txt'
xdotool key Return
od -c reply.txt
```

`reply.txt` then holds `ESC ] 52 ; c ; aGVsbG8= ESC \`, a run with `bel`
ends it with BEL, and without the load it is empty.

The primary selection was checked in that window with `xclip`. A drag over
the output, a double click, an Alt drag, and y in copy mode set it, the drag
left the clipboard alone, and a middle click pasted it into the shell. After
`printf '\e[?2004h'; cat -v` the paste showed the bracketed paste markers,
and after `printf '\e[?1000h\e[?1006h'; cat -v` a middle click printed a
report and a middle click with Shift held pasted, with no release report
after Shift went up first:

```sh
printf 'before' | xclip -selection clipboard
xdotool type --delay 20 'echo primary-check-text'
xdotool key Return
xdotool mousemove 9 31 mousedown 1 mousemove 150 31 mouseup 1
xclip -o -selection primary
xclip -o -selection clipboard
xdotool mousemove 300 200 click 2
xdotool keydown shift mousedown 2 keyup shift mouseup 2
```

A paste from a program that hangs was checked in that window with an `xclip`
that owns the clipboard and is stopped. After the Paste shortcut, `echo typed`
showed nothing in that tab for 5 seconds and then ran, while a second tab took
its own keys and the window kept drawing. With `kill -CONT` within the 5
seconds, the pasted text came first and the typed text after it:

```sh
printf 'echo pasted ' | xclip -selection clipboard
kill -STOP "$(pgrep -n xclip)"
xdotool key ctrl+shift+v
xdotool type --delay 20 'typed'
xdotool key Return
kill -CONT "$(pgrep -o xclip)"
```

The paste question was checked in that window with `SHELL=/bin/sh`, whose
dash never turns on bracketed paste. A paste of two lines showed the question,
Escape sent nothing, and Enter ran both lines. The Paste shortcut, Paste in the
context menu and the command palette, and a middle click all asked. After
`printf '\e[?2004h'; cat -v`, and in `bash --norc`, `zsh -f`, and `fish`, the
paste went in at once between the markers and ran nothing. `fish --no-config`
skips the configuration that turns on bracketed paste, so it got the question.
With `confirm = false` under `[paste]` loaded, the paste in `sh` ran at once:

```sh
printf 'echo one\necho two\n' | xclip -selection clipboard
SHELL=/bin/sh ./target/debug/dartel &
xdotool key ctrl+shift+v
xdotool key Escape
xdotool key ctrl+shift+v
xdotool key Return
```

While the question of two lines showed, a second Paste shortcut with
`echo three` on the clipboard and a middle click with `echo four` in the
primary selection left the banner at `2 lines`, and `dartel read` printed
only the prompt. Enter then ran `echo one` and `echo two` and nothing else.
A second paste followed by Escape sent nothing, and the next paste asked
again with `1 line`. A paste of `echo a`, a tab, and `b` without a newline
went in at once without the question:

```sh
printf 'echo three\n' | xclip -selection clipboard
xdotool key ctrl+shift+v
printf 'echo four\n' | xclip -selection primary
xdotool mousemove 300 200 click 2
./target/debug/dartel read 0
printf 'echo a\tb' | xclip -selection clipboard
xdotool key ctrl+shift+v
```

Images were checked in that window with these programs:

```sh
apt-get install -y -qq chafa libsixel-bin kitty
img2sixel image.png
chafa --format sixels image.png
chafa --format kitty image.png
kitten icat image.png
kitten icat animation.gif
"$DARTEL_BIN" icat image.png
env -u DARTEL_SESSION "$DARTEL_BIN" icat image.png
"$DARTEL_BIN" record image.cast "$DARTEL_BIN" icat image.png
```
