# Code taken from happy-cracking

`hc-internal` is the search foundation of happy-cracking, published as a
crate. `dartel-vt`, `dartel-search`, `dartel-grep`, `dartel-find`,
`dartel-font`, `dartel-record`, `dartel-mux`, `dartel-control`,
`dartel-remote`, and the `dartel` crate depend on it for these items.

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
| `find::run` with `Positionals::Pattern` | `dartel find`, which runs the find and fd command lines of `hfd` under the name `dartel find`, so a bare first word is the pattern |
| `args::parse` with `args::Command` tables | Argument parsing of every subcommand. The `DARTEL` table in `arguments.rs` of the `dartel` crate nests `COMMAND` of `dartel-grep`, `dartel-mux`, and `serve` of `dartel-remote`, `RECORD` and `REPLAY` of `dartel-record`, and the tables of the control socket commands of `dartel-control`. `main.rs` prints the hand-written help of a command on `Stop::Help`, and `find` is a raw command whose words reach `find::run` as they are |
| `encoding::decode_all` with `MACINTOSH` | Family and PostScript names in Mac Roman, read by `sfnt.rs` of `dartel-font` |

`decode` and the `memmem` path that `RegexMatcher` takes under smart case with
an uppercase letter came from Dartel. Both were faster than what `hc-internal`
had, so they were moved into happy-cracking, and `hrg` runs them too.

`hc-internal` exports no function for one design, so Dartel rewrote it.

| happy-cracking source under `crates/hc-internal/src/` | Dartel use |
| --- | --- |
| Bitmask scans in `grep/searcher/bitcount.rs` | `dartel_vt::scan::printable_run` |
