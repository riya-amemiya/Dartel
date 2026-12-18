# dartel-tty

The controlling terminal, its raw mode behind a guard that restores the saved attributes when it is dropped, and reads with an optional timeout.

It is a crate of [Dartel](https://github.com/riya-amemiya/Dartel), a terminal emulator written in Rust, and is published to crates.io because [`dartel-mux`](https://crates.io/crates/dartel-mux) depends on it.

It depends on `rustix`.

It builds on macOS and Linux only.

## License

MIT, as in the [license of Dartel](https://github.com/riya-amemiya/Dartel/blob/main/LICENSE).
