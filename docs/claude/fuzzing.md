# Fuzzing

Fuzz targets live in `fuzz/fuzz_targets/` and are built by ClusterFuzzLite
from `.clusterfuzzlite/`. They are a nested Cargo workspace and are not part
of `cargo test --workspace`. [Fuzzing](../architecture/fuzzing.md) describes
each target and the workflows that run them.

```sh
rustup toolchain install nightly --profile minimal
cargo +nightly install cargo-fuzz --locked

cargo +nightly fuzz build
cargo +nightly fuzz run vt_term -- -runs=1000

cargo +nightly fuzz run vt_term fuzz/artifacts/vt_term/crash-<hash>
```

Format and lint the targets. The fuzz workspace has no lint table, so pass
the pedantic group to clippy:

```sh
cargo fmt --manifest-path fuzz/Cargo.toml
cargo clippy --manifest-path fuzz/Cargo.toml --all-targets -- -D warnings -W clippy::pedantic
```

- A new target is a file in `fuzz/fuzz_targets/` and a `[[bin]]` entry of
  the same name in `fuzz/Cargo.toml`, because `build.sh` copies each binary
  by the stem of its file. Give it a directory of seed inputs under
  `fuzz/corpus/` with the same name.
- A target bounds its input at `65_536` bytes and calls only code that reads
  bytes from outside Dartel. It holds no `unsafe` and no comments.
- A crate that a target reaches by path stays in the root workspace. Only
  `fuzz/` depends on `libfuzzer-sys`.
- ClusterFuzzLite GitHub Actions use `language: rust` and AddressSanitizer
  only. Do not add `undefined` or `memory` sanitizers.
- The nightly of `gcr.io/oss-fuzz-base/base-builder-rust` was built on
  2025-09-04, so a std API that a target reaches and that became stable later
  fails the `PR (address)` build. `nightly-2025-09-05` carries the same
  compiler, and this command shows every such error before a push:

  ```sh
  rustup toolchain install nightly-2025-09-05 --profile minimal
  RUSTFLAGS="--cfg fuzzing -Zcrate-attr=feature(cold_path) -Zcrate-attr=feature(result_option_map_or_default)" \
    cargo +nightly-2025-09-05 check --manifest-path fuzz/Cargo.toml --bins --keep-going
  ```

  Enable the feature of each such API in `build.sh` with another
  `-Zcrate-attr=feature(<name>)` in `RUSTFLAGS`, as it does for
  `cold_path` and `result_option_map_or_default`, and leave the crates under
  `crates/` unchanged. Only an API of `core` can be enabled this way. The
  `no_std` crates among the dependencies refuse the feature of an API of
  `alloc` or `std`, such as `VecDeque::pop_front_if`, as unknown, so write the
  code of `crates/` without that API.
- When a dependency of a target changes in the root `Cargo.lock`, copy the
  root `Cargo.lock` to `fuzz/Cargo.lock` and run
  `cargo metadata --format-version 1 --manifest-path fuzz/Cargo.toml` so that
  both lock files keep the same versions.
