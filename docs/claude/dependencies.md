# Dependencies

| Crate | Purpose |
| ----- | ------- |
| `egui` | Controls of the settings window, built without its default fonts |
| `egui-wgpu` | Drawing of the settings window with wgpu, in `dartel-render` |
| `egui-winit` | Input of the settings window, built without its clipboard |
| `fontdb` | System font discovery and fallback lookup |
| `hc-internal` | UTF-8 decoding in the parser, the matcher, chunk split, and worker count of scrollback search, and the walker, searcher, and printer of `dartel grep` |
| `memchr` | Byte and substring search |
| `muda` | macOS menu bar, a dependency of the `dartel` crate on macOS only |
| `regex` | URL detection in scrollback |
| `rustix` | PTY, termios, and process calls |
| `snow` | Noise XX handshake and transport encryption of the remote mode, in `dartel-remote` |
| `swash` | Glyph rasterization and ligature shaping |
| `umt_rust` | Hex color parsing for OSC sequences and settings, base64 decoding and encoding of OSC 52 text, the escaping of the launchd plist, and in `dartel-config` the suggestions of close names, the closest installed font, and contrast ratios |
| `unicode-width` | Character cell width |
| `wgpu` | GPU rendering |
| `winit` | Window and input events |
