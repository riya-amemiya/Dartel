# Remote mode

The remote mode lets a guest Dartel open a tab on a shell that runs on another machine, the host. The host lets in a guest by its public key, so each machine has a key pair of its own. `dartel connect` opens such a tab, as [Control socket](control-socket.md) explains, and makes the key pair below on its first connection when `dartel key` has not made it yet.

## Printing the public key

`dartel key` prints the public key of this machine on one line of base64. Dartel puts no `dartel` command on `PATH`, so run it as `"$DARTEL_BIN" key` or through the `dartel` function under [Control socket](control-socket.md).

```sh
$ dartel key
EY9jo4s72BDXASIt8ZNa3CsqSdYIBemDLd2hlp5LpH4=
```

The line is the form that a line of `authorized-keys.txt` on the host starts with, so the host adds it with `dartel serve allow` as it is. The command never prints the secret key. It takes no arguments, and any argument other than `--help` prints the usage and exits with status 2. No running Dartel is needed.

The key pair lives in `identity.key`, next to the kept settings in `$XDG_STATE_HOME/dartel`, or `~/.local/state/dartel` when the variable is unset. The file holds the secret key on its first line and the public key on its second, in base64. When the file is missing, `dartel key` makes a new key pair, creates the directory with mode `0700` when it is missing, writes the file with mode `0600`, and prints the new public key, so every later run prints the same key. Deleting the file makes a new key pair on the next run, and every host has to let in the new public key again.

## Hosting shells

`dartel serve` makes this machine a host. No daemon is installed: the host runs only after `dartel serve` starts it, as a tmux server does, and `dartel serve install` adds a start at every login. These steps let a guest open a tab on the host for the first time.

1. On the guest, print its public key:

   ```sh
   guest$ dartel key
   EY9jo4s72BDXASIt8ZNa3CsqSdYIBemDLd2hlp5LpH4=
   ```

2. On the host, let that key in, with a name for the guest:

   ```sh
   host$ dartel serve allow EY9jo4s72BDXASIt8ZNa3CsqSdYIBemDLd2hlp5LpH4= laptop
   laptop may connect from now on
   ```

3. On the host, start the host:

   ```sh
   host$ dartel serve
   the host listens on 0.0.0.0:7422
   ```

4. On the guest, open a tab on a shell of the host:

   ```sh
   guest$ dartel connect host.example
   ```

`dartel serve allow KEY [NAME]` adds the key to `authorized-keys.txt` next to `identity.key`, with `NAME` as a comment, and refuses a line that is not a public key and a key that is already in the file. The host reads the file again for every connection, so a key added while it runs lets the guest in at its next connection without a restart.

`dartel serve` starts the host in the background, waits until it listens, prints the address and the port, and returns. The host listens on `remote.bind` and `remote.port` of the [settings](settings.md), `0.0.0.0` and `7422` by default, and keeps running after the terminal or the window that started it is closed, with or without a guest, until `dartel serve stop` or a reboot. When a host already runs for this user, `dartel serve` prints `a host already listens on` with its address and starts no second one. `dartel serve --foreground` runs the same host in the terminal until it is stopped, which the start at login uses.

`dartel serve stop` stops the host and ends every shell that it started, and prints `the host stopped`, or `no host runs` when none was running.

The [command palette](shortcuts.md) has Start Remote Host and Stop Remote Host, which do what `dartel serve` and `dartel serve stop` do and show the line, or the reason of a failure, as a notice at the bottom of the window. A host started this way also keeps running after the window closes. On macOS both are in the Shell menu. They have no shortcut until one is set in the `[keys]` table as `start-host` and `stop-host`.

`dartel serve install` starts the host at every login. On macOS it writes the LaunchAgent `~/Library/LaunchAgents/com.tokidux.dartel.serve.plist` and loads it with `launchctl`, and on Linux it writes the systemd user unit `dartel-serve.service` under `$XDG_CONFIG_HOME/systemd/user` or `~/.config/systemd/user` and enables and starts it with `systemctl --user`. Both run `dartel serve --foreground` with the path of the `dartel` that ran `install`, so run it again after moving Dartel.

## Exit status

`dartel serve` and its forms exit with status 0 when the host started or already ran, stopped or was not running, when the key was added, and when the start at login was installed. They exit with status 1 and print one line on standard error when the host cannot start, such as for a port in use, with the reason, when the key is not a public key or is already authorized, when a file cannot be read or written, when `launchctl` or `systemctl` fails, or when the home directory is unknown. Wrong arguments print the usage and exit with status 2.

`dartel key` exits with status 0 when it printed the key. It exits with status 1 and prints one line on standard error when the home directory is unknown, or when `identity.key` cannot be read, cannot be parsed, or cannot be written. A file that cannot be parsed is named with the line and the fault, as in `dartel: /home/user/.local/state/dartel/identity.key: line 1: the key is not base64`, and is left as it is.
