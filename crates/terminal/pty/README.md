# dartel-pty

PTY allocation and the start of a login shell or a program in it, in a start directory with the environment variables of Dartel. It also gives the shell named by `SHELL`, the window size of a terminal, resize and hangup, the check of the foreground job on the PTY, and the host name.

It is a crate of [Dartel](https://github.com/riya-amemiya/Dartel), a terminal emulator written in Rust, and is published to crates.io because [`dartel-mux`](https://crates.io/crates/dartel-mux) depends on it.

It depends on `rustix`.

It builds on macOS and Linux only.

## License

MIT, as in the [license of Dartel](https://github.com/riya-amemiya/Dartel/blob/main/LICENSE).
