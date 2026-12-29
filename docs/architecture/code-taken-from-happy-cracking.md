# Code taken from happy-cracking

`hc-internal` is the search foundation of happy-cracking, published as a
crate. `dartel-search`, `dartel-term`, `dartel-image`, `dartel-png`,
`dartel-grep`, `dartel-find`, `dartel-font`, `dartel-render`,
`dartel-remote`, `dartel-record`, `dartel-control`, `dartel-icat`,
`dartel-clipboard`, and `dartel-mux` depend on it for these items.

| `hc-internal` item | Dartel use |
| --- | --- |
| `grep::regex::RegexMatcher` | `dartel_search::Query` |
| `grep::searcher::split_chunks` | Line-aligned chunks of `dartel_search::find_all`, `dartel_search::find_from`, and `dartel_search::find_before` |
| `re::Regex` | URL detection of `dartel_search::url_at` |
| `inflate::zlib` | zlib payloads of kitty graphics in `dartel-term` and the image data of `dartel-png`, each up to an output limit |
| `inflate::zlib_deflate` | The image data of the PNG that `dartel_png::encode` writes for `dartel screenshot` |
| `crc32::checksum` | The checksum of every chunk that `dartel-png` reads or writes |
| `walker::tree_threads` | `dartel-search` worker count and `dartel grep` walker threads, at most 6 on macOS |
| `walker::WalkBuilder` | Parallel walk of `dartel grep` through `build_parallel`, with the default ignore rules |
| `grep::regex::RegexMatcherBuilder` | Matcher of `dartel grep`, with `-i` as `case_insensitive` and `-F` as `fixed_strings` |
| `grep::searcher::Searcher` | Line search of each file in `dartel grep`, stopped at a NUL byte by `BinaryDetection::quit` |
| `grep::printer::StandardBuilder` | Output of `dartel grep` into one buffer per walker thread, `NoColor` or `Ansi` over a `Vec<u8>`, written to standard output under a lock once per file, with `ColorSpecs` and an OSC 8 `HyperlinkConfig` on a terminal |
| `find::run` with `Positionals::Pattern` | `dartel find`, which runs the find and fd command lines of `hfd` under the name `dartel find`, so a bare first word is the pattern |
| `args::Reader` | The options of `dartel grep`, `dartel replay`, and the commands of the control socket, which `parse` of `dartel-grep`, `replay_options` of `dartel-record`, and `options` in `remote/parse.rs` of `dartel-control` read one token at a time. Each of them matches the tokens itself and writes its own messages, refuses a value joined to an option with `=`, and takes `--` as the end of the options. `dartel grep` refuses two letters in one word, and the other two read a word with one dash as a plain word |
| `encoding::decode_all` with `MACINTOSH` | Family and PostScript names in Mac Roman, read by `sfnt.rs` of `dartel-font` |
| `ucd::grapheme_break` and `ucd::general_category` | Cluster boundaries and the characters that shaping ignores, in `cluster.rs` of `dartel-font` |
| `ucd::decompose` and `ucd::compose` | Decomposed and composed forms of a cluster that `cluster.rs` of `dartel-font` maps to glyphs |
| `ucd::grapheme_break` and `ucd::GB_TABLE` | Whether a character joins the cell before the cursor while mode 2027 is on, in `screen/write.rs` of `dartel-term` |
| `ucd::lookup_property_name` and `ucd::property_ranges` | The ranges of the Emoji property, which decide whether U+FE0F widens a cell while mode 2027 is on, in `screen/write.rs` of `dartel-term` |
| `noise::noise::Handshake`, `Transport`, and `Keypair` | Noise XX handshake, transport encryption, and key pairs of `transport.rs` in `dartel-remote` |
| `base64::encode` and `base64::decode` | The Base64 of OSC 52 in `dartel-term`, `dartel-clipboard`, and `dartel-mux`, the payloads of kitty graphics and iTerm2 images in `dartel-term` and `dartel-icat`, and the text of the keys of `dartel-remote` |
| `json::parse` and `json::Value` | The header and event lines of a recording, which `reader.rs` of `dartel-record` reads |
| `json::to_string` and `json::ToJson` | The screen of a tab for `dartel read --json`, which `json.rs` of `dartel-term` writes |
| `par::run` | The threads that scale the lines of an image in `scale.rs` of `dartel-image` |
| `walker::glob::FnvMap` | The glyph cache of `Scene` in `dartel-render` for the characters outside ASCII, keyed by character and face |
| `memchr::memmem::Finder` | The text that `dartel wait --text` looks for, in `find/watch.rs` of `dartel-term` |
| `memchr::memchr` and `memchr::memrchr` | The line ends around the blocks of `dartel_search::find_before` |

The `memmem` path that `RegexMatcher` takes under smart case with an uppercase
letter came from Dartel. It was faster than what `hc-internal` had, so it was
moved into happy-cracking, and `hrg` runs it too. The UTF-8 decoder came from
Dartel as well. It is now the crate `decodin`, which `dartel-vt` and `hrg`
both run.

`hc-internal` exports no function for one design, so Dartel rewrote it.

| happy-cracking source under `crates/hc-internal/src/` | Dartel use |
| --- | --- |
| Bitmask scans in `grep/searcher/bitcount.rs` | `dartel_vt::scan::printable_run` |
