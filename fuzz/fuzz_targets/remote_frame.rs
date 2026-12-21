#![no_main]

use dartel_remote::frame;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if data.len() > 65_536 {
        return;
    }
    let mut reader = data;
    while let Ok(frame) = frame::read(&mut reader) {
        let _ = frame::write(std::io::sink(), &frame);
    }
});
