# dartel-term

The terminal state of Dartel: the screen, the scrollback, styles, modes, images with Unicode placeholders, the stack of kitty keyboard flags, the `Perform` implementation that `dartel-vt` drives, and the snapshot that rebuilds the state in a new `Term`.

It is a crate of [Dartel](https://github.com/riya-amemiya/Dartel), a terminal emulator written in Rust, and is published to crates.io because [`dartel-mux`](https://crates.io/crates/dartel-mux) depends on it.

It depends on `dartel-base64`, `dartel-color`, `dartel-gif`, `dartel-image`, `dartel-inflate`, `dartel-jpeg`, `dartel-png`, `dartel-search`, `dartel-sixel`, `dartel-vt`, `dartel-webp`, and `dartel-width`.

## License

MIT, as in the [license of Dartel](https://github.com/riya-amemiya/Dartel/blob/main/LICENSE).
