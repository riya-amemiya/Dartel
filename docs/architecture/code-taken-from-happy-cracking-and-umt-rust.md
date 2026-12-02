# Code taken from happy-cracking and umt_rust

`hc-internal` is the search foundation of happy-cracking, published as a
crate. `dartel-vt` and `dartel-search` depend on it for these items.

| `hc-internal` item | Dartel use |
| --- | --- |
| `grep::bytes::decode` | UTF-8 decoding in `dartel-vt` |
| `grep::regex::RegexMatcher` | `dartel_search::Query` |
| `grep::searcher::split_chunks` | Line-aligned chunks of `dartel_search::find_all` |
| `walker::tree_threads` | `dartel-search` worker count, at most 6 on macOS |

`decode` and the `memmem` path that `RegexMatcher` takes under smart case with
an uppercase letter came from Dartel. Both were faster than what `hc-internal`
had, so they were moved into happy-cracking, and `hrg` runs them too.

`hc-internal` exports no function for one design, so Dartel rewrote it.

| happy-cracking source under `crates/hc-internal/src/` | Dartel use |
| --- | --- |
| Bitmask scans in `grep/searcher/bitcount.rs` | `dartel_vt::scan::printable_run` |

`umt_rust` is a direct dependency of `dartel-color` and `dartel-term`. In
`dartel-color`, `umt_hexa_to_rgba` parses OSC color specifications and the
colors of the settings file, and in `dartel-term`, `umt_from_base64` decodes
OSC 52 clipboard payloads. The reply to an OSC 52 query is encoded with
`dartel_base64::encode`, not with `umt_rust`.
