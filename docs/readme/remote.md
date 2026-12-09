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

## Saved hosts

`remote.hosts` in the [settings](settings.md) keeps hosts under names of their own, each with an address in the form that `dartel connect` takes, such as `box.local`, `box.local:2200`, or `[fd7a:115c:a1e0::1]:2222`. The list lives in the TOML file and in the Remote section of the settings window, where a row is added with Add a host, edited in its name and address fields, and removed with its Remove button.

The command palette lists every saved host as Connect to NAME, with the address on the right. Typing filters them by the name, by the words Connect to, or by the address. Enter on a host opens a remote tab to it in the same window, as `dartel connect ADDRESS` does, and an address without a port uses `remote.port`.

While the active tab is a remote tab, the palette also offers Save This Host…, with the address of the tab on the right, unless the list already has an entry for the same host at the same port, an address without a port counting as `remote.port`. A local tab never offers it. Enter on it opens a prompt for the name at the bottom of the window, filled with the address. Enter saves the host at the end of the list with the name in the prompt, or with the address when the prompt is empty, and Escape cancels. The address is saved with its port, such as `box.local:7422`. The save goes through the same path as a change in the settings window, so it is kept for the next start and reaches every running Dartel, and the settings window keeps a record of the change. A name that the list already has is refused with a notice that gives the reason in English.

## Exit status

`dartel key` exits with status 0 when it printed the key. It exits with status 1 and prints one line on standard error when the home directory is unknown, or when `identity.key` cannot be read, cannot be parsed, or cannot be written. A file that cannot be parsed is named with the line and the fault, as in `dartel: /home/user/.local/state/dartel/identity.key: line 1: the key is not base64`, and is left as it is.
