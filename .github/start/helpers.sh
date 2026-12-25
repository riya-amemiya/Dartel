set -e
root=$PWD
mkdir -p helpers/src/bin
cp crates/app/dartel/src/bin/dartel-start.rs helpers/src/bin/start.rs
printf 'fn main() {}\n' > helpers/src/bin/nothing.rs
cat > helpers/Cargo.toml <<END
[package]
name = "helpers"
version = "0.0.0"
edition = "2024"

[dependencies]
dartel-pty = { path = "../crates/terminal/pty" }

[profile.release]
lto = "fat"
codegen-units = 1

[workspace]
END
cp Cargo.lock helpers/
printf 'int main(void){return 0;}' > empty.c
cc -O2 empty.c -o empty
cc -O2 -mmacosx-version-min=11.0 empty.c -o empty11
cc -O2 -mmacosx-version-min=11.0 -Wl,-no_fixup_chains empty.c -o emptyinfo
sides="empty=$root/empty empty11=$root/empty11 emptyinfo=$root/emptyinfo"
build() {
  name=$1
  shift
  (cd helpers && RUSTFLAGS="$*" cargo build --release --target-dir "../out-$name" 2>&1 | tail -1)
  otool -l "out-$name/release/start" | awk '/FIXUPS|DYLD_INFO|minos/' | tr '\n' ' '
  ls -l "out-$name/release/start" | awk '{print $5}'
  sides="$sides start-$name=$root/out-$name/release/start nothing-$name=$root/out-$name/release/nothing"
}
build plain
build chained -C link-arg=-Wl,-fixup_chains
build both -C link-arg=-Wl,-fixup_chains -C link-arg=-Wl,-dead_strip_dylibs
MACOSX_DEPLOYMENT_TARGET=26.0 build new -C link-arg=-Wl,-dead_strip_dylibs
export CARGO_PROFILE_RELEASE_OPT_LEVEL=z CARGO_PROFILE_RELEASE_PANIC=abort CARGO_PROFILE_RELEASE_STRIP=true
MACOSX_DEPLOYMENT_TARGET=26.0 build small -C link-arg=-Wl,-dead_strip_dylibs
python3 .github/start/exec.py 400 $sides
python3 .github/start/exec.py 400 $sides
