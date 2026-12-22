# Parsing

`vt::Parser` is a byte-driven state machine. Most output is plain text, so the
`Ground` state has a bulk path. `scan::printable_run` returns the length of the
leading run of bytes in `0x20..=0x7E`, and the parser hands that whole run to
`Perform::print_ascii` in one call. `Ground` stays in one loop over the read
buffer while it sees text, C0 controls, and complete CSI sequences. A run of
multibyte characters is decoded into batches of up to 32 characters for
`Perform::print_chars`. `CsiEntry` and `CsiParam` read digits and separators
in one loop and leave every other byte to the single-byte step. Three string
states take their bytes in bulk too. `OscString` and `ApcString` copy their
payload into one buffer, and `DcsPassthrough` hands each run of data to
`Perform::put`. An application program command ends in `Perform::apc_dispatch`
with its whole payload. Every other state consumes one byte per step.

A performer can stop the parse at the end of a string.
`Parser::advance_until_paused` asks `Perform::paused` after each run of
`OscString`, `DcsPassthrough`, and `ApcString`, and when the performer is
paused it returns the number of bytes it consumed, so the caller can do slow
work for that string without its lock and call it again with the rest of the
buffer. `Parser::advance` calls `Perform::resume` at each pause and goes on,
so it always reads the whole buffer.

```mermaid
stateDiagram-v2
    [*] --> Ground
    Ground --> Escape: ESC
    Escape --> Ground: final byte
    Escape --> EscapeIntermediate: intermediate byte
    EscapeIntermediate --> Ground: final byte
    Escape --> CsiEntry: CSI introducer
    CsiEntry --> CsiParam: parameter byte
    CsiEntry --> CsiIntermediate: intermediate byte
    CsiParam --> CsiIntermediate: intermediate byte
    CsiEntry --> Ground: final byte
    CsiParam --> Ground: final byte
    CsiIntermediate --> Ground: final byte
    CsiParam --> CsiIgnore: misplaced private marker
    CsiIntermediate --> CsiIgnore: parameter byte
    CsiIgnore --> Ground: final byte
    Escape --> OscString: OSC introducer
    OscString --> Ground: BEL
    OscString --> Escape: ESC
    Escape --> DcsEntry: DCS introducer
    DcsEntry --> DcsParam: parameter byte
    DcsEntry --> DcsIntermediate: intermediate byte
    DcsParam --> DcsIntermediate: intermediate byte
    DcsEntry --> DcsPassthrough: final byte
    DcsParam --> DcsPassthrough: final byte
    DcsIntermediate --> DcsPassthrough: final byte
    DcsEntry --> DcsIgnore: colon
    DcsParam --> DcsIgnore: colon or private marker
    DcsIntermediate --> DcsIgnore: parameter byte
    DcsPassthrough --> Escape: ESC
    DcsIgnore --> Escape: ESC
    Escape --> ApcString: APC introducer
    ApcString --> Escape: ESC
    Escape --> SosPmString: SOS or PM introducer
    SosPmString --> Escape: ESC
```

`CAN` and `SUB` return any state to `Ground`. `ESC` restarts a sequence from
any state.

UTF-8 is decoded by `hc_internal::grep::bytes::decode`. An invalid sequence
becomes one U+FFFD per maximal subpart. A sequence cut by the end of a read
buffer comes back as `Decoded::Incomplete`, and it is kept in a four-byte
`pending` array and completed by the next `advance` call.

Limits keep hostile input bounded. A CSI sequence keeps 32 parameters and 2
intermediates. An OSC string keeps 16 parameters, and an OSC or APC string
keeps 16 MiB of payload. `Term` keeps 4096 bytes of a DECRQSS or XTGETTCAP
query and refuses a longer one.
