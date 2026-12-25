# dartel-pty

PTY allocation and the start of a login shell or a program in it, in a start directory with the environment variables of Dartel. It also gives the shell named by `SHELL`, the window size of a terminal, resize and hangup, the check of the foreground job on the PTY, and the host name.

It is a crate of [Dartel](https://github.com/riya-amemiya/Dartel), a terminal emulator written in Rust, and is published to crates.io because [`dartel-mux`](https://crates.io/crates/dartel-mux) depends on it.

`Pty::spawn` starts a program with a `fork` of the whole process, whose time grows with the memory of the process. `Starter` does so for the first program and hands every later one to a helper that waits with a PTY already, so their start takes the same time whatever the memory. The helper is a mode of the executable of the program that uses the crate. Its `main` passes the arguments after `dartel_pty::MODE` to `dartel_pty::start` before it does anything else:

```rust
use std::env;
use std::ffi::OsString;
use std::process::ExitCode;

fn main() -> ExitCode {
    let arguments: Vec<OsString> = env::args_os().skip(1).collect();
    if let [mode] = arguments.as_slice()
        && mode == dartel_pty::MODE
    {
        return ExitCode::from(dartel_pty::start());
    }
    ExitCode::SUCCESS
}
```

`Starter::current` then names that executable, or a `dartel-start` executable beside it, whose `main` calls `dartel_pty::start` and which starts faster when the program links large libraries. `Starter::prepare_next` starts the helper for the next program a moment after a start, and `Starter::prepare` does so at once. `Starter::spawn` waits until the program runs and returns the error of one that cannot start, and `Starter::begin` returns at once with a waiting helper and leaves the message in the PTY.

It depends on `rustix`.

It builds on macOS and Linux only.

## License

MIT, as in the [license of Dartel](https://github.com/riya-amemiya/Dartel/blob/main/LICENSE).
