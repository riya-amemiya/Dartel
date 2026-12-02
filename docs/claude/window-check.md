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
`ctrl+shift+w` closes the tab, `ctrl+shift+n` opens a window, `ctrl+shift+1`
selects the first tab, `ctrl+shift+Left` and `ctrl+shift+Right` select the
previous and the next tab, `ctrl+shift+equal`, `ctrl+shift+minus`, and
`ctrl+shift+0` change the font size, `ctrl+shift+o` copies the last
output, `ctrl+shift+r` stops or resumes mouse reporting for the tab,
`ctrl+shift+p` opens the command palette, and `ctrl+shift+comma` opens the
settings window. The settings window opens at
the same place as the terminal window, so move it with `xdotool windowmove`
before clicking its controls. `xdotool search --name` does not match the
Japanese title, so list the windows with `xdotool search --name .` and take
the last id.
`xdotool search --name Dartel` prints one id for each window, and
`xdotool windowmove` puts them side by side. These are the default
shortcuts, and a loaded `[keys]` table replaces them. Set `HOME` to a
scratch directory and unset `XDG_CONFIG_HOME` and `XDG_STATE_HOME` for the
run, so the settings files stay out of the real home directory. Running on
macOS itself, with Metal, the system fonts, `pbcopy`, and the IME, cannot be
checked this way.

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
./target/debug/dartel focus 0
./target/debug/dartel title 1 build logs
./target/debug/dartel title 1
./target/debug/dartel close 1
```

`wait` after `send` waits for a command that ends after the input, so it
needs shell integration in the tab and prints `3` here. `focus`, `title`,
and `close` print nothing, and `list` and a screenshot show the active tab,
the label, and the tabs left. Without a window manager the window does not
take the input focus after `focus`, so only the change of the active tab can
be checked this way.

Images were checked in that window with these programs:

```sh
apt-get install -y -qq chafa libsixel-bin kitty
img2sixel image.png
chafa --format sixels image.png
chafa --format kitty image.png
kitten icat image.png
kitten icat animation.gif
"$DARTEL_BIN" icat image.png
```
