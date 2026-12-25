#![forbid(unsafe_code)]
use std::env;
use std::ffi::CString;
use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::AsFd;
use std::time::Instant;

use nix::fcntl::{FcntlArg, FdFlag, OFlag, fcntl};
use nix::pty::openpty;
use nix::spawn::{PosixSpawnAttr, PosixSpawnFileActions, PosixSpawnFlags, posix_spawn};
use nix::sys::signal::SigSet;
use nix::sys::stat::Mode;
use nix::sys::wait::waitpid;
use nix::unistd::{Pid, ttyname};

#[cfg(target_os = "macos")]
const SETSID: libc::c_int = 0x0400;
#[cfg(not(target_os = "macos"))]
const SETSID: libc::c_int = libc::POSIX_SPAWN_SETSID as libc::c_int;

fn start(script: &str) -> (File, Pid) {
    let ends = openpty(None, None).unwrap();
    let name = ttyname(ends.slave.as_fd()).unwrap();
    for end in [&ends.master, &ends.slave] {
        fcntl(end, FcntlArg::F_SETFD(FdFlag::FD_CLOEXEC)).unwrap();
    }
    let mut attributes = PosixSpawnAttr::init().unwrap();
    attributes
        .set_flags(
            PosixSpawnFlags::from_bits_retain(SETSID)
                | PosixSpawnFlags::POSIX_SPAWN_SETSIGDEF
                | PosixSpawnFlags::POSIX_SPAWN_SETSIGMASK,
        )
        .unwrap();
    let mut defaults = SigSet::empty();
    defaults.add(nix::sys::signal::Signal::SIGPIPE);
    attributes.set_sigdefault(&defaults).unwrap();
    attributes.set_sigmask(&SigSet::empty()).unwrap();
    let mut actions = PosixSpawnFileActions::init().unwrap();
    actions.add_open(0, &name, OFlag::O_RDWR, Mode::empty()).unwrap();
    actions.add_dup2(0, 1).unwrap();
    actions.add_dup2(0, 2).unwrap();
    let arguments = ["/bin/sh", "-c", script].map(|text| CString::new(text).unwrap());
    let variables: Vec<CString> = env::vars()
        .map(|(name, value)| CString::new(format!("{name}={value}")).unwrap())
        .collect();
    let pid = posix_spawn("/bin/sh", &actions, &attributes, &arguments, &variables).unwrap();
    (File::from(ends.master), pid)
}

fn main() {
    let arguments: Vec<usize> = env::args().skip(1).map(|text| text.parse().unwrap()).collect();
    let (mebibytes, rounds) = (arguments[0], arguments[1]);
    let mut memory = vec![0u8; mebibytes << 20];
    for page in memory.chunks_mut(4096) {
        page[0] = 1;
    }
    let (mut master, pid) = start("ps -o pid,ppid,pgid,tpgid,tty -p $$; (: > /dev/tty) && echo opened; echo $$; tty");
    let mut text = Vec::new();
    let _ = master.read_to_end(&mut text);
    waitpid(pid, None).unwrap();
    if mebibytes == 0 {
        println!("{pid}\n{}", String::from_utf8_lossy(&text));
    }
    let mut calls = Vec::new();
    let mut totals = Vec::new();
    for round in 0..rounds + 2 {
        for page in memory.chunks_mut(4096) {
            page[1] = round as u8;
        }
        let begun = Instant::now();
        let (mut master, pid) = start("printf x; read line");
        let call = begun.elapsed();
        let mut byte = [0u8];
        master.read_exact(&mut byte).unwrap();
        let total = begun.elapsed();
        assert_eq!(byte[0], b'x');
        master.write_all(b"\n").unwrap();
        let mut rest = [0u8; 256];
        while matches!(master.read(&mut rest), Ok(1..)) {}
        waitpid(pid, None).unwrap();
        if round >= 2 {
            calls.push(call.as_secs_f64() * 1000.0);
            totals.push(total.as_secs_f64() * 1000.0);
        }
    }
    calls.sort_by(f64::total_cmp);
    totals.sort_by(f64::total_cmp);
    println!(
        "nix  {mebibytes:>5} MiB  call best {:7.3} median {:7.3}   first byte best {:7.3} median {:7.3}",
        calls[0], calls[rounds / 2], totals[0], totals[rounds / 2]
    );
}
