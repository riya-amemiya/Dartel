# Keyboard protocol

`Term` keeps a stack of kitty keyboard flags for each screen, with at most 16
entries, and `Term::keyboard` returns the flags on top. `CSI > u` pushes,
`CSI < u` pops, `CSI = u` changes the top entry, and `CSI ? u` reports it.

`encode` of `dartel-keys` is the encoder. The crate depends on nothing, so it
has no window dependency. It takes a `Stroke`, which names the key, its
shifted and base-layout forms, the text it types, the modifiers, and whether
it was pressed, repeated, or released, and it returns bytes, `Legacy`, or
`Nothing`. `input` in the binary builds the `Stroke` from a winit event, and
on `Legacy` it falls back to the encoding used without the protocol. Caps
Lock and Num Lock are not reported as modifiers.
