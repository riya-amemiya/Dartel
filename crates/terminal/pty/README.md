# dartel-pty

PTY allocation and the start of a login shell or a program in it, in a start directory with the environment variables of Dartel. It also gives the shell named by `SHELL`, the window size of a terminal, resize and hangup, the check of the foreground job on the PTY, and the host name.

It is a crate of [Dartel](https://github.com/riya-amemiya/Dartel), a terminal emulator written in Rust, and is published to crates.io because [`dartel-mux`](https://crates.io/crates/dartel-mux) depends on it.

A program that uses the crate starts the shells through a mode of its own executable, which gives the shell a session with the PTY as its controlling terminal. Its `main` passes the arguments after `dartel_pty::MODE` to `dartel_pty::start` before it does anything else:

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

`Starter::current` then names that executable. While a `dartel-start` executable, whose `main` calls `dartel_pty::start`, lies beside it, the shells start through that one, which is faster when the program links large libraries. `Starter::prepare` starts the helper before a shell is needed and keeps it for the next start, `Program::prepare` does so with the variables of that program already set, and `Starter::prepare_next` does so a moment after a start. A start without a waiting helper starts one of its own on Linux and copies the process with `fork` on macOS, where that takes less time, so `Starter::prepare_first` and `Program::prepare_first` prepare a helper for the first shell on Linux only. `Pty::spawn` waits until the program runs and returns the error of one that cannot start, and `Pty::begin` returns at once and leaves the message in the PTY.

It depends on `rustix`.

It builds on macOS and Linux only.

## License

MIT, as in the [license of Dartel](https://github.com/riya-amemiya/Dartel/blob/main/LICENSE).
