# Links

Text printed inside an OSC 8 link is underlined. A click with Command on macOS, or with Ctrl+Shift on Linux, opens what is under the pointer through `open` or `xdg-open`. Dartel looks for these in order:

1. An OSC 8 link, which opens when its scheme is `http`, `https`, `ftp`, `file`, or `mailto`. A link with another scheme opens nothing
2. A URL in the text that starts with `http://`, `https://`, `ftp://`, or `file://`
3. A path to a file or directory that exists. `~` stands for the home directory, and a trailing `:line` or `:line:column` is dropped. A relative path starts from the directory reported with OSC 7 and is not opened without one

While Command on macOS, or Ctrl+Shift on Linux, is held, the cells of what a click would open under the pointer are shaded and underlined in the bright blue of the palette, so the extent of a link, a URL, or a path shows before the click. Nothing is shaded where a click would open nothing.
