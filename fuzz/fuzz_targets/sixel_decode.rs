#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Some((&selector, payload)) = data.split_first() else {
        return;
    };
    if payload.len() > 65_536 {
        return;
    }
    let backdrop = (selector & 1 == 1).then_some([selector, selector, selector]);
    let _ = dartel_sixel::decode(payload, backdrop);
});
