#![no_main]

use dartel_term::Term;
use dartel_vt::Parser;
use libfuzzer_sys::fuzz_target;

fn side(byte: u8, modulus: u8) -> usize {
    usize::from(byte % modulus) + 1
}

fuzz_target!(|data: &[u8]| {
    let Some((&[lines, cols, resized_lines, resized_cols], stream)) = data.split_first_chunk()
    else {
        return;
    };
    if stream.len() > 65_536 {
        return;
    }
    let mut term = Term::new(side(lines, 64), side(cols, 200), 100);
    let mut parser = Parser::new();
    let (first, second) = stream.split_at(stream.len() / 2);
    parser.advance(&mut term, first);
    term.resize(side(resized_lines, 64), side(resized_cols, 200));
    parser.advance(&mut term, second);
});
