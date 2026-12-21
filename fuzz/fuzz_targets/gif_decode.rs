#![no_main]

use dartel_image::{Animation, MAX_SIDE};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if data.len() > 65_536 {
        return;
    }
    let _ = dartel_gif::size(data);
    let _ = dartel_gif::decode(data, MAX_SIDE);
    if let Some(mut frames) = dartel_gif::frames(data, MAX_SIDE) {
        let _ = frames.count();
        let _ = std::iter::from_fn(|| frames.advance().map(|_| ()))
            .take(16)
            .count();
    }
});
