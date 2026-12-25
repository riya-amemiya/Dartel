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
build() {
  (cd helpers && cargo build --release --target-dir "../out-$1" 2>&1 | tail -1)
  for bin in start nothing; do
    otool -L "out-$1/release/$bin" | tail -n +2 | awk '{print $1}' | tr '\n' ' '
    ls -l "out-$1/release/$bin" | awk '{print $5}'
  done
}
build plain
RUSTFLAGS="-C link-arg=-Wl,-dead_strip_dylibs" build strip
export CARGO_PROFILE_RELEASE_OPT_LEVEL=z CARGO_PROFILE_RELEASE_PANIC=abort CARGO_PROFILE_RELEASE_STRIP=true
build small
RUSTFLAGS="-C link-arg=-Wl,-dead_strip_dylibs" build both
printf 'int main(void){return 0;}' > empty.c
cc -O2 empty.c -o empty
sides="empty=$root/empty"
for name in plain strip small both; do
  sides="$sides start-$name=$root/out-$name/release/start nothing-$name=$root/out-$name/release/nothing"
done
python3 .github/start/exec.py 300 $sides
python3 .github/start/exec.py 300 $sides
