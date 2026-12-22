# Fuzzing

The fuzz targets live in `fuzz/`, a Cargo workspace of its own that the root
workspace does not list. Each file in `fuzz/fuzz_targets` is a
`libfuzzer-sys` target that turns the bytes of the fuzzer into the input of
the parser, the terminal state, an image decoder, or the frame reader of the
remote mode, the parts of Dartel that read bytes from a program behind ssh, an
image file, or a guest on the network. ClusterFuzzLite builds the targets from
the files in `.clusterfuzzlite/` and runs them from three workflows: on pull
requests that touch the code, every 6 hours, and once a day for pruning and
coverage. The Mergify merge queue waits for the pull request run whenever a
pull request touches a path that starts it.
[The fuzzing rules](../claude/fuzzing.md) list the commands that build and
run a target locally.

```mermaid
flowchart LR
    pr["pull request on a listed path"] --> prwf["cflite_pr.yml, job PR"]
    six["schedule 0 0/6 * * *"] --> batch["cflite_batch.yml, job BatchFuzzing"]
    day["schedule 0 0 * * *"] --> cron["cflite_cron.yml"]
    cron --> prune["job Pruning"]
    cron --> cov["job Coverage"]
    prwf --> build["build_fuzzers with Dockerfile and build.sh"]
    batch --> build
    prune --> build
    cov --> build
    build --> out["7 target binaries and seed corpus zips in OUT"]
    out --> run["run_fuzzers in the mode of the job"]
    prwf --> check["check PR (address)"]
    check --> queue["queue_conditions and merge_conditions of .mergify.yml"]
```

## Targets

Every target starts with `#![no_main]` and wraps its body in `fuzz_target!`
of `libfuzzer-sys`. Each target discards every result with `let _ =` or
drops it, so it asserts nothing about the output and finds panics, hangs, and
the memory errors that AddressSanitizer reports.

| Target | Input it builds | Functions it drives | Crate |
| --- | --- | --- | --- |
| `vt_term` | 4 header bytes and a stream of any bytes | `Term::new` with a history of 100 rows, `Parser::advance` with the first half of the stream, `Term::resize`, and `Parser::advance` with the second half | `dartel-vt`, `dartel-term` |
| `png_decode` | any bytes | `size`, then `decode_within` with `MAX_SIDE` | `dartel-png` |
| `gif_decode` | any bytes | `size`, `decode` with `MAX_SIDE`, and for the `Frames` of `frames` with `MAX_SIDE`, `count` and up to 16 calls of `Animation::advance` | `dartel-gif` |
| `jpeg_decode` | any bytes | `size`, then `decode` with `MAX_SIDE` | `dartel-jpeg` |
| `webp_decode` | any bytes | `size`, `decode` with `MAX_SIDE`, and for the `Frames` of `frames` with `MAX_SIDE`, `count` and up to 16 calls of `Animation::advance` | `dartel-webp` |
| `sixel_decode` | a selector byte and a payload of any bytes | `decode` with the payload and a backdrop that the selector picks | `dartel-sixel` |
| `remote_frame` | any bytes | `frame::read` until it fails, and `frame::write` of each frame it read into `io::sink` | `dartel-remote` |

```mermaid
flowchart LR
    subgraph vtin["vt_term"]
        v0["byte 0, lines = byte % 64 + 1"] --> v1["byte 1, cols = byte % 200 + 1"] --> v2["byte 2, lines of the resize"] --> v3["byte 3, cols of the resize"] --> v4["stream, split in two halves"]
    end
    subgraph sixin["sixel_decode"]
        s0["byte 0, odd = backdrop of that value in each channel, even = none"] --> s1["payload"]
    end
```

Every target bounds its input, or the stream or payload after its header
bytes, at 65,536 bytes, written as the literal `65_536` in each file, and
returns without a call for longer input. Every target passes arbitrary bytes
to the library, since none of the functions it drives takes text.

`vt_term` takes the lines and the columns of the terminal from bytes 0 and 1
and the size of the resize from bytes 2 and 3, each as the byte modulo 64 plus
1 for lines and modulo 200 plus 1 for columns. `Term::new` and `Term::resize`
raise a width of 1 column to 2. The stream after the header is split at half
its length, so the parser and the grid carry a sequence, a wide character, or
an image cut by the resize from the first half into the second. Kitty
graphics, Sixel, and iTerm2 inline images in the stream reach the image
decoders through `Term`, as they do in a tab.

The decoder targets pass `MAX_SIDE` of `dartel-image`, 4096, which is the side
that `Term` passes to `decode_within` of `dartel-png` and to `decode` of the
other decoders for an iTerm2 inline image. `gif_decode` and `webp_decode` stop
after 16 frames, so one animation of many frames on a screen of 4096 by 4096
pixels cannot take over a time slice of ClusterFuzzLite. `sixel_decode`
passes `None` as the backdrop for an even selector byte, as `Term` does for a
Sixel sequence whose background stays transparent, and the color whose red,
green, and blue are all the selector byte for an odd one.

`remote_frame` reads frames from the input until `frame::read` returns an
error. Each read takes at least the kind byte and the 4 bytes of the length,
so the loop ends within the bound of the input. `frame::read` reads the body
through `Read::take` with the length, so a length up to `LIMIT`, 16 MiB, reads
no more than the input holds. Each frame that it returns goes through
`frame::write`, which encodes it again and checks the length against `LIMIT`.

## Corpus

`fuzz/corpus` holds one directory of seed inputs for each target, named after
it. ImageMagick wrote the image files with `-strip`, so they carry no
metadata, and `printf` wrote the others.

| Directory | File | Bytes | Content |
| --- | --- | --- | --- |
| `vt_term` | `sgr_screen` | 87 | the header `0x17 0x4f 0x0b 0x27` for 24 by 80 and a resize to 12 by 40, then SGR colors and underline, an OSC title, the alternate screen, cursor moves, and erases |
| `vt_term` | `kitty_rgb` | 30 | the same header, then a kitty graphics command `a=T,f=24,s=1,v=1` with the base64 of one red pixel |
| `vt_term` | `sixel_red` | 32 | the same header, then a Sixel sequence of one red color and two bands |
| `png_decode` | `gradient` | 89 | a 5 by 5 RGB PNG of a gradient from red to blue |
| `gif_decode` | `two_frames` | 155 | a 4 by 4 GIF of a red frame and a blue frame that loops forever |
| `jpeg_decode` | `baseline` | 301 | a 16 by 16 baseline JPEG of a gradient from red to blue at quality 80 |
| `jpeg_decode` | `progressive` | 534 | the same image as a progressive JPEG |
| `webp_decode` | `lossy` | 82 | a 16 by 16 lossy WebP of a gradient from red to blue at quality 80 |
| `webp_decode` | `lossless` | 82 | the same image as a lossless WebP |
| `webp_decode` | `animated` | 200 | a 4 by 4 animated WebP of a red frame and a blue frame |
| `sixel_decode` | `red` | 24 | the selector `0x00` for no backdrop, then one red color and two bands |
| `remote_frame` | `list_open_input_exit` | 31 | a `List` frame, an `Open` frame of 80 columns and 24 rows, an `Input` frame of `ls` and a carriage return, and an `Exit` frame of status 0 |

`build.sh` zips each directory that holds a file into
`$OUT/<target>_seed_corpus.zip` with `zip -j`, so the files sit at the root of
the archive. `.gitignore` lists `/fuzz/target`, `/fuzz/artifacts`, and
`/fuzz/coverage`, and not `fuzz/corpus`.

## Nested workspace

`fuzz/Cargo.toml` declares the package `dartel-fuzz`, version `0.0.0`,
edition 2024, with `publish = false` and the metadata `cargo-fuzz = true`.
Its `[workspace]` table with `members = ["."]` makes `fuzz/` the root of its
own workspace, with its own `fuzz/Cargo.lock`, and the `members` of the root
`Cargo.toml` list only crates under `crates/`. So `cargo build --workspace`,
`cargo test --workspace`, and `cargo clippy --workspace` at the root leave the
targets out, and the one step of `static-check.yml` that reads `fuzz/` is
`cargo fmt --manifest-path fuzz/Cargo.toml -- --check` in the `lint` job.

```mermaid
flowchart LR
    subgraph fuzzws["fuzz workspace"]
        targets["fuzz_targets, 7 files"]
    end
    targets --> lib["libfuzzer-sys =0.4.13"]
    targets --> vt["dartel-vt"]
    targets --> term["dartel-term"]
    targets --> image["dartel-image"]
    targets --> codec["dartel-png, dartel-gif, dartel-jpeg, dartel-webp, dartel-sixel"]
    targets --> remote["dartel-remote"]
```

The package depends on `libfuzzer-sys` `=0.4.13` and on `dartel-gif`,
`dartel-image`, `dartel-jpeg`, `dartel-png`, `dartel-remote`, `dartel-sixel`,
`dartel-term`, `dartel-vt`, and `dartel-webp` through their paths under
`../crates`, so the targets build against the crates of the working tree. No
crate of the root workspace depends on `libfuzzer-sys`. `fuzz/Cargo.lock`
started as a copy of the root `Cargo.lock`, so the crates that both lock files
hold have the same versions. Its release profile sets `debug = 1`. Each target
has a `[[bin]]` entry with `test = false`, `doc = false`, and `bench = false`,
in the order `vt_term`, `png_decode`, `gif_decode`, `jpeg_decode`,
`webp_decode`, `sixel_decode`, and `remote_frame`.

## ClusterFuzzLite build

`.clusterfuzzlite/Dockerfile` starts from
`gcr.io/oss-fuzz-base/base-builder-rust`, copies the repository to
`$SRC/dartel`, makes it the working directory, and copies
`.clusterfuzzlite/build.sh` to `$SRC/`. `.clusterfuzzlite/project.yaml` sets
`language: rust` with the homepage, the primary contact, and the main
repository of the project.

`build.sh` runs under `bash -eu`. From `$SRC/dartel` it runs
`cargo fuzz build -O --debug-assertions` and passes no `-Z` sanitizer flags,
because cargo-fuzz takes the sanitizer and coverage flags from the
environment of ClusterFuzzLite. Before the build it appends
`-Zcrate-attr=feature(cold_path)` and
`-Zcrate-attr=feature(result_option_map_or_default)` to `RUSTFLAGS`, because the
nightly of the image was built on 2025-09-04 and still gates
`std::hint::cold_path`, which `screen/write.rs` of `dartel-term` calls, and
`Option::map_or_default`, which `commands.rs` there calls. The stable toolchain
of the root workspace compiles both. cargo-fuzz appends the `RUSTFLAGS` of the
environment to its own flags, so every crate of a target builds with the gates.
It copies the binaries from
`fuzz/target/x86_64-unknown-linux-gnu/release`, or from
`target/x86_64-unknown-linux-gnu/release` when the first directory is
missing. The loop names each binary after the stem of a file in
`fuzz/fuzz_targets`, so a file there needs a `[[bin]]` entry of the same name,
and a binary that `cp` cannot find stops the script.

## Workflows

Every job of the three workflows builds with
`google/clusterfuzzlite/actions/build_fuzzers` and `language: rust` and runs
with `google/clusterfuzzlite/actions/run_fuzzers`, both pinned to the commit
of the `v1` tag. Each workflow can also start by `workflow_dispatch` and
grants `contents: read`, `actions: read`, and `security-events: write`.

| Workflow | Trigger | Job | Sanitizer | Mode | `fuzz-seconds` | `output-sarif` |
| --- | --- | --- | --- | --- | --- | --- |
| `cflite_pr.yml` | `pull_request` on the listed paths | `PR` | `address` | `code-change` | 600 | `true` |
| `cflite_batch.yml` | `schedule`, `0 0/6 * * *` | `BatchFuzzing` | `address` | `batch` | 3600 | `true` |
| `cflite_cron.yml` | `schedule`, `0 0 * * *` | `Pruning` | none given | `prune` | 600 | `true` |
| `cflite_cron.yml` | `schedule`, `0 0 * * *` | `Coverage` | `coverage` | `coverage` | 600 | not set |

`cflite_pr.yml` starts for a pull request that changes a path under
`crates/`, `fuzz/`, or `.clusterfuzzlite/`, the root `Cargo.toml` or
`Cargo.lock`, or a workflow named `.github/workflows/cflite_*.yml`. It also
grants `pull-requests: read`, and its job runs in the concurrency group
`${{ github.workflow }}-${{ matrix.sanitizer }}-${{ github.ref }}` with
`cancel-in-progress: true`. `PR` and `BatchFuzzing` take the sanitizer from a
matrix whose one entry is `address`, with `fail-fast: false`. `Pruning`
passes no sanitizer to either action, and `Coverage` builds and runs with
`coverage`. No workflow names the `undefined` or `memory` sanitizer, and [the
fuzzing rules](../claude/fuzzing.md) keep it that way.

## Merge gate

`.mergify.yml` defines `fuzz_checks` as two conditions joined by `or`:
`check-success = PR (address)`, or no changed file matching
`^(crates/|fuzz/|\.clusterfuzzlite/|Cargo\.toml$|Cargo\.lock$|\.github/workflows/cflite_.*\.yml$)`.
`PR (address)` is the `PR` job of `cflite_pr.yml` with its `address` matrix
entry, and the regular expression names the same paths as the `paths` filter
of that workflow. The `default` queue rule adds `fuzz_checks` next to
`ci_checks` in both its `queue_conditions` and its `merge_conditions`, so the
queue waits for the ClusterFuzzLite run exactly when the pull request starts
one, and a pull request outside those paths enters the queue without it. The
`Main` merge protection keeps `ci_checks` alone, so the ClusterFuzzLite check
gates the merge through the queue alone.
