# dartel-term

The terminal state of Dartel: the screen, the scrollback, styles, modes, images with Unicode placeholders, the stack of kitty keyboard flags, the `Perform` implementation that `dartel-vt` drives, the answers to the queries XTGETTCAP and DECRQSS, the screen as JSON, the text written after a position, the list of the commands that ran with their exit codes and durations, the output of a watched command, the text of an output from its bytes, and the snapshot that rebuilds the state in a new `Term`.

It is a crate of [Dartel](https://github.com/riya-amemiya/Dartel), a terminal emulator written in Rust, and is published to crates.io because [`dartel-mux`](https://crates.io/crates/dartel-mux) depends on it.

It depends on `dartel-color`, `dartel-gif`, `dartel-image`, `dartel-jpeg`, `dartel-png`, `dartel-search`, `dartel-sixel`, `dartel-vt`, `dartel-webp`, `dartel-width`, and `hc-internal`.

## License

MIT, as in the [license of Dartel](https://github.com/riya-amemiya/Dartel/blob/main/LICENSE).
