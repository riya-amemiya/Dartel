# Development Commands

Build and test the workspace:

```sh
cargo build
cargo test
```

`scene_test.rs` of `dartel-render` draws scenes on the GPU without a window
and compares each with a PNG file in `crates/app/render/tests/images/`. It
fails without a GPU driver, so install the software Vulkan driver on Linux
without a GPU:

```sh
apt-get install -y mesa-vulkan-drivers
cargo test -p dartel-render --test scene_test
```

A test that fails tells how many pixels differ and between which columns and
rows, writes the picture it drew to `target/tmp/`, and prints both paths. When
the change of the picture is the intended one, look at the new picture and copy
it over the old one. A failed `test` job of `static-check.yml` uploads the
pictures it drew as the artifact `pictures-<target>`:

```sh
cp target/tmp/tabs.png crates/app/render/tests/images/tabs.png
```

Format and lint. Clippy must pass with no warnings:

```sh
cargo fmt
cargo clippy --workspace --all-targets -- -D warnings
```

`.cargo/config.toml` builds every crate for `x86_64-unknown-linux-gnu` with
`target-cpu=x86-64-v3`, so the compiler vectorizes the ChaCha20 of
`hc_internal::noise` with AVX2 registers and its Poly1305 takes the 16-lane
path on x86_64 Linux. A `RUSTFLAGS` variable replaces those flags, so
add `-C target-cpu=x86-64-v3` to it when setting it on that target.

For `aarch64-apple-darwin` the same file passes `-dead_strip_dylibs` and
`-fixup_chains` to the linker. The first leaves out the frameworks that the
macOS crates name but no code of the executable uses, and the second writes the
addresses that the loader fills in as chains, so `dartel` reaches its `main`
earlier. AppKit loads QuartzCore, whose classes the Metal surface looks up by
name.

Run the terminal, or build the optimized binary:

```sh
cargo run -p dartel
cargo build --release -p dartel
```

Measure the throughput of the parser and the grid. The benchmark prints the
best and the median rate of each input in MiB/s. Arguments are optional and
take the form `key=value`: `size` is the MiB of each input, `lines` and `cols`
are the grid, `piece` is the bytes of one `Parser::advance` call, `runs` is the
number of repetitions, `only` keeps the inputs whose name contains it, and
`ambiguous=wide` counts characters whose East Asian Width is ambiguous as two
cells, as `font.ambiguous-wide` does:

```sh
cargo bench -p dartel-term --bench throughput
cargo bench -p dartel-term --bench throughput -- size=16 runs=3 only=sgr
cargo bench -p dartel-term --bench throughput -- only=ambiguous ambiguous=wide
```

Measure the time of one `Scene::compose` call. The benchmark fills a screen
with each input and prints the best and the median time in microseconds for
five frames: `full` rebuilds every line, `scroll` follows one new line,
`idle` follows no change, `echo` follows one typed character, and `glide`
follows a view that moved up by a quarter of a row. Each line
also prints the KiB that the frame writes to the instance buffer. It opens
no window. `lines`, `cols`, `runs`, and
`only` work as above, and `frames` is the number of frames in one run:

```sh
cargo bench -p dartel-render --bench compose
cargo bench -p dartel-render --bench compose -- lines=50 cols=200 only=seq
```

The `benchmark` label on a pull request runs both benchmarks on macOS for the
base and the head and prints the two results side by side, as
[CI/CD Pipeline](ci.md) describes.

Time the encrypted transport of `dartel-remote` over loopback TCP. The program
prints MB/s for 256 MiB written in 64 KiB pieces, 32 MiB in flushed 1000-byte
pieces, and 4 MiB in flushed 64-byte pieces, and the microseconds of one
handshake. `bench.yml` runs it for the base and the head of a pull request:

```sh
cp Cargo.lock .github/bench/remote/
cargo run --release --manifest-path .github/bench/remote/Cargo.toml
```

Print the overview of the subcommands, the help of one subcommand with its
options and exit status, or the version:

```sh
cargo run -p dartel -- --help
cargo run -p dartel -- grep --help
cargo run -p dartel -- --version
```

Write the settings in use to a TOML file, or load a TOML file, keep it for
later starts, and apply it to every running Dartel through its reload socket:

```sh
cargo run -p dartel -- config save [FILE]
cargo run -p dartel -- config load [FILE]
```

Print the shell integration script for zsh, bash, or fish, which also
completes the subcommands. A shell that Dartel starts has `DARTEL_BIN` set to
the Dartel executable, and the line in its startup file runs this subcommand
through that variable:

```sh
cargo run -p dartel -- shell zsh
cargo run -p dartel -- shell bash
cargo run -p dartel -- shell fish
```

Show PNG, GIF, JPEG, and WebP files in the terminal that runs the command. The
command writes kitty graphics commands to standard output and reads no reply.
In a tab of Dartel it passes a large image in a temporary file, and
`env -u DARTEL_SESSION` in front keeps the image in the escape code:

```sh
cargo run -p dartel -- icat FILE...
```

Print the bytes that the terminal sends for each key press, one line for each
read. `--kitty` pushes the kitty keyboard flag that reports every key as an
escape code while the command runs. Ctrl+C or Ctrl+D pressed alone ends it:

```sh
cargo run -p dartel -- show-key [--kitty]
```

Record what a shell, or the command given, prints in a pseudo terminal of its
own to an asciicast v2 file, and play a recording back. `record` refuses a file
that exists and exits with the exit status of the command. `replay` cuts every
pause to `--idle` seconds and divides it by `--speed`:

```sh
cargo run -p dartel -- record FILE [COMMAND...]
cargo run -p dartel -- replay FILE [--speed N] [--idle SECONDS]
```

Copy standard input to the clipboard of the terminal, or paste the clipboard
to standard output, through OSC 52 on the controlling terminal. `copy` refuses
input that is not UTF-8 or longer than 12582906 bytes. `paste` fails after two
seconds without an answer, and in Dartel it needs `clipboard.read` on:

```sh
cargo run -p dartel -- clipboard copy
cargo run -p dartel -- clipboard paste
```

Search files for a pattern, recursively and past the files that ignore files
name. On a terminal the path and line number of each match are an OSC 8 link
to the file, and in a pipe the output is plain text:

```sh
cargo run -p dartel -- grep [-i] [-F] [--] PATTERN [PATH...]
```

Run shells in sessions of a server in the background and show a session in
the terminal that runs the command, with windows and panes. The first session
starts the server, which listens on `mux.sock` in the directory of the state
file and ends with the last session. Ctrl+B and `d` detach the terminal:

```sh
cargo run -p dartel -- mux [new [NAME]]
cargo run -p dartel -- mux attach [NAME]
cargo run -p dartel -- mux list
cargo run -p dartel -- mux kill NAME
```

Start a session, read it, type into it, and wait for its command without a
terminal:

```sh
cargo run -p dartel -- mux open [--name NAME] [--cwd DIR] [COMMAND...]
cargo run -p dartel -- mux read NAME [--lines N | --output]
cargo run -p dartel -- mux send NAME [--enter] TEXT...
cargo run -p dartel -- mux wait NAME [--timeout SECONDS]
```

Run the `dartel-mux` command that `cargo install dartel-mux` installs, which
takes the same arguments without the word `mux`:

```sh
cargo run -p dartel-mux -- [new [NAME]]
cargo run -p dartel-mux -- list
```

Check what `publish.yml` would upload to crates.io, without uploading:

```sh
cargo publish --workspace --locked --dry-run
```

List the files whose names match a pattern, with the command line of fd, or
with find syntax when the line holds a find primary such as `-name`:

```sh
cargo run -p dartel -- find [OPTIONS] [PATTERN] [PATH...]
```

Print the public key of this machine for the remote mode, and create
`identity.key` in the directory of the state file first when it is missing:

```sh
cargo run -p dartel -- key
```

Host the shells of this machine for the remote mode. `serve` starts the host
in the background on `remote.bind` and `remote.port` and returns once it
listens, `--foreground` runs it in the terminal, `stop` stops it, `allow` adds
a guest key to `authorized-keys.txt`, and `install` starts it at every login.
Stop every host that a check starts, and never run `install` on a development
machine, because it writes and loads a LaunchAgent or a systemd user unit:

```sh
cargo run -p dartel -- serve [--foreground]
cargo run -p dartel -- serve stop
cargo run -p dartel -- serve allow KEY [NAME]
cargo run -p dartel -- serve install
```

Drive the tabs of a running Dartel through its control socket, which opens
only while `control.enabled` is on. A shell that Dartel starts has
`DARTEL_SESSION` set to the id of its tab or pane and, while the socket is
open, `DARTEL_SOCKET` set to the socket path:

```sh
cargo run -p dartel -- list
cargo run -p dartel -- stats
cargo run -p dartel -- read ID [--lines N] [--position]
cargo run -p dartel -- read ID --since POSITION
cargo run -p dartel -- read ID [--output | --command N | --json | --visible]
cargo run -p dartel -- read [ID] --selection
cargo run -p dartel -- history ID
cargo run -p dartel -- screenshot ID FILE
cargo run -p dartel -- send ID [--keys | --paste] [--enter] TEXT...
cargo run -p dartel -- open [--background] [--cwd DIR] [COMMAND...]
cargo run -p dartel -- split ID [--below] [--background] [--cwd DIR] [COMMAND...]
cargo run -p dartel -- run ID [--timeout SECONDS] COMMAND...
cargo run -p dartel -- wait ID [--text TEXT] [--idle SECONDS] [--password] [--timeout SECONDS]
cargo run -p dartel -- focus ID
cargo run -p dartel -- close ID
cargo run -p dartel -- title ID [TEXT...]
cargo run -p dartel -- connect HOST[:PORT]
```

## Toolchain

CI installs the newest stable toolchain on every run. A new stable release can
add clippy lints that fail the lint job, so update the local toolchain before
linting:

```sh
rustup update stable
```

Clippy can check the macOS target from Linux:

```sh
rustup target add aarch64-apple-darwin
cargo clippy --workspace --all-targets --target aarch64-apple-darwin -- -D warnings
```

Build and test for that target run on the macOS CI job.
