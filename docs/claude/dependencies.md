# Dependencies

| Crate | Purpose |
| ----- | ------- |
| `decodin` | UTF-8 decoding in the parser of `dartel-vt` |
| `hc-internal` | The matcher, chunk split, and worker count of scrollback search, URL detection in scrollback, the walker, searcher, and printer of `dartel grep`, the find and fd command lines of `dartel find`, the reading of the options of `dartel grep`, `dartel replay`, and the commands of the control socket, the zlib decoding of kitty graphics payloads and PNG image data, the zlib compression of the PNG that `dartel screenshot` writes, the Mac Roman decoding of font names, and the grapheme classes, general categories, and canonical decomposition and composition that the cluster parser of ligature shaping reads, the Noise XX handshake and transport encryption of the remote mode in `dartel-remote`, the JSON parsing of the lines of a recording in `dartel-record`, the hash map of the glyph cache of `dartel-render` for the characters outside ASCII, the threads that scale an image in `dartel-image`, and the Base64 of OSC 52, kitty graphics, iTerm2 images, and the keys of `dartel-remote` |
| `libfuzzer-sys` | The libFuzzer entry point and runtime of the fuzz targets, a dependency of the `fuzz` workspace only, which no crate of the root workspace depends on |
| `memmap2` | Memory maps of the font files in `dartel-font` |
| `muda` | macOS menu bar, a dependency of the `dartel` crate on macOS only |
| `rustix` | PTY, termios, and process calls |
| `tomlstone` | The TOML parser of the settings file in `dartel-config` |
| `wgpu` | GPU rendering |
| `winit` | Window and input events |
