# Links

Text printed inside an OSC 8 link is underlined. A click with Command on macOS, or with Ctrl+Shift on Linux, opens what is under the pointer through `open` or `xdg-open`. Dartel looks for these in order:

1. An OSC 8 link, which opens when its scheme is `http`, `https`, `ftp`, `file`, or `mailto`. A link with another scheme opens nothing. When a tab, or a pane of a split tab, shows more than 49,149 different links including its scrollback, the oldest rows can lose theirs
2. A URL in the text that starts with `http://`, `https://`, `ftp://`, or `file://`
3. A path to a file or directory that exists. `~` stands for the home directory, and a trailing `:line` or `:line:column` is dropped. A relative path starts from the directory reported with OSC 7 and is not opened without one

A `file://` link or URL whose host is empty, `localhost`, or the host name of this machine opens as a path. Dartel decodes the percent-encoded bytes of the path and opens the file or directory only when it exists. A `file://` URL with another host, and a URL with any other scheme, goes to `open` or `xdg-open` as it is.

While Command on macOS, or Ctrl+Shift on Linux, is held, the cells of what a click would open under the pointer are shaded and underlined in the bright blue of the palette, so the extent of a link, a URL, or a path shows before the click, and the pointer turns into a pointing hand. Nothing is shaded where a click would open nothing, and the pointer stays the text cursor there.

A right click over what a click would open adds Open Link and Copy Link to the [context menu](context-menu.md). Open Link opens it the same way, and Copy Link copies the URL or the path to the clipboard.

## dartel grep

`dartel grep [-i] [-F] [--] PATTERN [PATH...]` searches the files under each path, or under the current directory, for lines that match a regular expression, and prints each line as `path:line:text`. It needs no running Dartel and works in any terminal. Hidden files and the files that `.ignore` names, and inside a Git repository `.gitignore`, are skipped, and a file stops being searched at its first NUL byte. Files are searched on several threads, so the order of files can change from one run to the next, but the lines of one file always come out together. `-i` ignores case, `-F` takes the pattern as a fixed string, and `--` ends the options, so a pattern can start with `-`. When standard output is a terminal, the path and line number of each match are an OSC 8 link to `file://` with the host name and the absolute path of the file, and the path, the line number, and the match are colored. In a pipe the output is plain text. The exit status is 0 when a line matched, 1 when none did, and 2 after an error such as a bad pattern or a path that does not exist. Dartel puts no `dartel` command on `PATH`, so run it as `"$DARTEL_BIN" grep` from a shell that Dartel started.

```console
$ "$DARTEL_BIN" grep -i todo src
src/main.rs:12:    // TODO: handle resize
```

## dartel find

`dartel find [OPTIONS] [PATTERN] [PATH...]` lists the entries under each path, or under the current directory, whose name matches a regular expression, with the command line of fd 10.4.2. It runs the file walker of `hfd` from happy-cracking and reads a command line the way `hfd` does, so [the guide of hfind](https://github.com/riya-amemiya/happy-cracking/blob/main/docs/readme/hfind.md) describes every option. It needs no running Dartel and works in any terminal. Without `-H` and `-I`, hidden entries and the paths that `.ignore`, `.fdignore`, and inside a Git repository `.gitignore` name are skipped. A pattern with an uppercase letter is case sensitive, and a directory is printed with a trailing `/`. A command line that holds a find primary such as `-name` or `-type` is read as find syntax instead, so `dartel find src -type f -name '*.rs'` works too, and `--` before a word searches for it as a pattern. `--hyperlink` makes each result an OSC 8 link to its file while the output is colored, so a click opens it. `--help` prints every option, and `--version` prints `dartel find` and the version of the `hc-find` package of happy-cracking. In fd syntax the exit status is 0 when the search finished, also without results, 1 after an error or when `-q` found nothing, and 2 when the options do not parse. Dartel puts no `dartel` command on `PATH`, so run it as `"$DARTEL_BIN" find` from a shell that Dartel started.

```console
$ "$DARTEL_BIN" find -e rs main src
src/main.rs
```
