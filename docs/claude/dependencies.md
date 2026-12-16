# Dependencies

| Crate | Purpose |
| ----- | ------- |
| `egui` | Controls of the settings window, built without its default fonts |
| `egui-wgpu` | Drawing of the settings window with wgpu, in `dartel-render` |
| `egui-winit` | Input of the settings window, built without its clipboard |
| `fontdb` | System font discovery and fallback lookup |
| `hc-internal` | UTF-8 decoding in the parser, the matcher, chunk split, and worker count of scrollback search, URL detection in scrollback, and the walker, searcher, and printer of `dartel grep` |
| `memchr` | Byte and substring search |
| `muda` | macOS menu bar, a dependency of the `dartel` crate on macOS only |
| `rustix` | PTY, termios, and process calls |
| `snow` | Noise XX handshake and transport encryption of the remote mode, in `dartel-remote` |
| `swash` | Glyph rasterization and ligature shaping |
| `unicode-width` | Character cell width |
| `wgpu` | GPU rendering |
| `winit` | Window and input events |
