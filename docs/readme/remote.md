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

## Exit status

`dartel key` exits with status 0 when it printed the key. It exits with status 1 and prints one line on standard error when the home directory is unknown, or when `identity.key` cannot be read, cannot be parsed, or cannot be written. A file that cannot be parsed is named with the line and the fault, as in `dartel: /home/user/.local/state/dartel/identity.key: line 1: the key is not base64`, and is left as it is.
