# Code taken from happy-cracking and umt_rust

`hc-internal` is the search foundation of happy-cracking, published as a
crate. `dartel-vt`, `dartel-search`, and `dartel-grep` depend on it for these
items.

| `hc-internal` item | Dartel use |
| --- | --- |
| `grep::bytes::decode` | UTF-8 decoding in `dartel-vt` |
| `grep::regex::RegexMatcher` | `dartel_search::Query` |
| `grep::searcher::split_chunks` | Line-aligned chunks of `dartel_search::find_all` |
| `re::Regex` | URL detection of `dartel_search::url_at` |
| `walker::tree_threads` | `dartel-search` worker count and `dartel grep` walker threads, at most 6 on macOS |
| `walker::WalkBuilder` | Parallel walk of `dartel grep` through `build_parallel`, with the default ignore rules |
| `grep::regex::RegexMatcherBuilder` | Matcher of `dartel grep`, with `-i` as `case_insensitive` and `-F` as `fixed_strings` |
| `grep::searcher::Searcher` | Line search of each file in `dartel grep`, stopped at a NUL byte by `BinaryDetection::quit` |
| `grep::printer::StandardBuilder` | Output of `dartel grep` into one buffer per walker thread, `NoColor` or `Ansi` over a `Vec<u8>`, written to standard output under a lock once per file, with `ColorSpecs` and an OSC 8 `HyperlinkConfig` on a terminal |

`decode` and the `memmem` path that `RegexMatcher` takes under smart case with
an uppercase letter came from Dartel. Both were faster than what `hc-internal`
had, so they were moved into happy-cracking, and `hrg` runs them too.

`hc-internal` exports no function for one design, so Dartel rewrote it.

| happy-cracking source under `crates/hc-internal/src/` | Dartel use |
| --- | --- |
| Bitmask scans in `grep/searcher/bitcount.rs` | `dartel_vt::scan::printable_run` |

`umt_rust` is a direct dependency of `dartel-color`, `dartel-term`,
`dartel-config`, `dartel-clipboard`, and `dartel-remote`. In `dartel-color`,
`umt_hexa_to_rgba` parses OSC color specifications and the colors of the
settings file, and in `dartel-term`, `umt_from_base64` decodes OSC 52
clipboard payloads and `umt_to_base64` encodes the reply to an OSC 52 query.
`umt_to_base64` also encodes the text that `dartel clipboard copy` sends in
OSC 52, and `umt_escape_html` escapes the executable path in the launchd plist
that `dartel-remote` writes. In `dartel-config`,
`umt_damerau_levenshtein_distance` picks the close name that an unknown key,
action, shade, modifier, key name, or language code suggests,
`umt_fuzzy_search` picks the installed family that a missing font suggests,
and `umt_get_contrast_ratio` measures the contrast of the foreground and the
cursor on the background. `umt_rust` encodes and decodes base64 only as UTF-8
text, so the images of kitty graphics and iTerm2, the key files of the remote
mode, and the OSC 52 answers that `dartel clipboard paste` reads, which may
hold bytes that are not UTF-8, go through `dartel-base64`.
