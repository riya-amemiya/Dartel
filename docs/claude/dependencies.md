# Dependencies

| Crate | Purpose |
| ----- | ------- |
| `hc-internal` | UTF-8 decoding in the parser, the matcher, chunk split, and worker count of scrollback search, URL detection in scrollback, the walker, searcher, and printer of `dartel grep`, the find and fd command lines of `dartel find`, the argument parsing of every subcommand, and the Mac Roman decoding of font names |
| `memmap2` | Memory maps of the font files in `dartel-font` |
| `muda` | macOS menu bar, a dependency of the `dartel` crate on macOS only |
| `rustix` | PTY, termios, and process calls |
| `snow` | Noise XX handshake and transport encryption of the remote mode, in `dartel-remote` |
| `swash` | Ligature shaping |
| `wgpu` | GPU rendering |
| `winit` | Window and input events |
