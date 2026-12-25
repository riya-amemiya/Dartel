# Recording

`dartel record` saves what a shell prints to a file, and `dartel replay` plays the file back in the terminal that runs it. Both run in any terminal and need no Dartel window. Dartel puts no `dartel` command on `PATH`, so run them as `"$DARTEL_BIN" record` and `"$DARTEL_BIN" replay` or through the `dartel` function under [Control socket](control-socket.md).

```sh
dartel record FILE [COMMAND...]
dartel replay FILE [--speed N] [--idle SECONDS]
```

## Recording a session

`dartel record demo.cast` starts the shell named by `SHELL` in a pseudo terminal of its own, with the size of the terminal that runs the command. Without `SHELL`, it starts `/bin/zsh` on macOS and `/bin/sh` on Linux. `dartel record demo.cast vim notes.txt` starts the command after the file name, with its arguments, instead of the shell. The shell gets the environment of the command, so `DARTEL_SESSION` and `DARTEL_SOCKET` still name the tab it runs in. `DARTEL_RECORD` is `1` in it, and `dartel icat` then puts each image into the output, so the file holds the image itself.

- While the shell runs, the terminal is in raw mode. Every key goes to the shell, Ctrl+C and Ctrl+Z included, and everything the shell prints goes to the terminal as it is and to the file.
- The recording ends when the shell exits and its output ends. The terminal gets back the settings it had before the command, and the command prints `recording saved to FILE`.
- The command exits with the exit status of the shell. A shell ended by a signal gives 128 plus the number of the signal.
- When the terminal changes size, the shell gets the new size, and the file gets a resize event when the columns or the lines changed. The command checks the size each time it has waited a tenth of a second for keys, so a resize reaches the shell and the file up to a tenth of a second late. A change of the size in pixels alone reaches the shell without an event.
- An existing file is never replaced. The command prints `dartel: FILE: the file exists` and exits with status 1. A command that cannot be started prints its name and the error, exits with status 1, and leaves no file.
- Without a controlling terminal, the command prints `dartel: the terminal cannot be opened:` and the error, and exits with status 1.

## The file

The file is in the asciicast v2 format of asciinema, so asciinema and the other players of that format play it. The first line is a JSON object with the version, the width in columns, the height in lines, the Unix time of the start, and `SHELL` and `TERM` under `env` when they are set. Each following line is one event, an array of the seconds since the start with six decimals, a code, and a string.

```
{"version": 2, "width": 80, "height": 24, "timestamp": 1796174924, "env": {"SHELL": "/bin/sh", "TERM": "xterm-256color"}}
[0.000672, "o", "$ "]
[0.000874, "o", "echo hello\r\n"]
[0.000891, "o", "hello\r\n$ "]
[0.104827, "r", "120x40"]
```

- An `o` event holds what the shell printed in one read. The quote and the backslash are escaped, newline, carriage return, tab, backspace, and form feed take their short escapes, and the other control characters, DEL, and U+0080 to U+009F are written as `\u` and four hexadecimal digits. A character that two reads split is written whole in the event of the second read.
- Bytes that are not valid UTF-8 become U+FFFD in the file. The terminal still gets the bytes as the shell printed them.
- An `r` event holds the new size as columns, `x`, and lines.
- The keys are not recorded.

## Playing a recording

`dartel replay demo.cast` writes the output of the recording to standard output and waits the recorded pause before each event.

- `--speed N` divides every pause by `N`, which is a number above zero. `--speed 4` plays four times as fast.
- `--idle SECONDS` cuts every pause longer than `SECONDS` to `SECONDS` before the speed divides it. `--idle 0` writes the whole output without pauses.
- `--` ends the options, so a file whose name starts with `--` can follow it.
- The command writes only `o` events. It leaves the size of the terminal as it is, writes nothing for `r`, `i`, and `m` events, skips events with a code it does not know, and ignores header keys it does not know, such as `title` and `idle_time_limit`.
- Ctrl+C ends the command.
- A file that is not a recording, or a damaged line, is refused before anything is played. The command prints the file, the line number, and the reason, such as `dartel: demo.cast: line 8: the line is not valid JSON`, and exits with status 1. A line is refused when it is not UTF-8 or not JSON, when the first line is not an object with `version` 2 and whole numbers from 0 to 65535 as `width` and `height`, when an event is not an array of a number of seconds that is not negative, a string, and a string, when its time is earlier than the time of the line before, and when the size of an `r` event is not columns, `x`, and lines.
