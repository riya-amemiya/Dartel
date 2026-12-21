#![no_main]

use dartel_image::MAX_SIDE;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if data.len() > 65_536 {
        return;
    }
    let _ = dartel_png::size(data);
    let _ = dartel_png::decode_within(data, MAX_SIDE);
});
