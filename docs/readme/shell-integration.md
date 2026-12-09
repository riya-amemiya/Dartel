# Shell integration

A shell tells Dartel where prompts and output are by printing these sequences.

| Sequence | Meaning | What Dartel does with it |
| --- | --- | --- |
| `OSC 133 ; A` | A prompt starts | The prompt shortcuts scroll to the previous and the next prompt, and the progress line of the tab goes away |
| `OSC 133 ; C` | The output of a command starts | The output shortcut copies the output of the command, and the tab shows the blue dot of a running command |
| `OSC 133 ; C ; cmdline_url=text` | The same, with the command line in percent-encoded UTF-8 | Run Command Again types the command line again |
| `OSC 133 ; D ; code` | The command ended with this exit code | A bar in the bright red color marks the prompt of a command whose code is not 0 |
| `OSC 7 ; file://host/path` | The working directory | A new tab or window starts there when the host is this machine |

The OSC 133 marks are ignored on the alternate screen.

Dartel carries scripts that print these sequences for zsh, bash, and fish. A shell that Dartel starts has `DARTEL_BIN` set to the absolute path of the Dartel executable, and `dartel shell NAME` prints the script for the shell `NAME`. Add the line for your shell to its startup file. The line does nothing in a shell that Dartel did not start.

| Shell | File | Line |
| --- | --- | --- |
| zsh | `~/.zshrc` | `[[ -n $DARTEL_BIN ]] && eval "$("$DARTEL_BIN" shell zsh)"` |
| bash | `~/.bash_profile` | `[ -n "$DARTEL_BIN" ] && eval "$("$DARTEL_BIN" shell bash)"` |
| fish | `~/.config/fish/config.fish` | `test -n "$DARTEL_BIN"; and "$DARTEL_BIN" shell fish \| source` |

Dartel starts the shell as a login shell, so bash reads `~/.bash_profile`. The line can go in `~/.bashrc` instead when `~/.bash_profile` sources it. A program set in `shell.program` of the [settings](settings.md) starts as it is, so bash set there reads `~/.bashrc`, and `~/.bash_profile` only with `--login` in `shell.arguments`.

The scripts print `OSC 133 ; A` before each prompt, `OSC 133 ; C` before a command runs, `OSC 133 ; D` after a command ran, and `OSC 7` when the shell starts and when the working directory changes. An empty command line prints no `OSC 133 ; D`. The scripts add hooks with `add-zsh-hook` in zsh, through `PROMPT_COMMAND` and `PS0` in bash, and through the `fish_prompt` and `fish_preexec` events in fish, so existing hooks and the look of the prompt stay as they were. Loading a script twice adds no second hook.

The zsh and fish scripts add the command line to `OSC 133 ; C` as `cmdline_url`, the form kitty also reads. The bash script leaves it out, because `PS0` runs before bash hands the command line to any hook, so Run Command Again does nothing in bash.

The bash script needs bash 4.4 or later for `OSC 133 ; C` and `OSC 133 ; D`, because it detects a command through `PS0`. With an older bash, the output shortcut and the bar of a failed command do nothing, and the prompt shortcuts and `OSC 7` still work.

## Completion

The scripts also make the shell complete the `dartel` subcommands, for a command named `dartel` and for `"$DARTEL_BIN"`. A command named `dartel` is the `dartel` function under [Control socket](control-socket.md) or a `dartel` executable on `PATH`.

- The first word completes to the subcommands, `--help`, and `--version`, and zsh and fish show what each one does.
- Each subcommand completes its options, and `config`, `shell`, and `clipboard` complete the words they take, such as `save` and `load`.
- Where a subcommand takes a file or a directory, the shell completes its names, and the host of `connect` completes to the host names that the shell knows.
- Where `read`, `send`, `wait`, `focus`, `close`, or `title` takes a tab id, the completion runs `"$DARTEL_BIN" list` and offers the ids of the open tabs, so it offers none while the control socket is closed. zsh and fish show the title of each tab, or its working directory when it has no title.
- In zsh and fish, the words after the file of `record` and the command of `open` complete as that command does. bash completes the name of the command after the file of `record`.

In zsh, the script registers the completion with `compdef`, so the line in `~/.zshrc` has to come after `compinit`. In bash, a word that has no completion of its own completes to file names.
