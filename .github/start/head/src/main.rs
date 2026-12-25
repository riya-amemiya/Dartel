use std::env;
use std::io::{Read, Write};
use std::time::Instant;

use dartel_pty::{Pty, Size};

const SIZE: Size = Size { lines: 24, cols: 80, width: 0, height: 0 };

fn main() {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let mebibytes: usize = arguments[0].parse().unwrap();
    let rounds: usize = arguments[1].parse().unwrap();
    let mut memory = vec![0u8; mebibytes << 20];
    for page in memory.chunks_mut(4096) {
        page[0] = 1;
    }
    let helper = arguments[2].as_str();
    let mode = (!helper.ends_with(dartel_pty::HELPER)).then_some(dartel_pty::MODE);
    let starter = dartel_pty::Starter::new(helper, mode).beside(helper.as_ref());
    let ready = arguments.get(3).is_some();
    if arguments.get(3).is_some_and(|word| word == "both") {
        both(&starter, &mut memory, mebibytes, rounds);
        return;
    }
    let mut calls = Vec::new();
    let mut totals = Vec::new();
    for round in 0..rounds + 2 {
        for page in memory.chunks_mut(4096) {
            page[1] = round as u8;
        }
        if ready {
            starter.prepare();
        }
        std::thread::sleep(std::time::Duration::from_millis(30));
        let start = Instant::now();
        let mut pty: Pty = open(&starter, SIZE);
        let call = start.elapsed();
        let mut byte = [0u8];
        pty.reader().unwrap().read_exact(&mut byte).unwrap();
        let total = start.elapsed();
        assert_eq!(byte[0], b'x');
        pty.writer().unwrap().write_all(b"\n").unwrap();
        let mut rest = [0u8; 256];
        while matches!(pty.reader().unwrap().read(&mut rest), Ok(1..)) {}
        pty.wait().unwrap();
        if round >= 2 {
            calls.push(call.as_secs_f64() * 1000.0);
            totals.push(total.as_secs_f64() * 1000.0);
        }
    }
    calls.sort_by(f64::total_cmp);
    totals.sort_by(f64::total_cmp);
    println!(
        "{mebibytes:>5} MiB  call best {:7.3} median {:7.3}   first byte best {:7.3} median {:7.3}",
        calls[0], calls[rounds / 2], totals[0], totals[rounds / 2]
    );
}

fn open(starter: &dartel_pty::Starter, size: Size) -> Pty {
    let mut program = dartel_pty::program("/bin/sh".as_ref(), None, None, 1, None, None);
    program.command.arg("-c").arg("printf x; read line");
    starter.begin(program, size).unwrap()
}

fn both(starter: &dartel_pty::Starter, memory: &mut [u8], mebibytes: usize, rounds: usize) {
    let mut times: [[Vec<f64>; 2]; 2] = Default::default();
    for turn in 0..2 * rounds + 4 {
        for page in memory.chunks_mut(4096) {
            page[1] = turn as u8;
        }
        let side = (turn + turn / 2) % 2;
        if side == 1 {
            starter.prepare();
        }
        std::thread::sleep(std::time::Duration::from_millis(60));
        let start = Instant::now();
        let mut pty = if side == 1 {
            open(starter, SIZE)
        } else {
            let mut program = dartel_pty::program("/bin/sh".as_ref(), None, None, 1, None, None);
            program.command.arg("-c").arg("printf x; read line");
            Pty::spawn(program.command, SIZE).unwrap()
        };
        let call = start.elapsed();
        let mut byte = [0u8];
        pty.reader().unwrap().read_exact(&mut byte).unwrap();
        let total = start.elapsed();
        assert_eq!(byte[0], b'x');
        pty.writer().unwrap().write_all(b"\n").unwrap();
        let mut rest = [0u8; 256];
        while matches!(pty.reader().unwrap().read(&mut rest), Ok(1..)) {}
        pty.wait().unwrap();
        if turn >= 4 {
            times[side][0].push(call.as_secs_f64() * 1000.0);
            times[side][1].push(total.as_secs_f64() * 1000.0);
        }
    }
    for (name, [calls, totals]) in ["fork", "helper"].into_iter().zip(&mut times) {
        calls.sort_by(f64::total_cmp);
        totals.sort_by(f64::total_cmp);
        println!(
            "{name:6} {mebibytes:>5} MiB  call best {:7.3} quarter {:7.3} median {:7.3}   first byte best {:7.3} quarter {:7.3} median {:7.3}",
            calls[0], calls[calls.len() / 4], calls[calls.len() / 2], totals[0], totals[totals.len() / 4], totals[totals.len() / 2]
        );
    }
}
