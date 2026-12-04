# Clipboard

`dartel clipboard copy` puts its standard input on the clipboard, and `dartel clipboard paste` writes the clipboard to its standard output. Both talk to the terminal through OSC 52, so they run in any terminal that speaks OSC 52 and need no Dartel window. Dartel puts no `dartel` command on `PATH`, so run them as `"$DARTEL_BIN" clipboard` or through the `dartel` function under [Control socket](control-socket.md).

```sh
dartel clipboard copy
dartel clipboard paste
```

```sh
dartel clipboard copy < notes.txt
dartel clipboard paste | wc -l
```

Both commands send their sequences to the controlling terminal and read its answer from there, so `copy` works at the end of a pipe and `paste` at its start. In a shell on another machine reached over ssh, the clipboard is the one of the machine the terminal runs on, and the commands need a `dartel` binary on the machine they run on. They use the clipboard and never the primary selection, which a selection in a Dartel window sets on Linux, as [Selection](selection.md) explains.

## Copying

`dartel clipboard copy` reads standard input to its end and sends it to the terminal as `OSC 52 ; c ; base64 ST`. Empty input sends an empty clipboard.

- Input that is not UTF-8 is refused, because Dartel drops an OSC 52 text that does not decode to UTF-8. The command prints `dartel: the input is not UTF-8 text` and exits with status 1.
- Input longer than 12582906 bytes is refused, because its sequence would pass the 16 MiB that Dartel keeps of one OSC string. The command prints `dartel: the input is longer than 12582906 bytes, the most that one clipboard sequence carries` and exits with status 1.
- A refused input sends nothing to the terminal.

## Pasting

`dartel clipboard paste` sends `OSC 52 ; c ; ? ST`, reads the answer in raw mode, and writes the decoded bytes to standard output as they are, without a newline after them. It takes an answer that ends with BEL or ST, whatever selection it names.

- The terminal has to allow programs to read the clipboard. In Dartel, that is the setting `clipboard.read`, which is off by default. See [Settings](settings.md).
- When nothing arrives for two seconds, the command prints `dartel: the terminal did not answer the clipboard query, and it must allow programs to read the clipboard` and exits with status 1. The two seconds start again with every read that brings bytes.
- Keys typed while the command waits stay out of the output. When bytes arrived before the answer, or after it in the same read, the command still writes the clipboard and prints `dartel: dropped input that arrived around the clipboard reply, such as typed keys`.
- An answer whose data is not base64 is refused with `dartel: the terminal answered the clipboard query with damaged data`. An answer whose OSC string is longer than 16777216 bytes is refused with `dartel: the terminal answered the clipboard query with an OSC string longer than 16777216 bytes`, as soon as it passes that length. Both exit with status 1 and write nothing to standard output.

## Exit status

Both commands exit with status 0 when they succeed and with status 1 after any of the messages above, or when the controlling terminal cannot be opened, in which case they print the error.
