# Search

`Term::search` flattens scrollback and screen into one byte buffer. A row that
is not `wrapped` ends with `\n`, so a match can cross a soft wrap and cannot
cross a hard line break. Byte offsets of matches are mapped back to line and
column, which accounts for wide characters and combining marks.

```mermaid
flowchart LR
    rows["Rows of scrollback and screen"] --> flat["One byte buffer with row start offsets"]
    flat --> big{"1 MiB or more and two or more workers"}
    big -- no --> single["Scan on the calling thread"]
    big -- yes --> split["Split at line terminators"]
    split --> workers["Scoped threads, one per chunk"]
    single --> map["Map byte offsets to line and column"]
    workers --> map
    map --> spans["Spans"]
```

`search::Query` wraps the `RegexMatcher` of `hc-internal`, built in multi-line
mode with `\n` as the line terminator. A query that is one plain string,
matched case-sensitively or under smart case with an uppercase letter, runs
`memchr::memmem::Finder`. Everything else runs `re::Regex` of `hc-internal`.
Smart case folds only when the literal characters of the query have no
uppercase letter, so an uppercase letter inside an escape such as `\S` does
not count. The chunks of a parallel search come from `split_chunks` of
`hc-internal`, and the number of workers from its `tree_threads`.
