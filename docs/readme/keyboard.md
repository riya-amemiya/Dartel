# Keyboard

Dartel implements the kitty keyboard protocol. An application sets the enhancement flags 1, 2, 4, 8, and 16 with `CSI > flags u` and `CSI = flags ; mode u`, restores them with `CSI < number u`, and reads them with `CSI ? u`. The primary screen and the alternate screen each keep a stack of 16 entries. Caps Lock and Num Lock are not reported as modifiers, and media keys are not reported.

On macOS, the left Option key is Meta by default. `keyboard.option-as-meta` in the [settings](settings.md), or Option as Meta under General in the settings window, makes the left, the right, both, or neither Option key Meta. A key pressed with an Option key that is Meta sends ESC before the character that the key types without Option, so Option+B sends `\x1b` and `b`, and under the kitty keyboard protocol it is reported with the Alt modifier. An Option key that is not Meta types the characters of the keyboard layout, as it does in other macOS programs. A change applies to every open window at once. On Linux, Alt is always Meta, and the setting is kept in the file but changes nothing.

On macOS, Secure Keyboard Entry in the Dartel menu, the command palette, or a shortcut given to `secure-input` in the [settings](settings.md) turns on the Secure Input of macOS, which keeps other programs from reading the keys typed into Dartel. The menu item carries a check mark while it is on. Dartel holds it only while one of its windows has the focus, gives it back while another program is in front, takes it again when a Dartel window gets the focus, and gives it back before it quits. It is off at every start, and it has no shortcut by default. On Linux the action does nothing, and the command palette does not list it.

## Showing the bytes of a key

`dartel show-key` prints the bytes that the terminal sends for each key press, in the terminal that runs it. Dartel puts no `dartel` command on `PATH`, so run it as `"$DARTEL_BIN" show-key` or through the `dartel` function under [Control socket](control-socket.md).

```console
$ dartel show-key
Press keys to see the bytes they send. Press Ctrl+C or Ctrl+D to quit.
\x1b[A
a
\\
\x20
\xc3\xa9
\x04
```

- The command prints one line for each read from the terminal, which usually holds the bytes of one key press. A byte from `!` to `~` is shown as it is, except the backslash, which is shown as `\\`. Every other byte, the space included, is shown as `\x` and two lowercase hexadecimal digits.
- Ctrl+C or Ctrl+D pressed alone ends the command after its line is shown, and the terminal gets back the settings it had before the command.
- `dartel show-key --kitty` pushes the kitty keyboard flag 8, which reports every key as an escape code, with `CSI > 8 u` before the first key, and pops it with `CSI < 1 u` at the end, so each line shows the `CSI u` form of the key. Ctrl+C and Ctrl+D end the command in that form too, as `\x1b[99;5u` and `\x1b[100;5u`, with Caps Lock or Num Lock on or off.
- The command reads the keys from the controlling terminal. When standard input is not a terminal, it prints `dartel: standard input is not a terminal` and exits with status 1.
