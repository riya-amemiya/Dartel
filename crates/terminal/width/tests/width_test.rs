use dartel_width::{width, width_cjk};

#[test]
fn control_characters_have_no_width() {
    for c in ['\0', '\u{1B}', '\u{7F}', '\u{80}', '\u{9F}'] {
        assert_eq!(width(c), None, "{c:?}");
        assert_eq!(width_cjk(c), None, "{c:?}");
    }
}

#[test]
fn printable_ascii_takes_one_cell() {
    for c in ' '..='~' {
        assert_eq!(width(c), Some(1), "{c:?}");
        assert_eq!(width_cjk(c), Some(1), "{c:?}");
    }
}

#[test]
fn no_break_space_takes_one_cell() {
    assert_eq!(width('\u{A0}'), Some(1));
}

#[test]
fn combining_marks_and_format_characters_take_no_cell() {
    for c in ['\u{AD}', '\u{301}', '\u{200D}', '\u{FE0F}'] {
        assert_eq!(width(c), Some(0), "{c:?}");
        assert_eq!(width_cjk(c), Some(0), "{c:?}");
    }
}

#[test]
fn east_asian_wide_characters_take_two_cells() {
    for c in [
        '\u{3042}',
        '\u{4E00}',
        '\u{AC00}',
        '\u{FF21}',
        '\u{1F600}',
        '\u{20000}',
        '\u{30000}',
    ] {
        assert_eq!(width(c), Some(2), "{c:?}");
        assert_eq!(width_cjk(c), Some(2), "{c:?}");
    }
}

#[test]
fn ambiguous_characters_take_one_cell_and_two_in_cjk() {
    for c in ['\u{B1}', '\u{2500}', '\u{E000}', '\u{F0000}'] {
        assert_eq!(width(c), Some(1), "{c:?}");
        assert_eq!(width_cjk(c), Some(2), "{c:?}");
    }
}

#[test]
fn ambiguous_latin_and_greek_letters_stay_narrow_in_cjk() {
    for c in ['\u{C6}', '\u{391}'] {
        assert_eq!(width_cjk(c), Some(1), "{c:?}");
    }
}

#[test]
fn hangul_vowel_and_final_jamo_take_no_cell() {
    for c in ['\u{1160}', '\u{11A8}'] {
        assert_eq!(width(c), Some(0), "{c:?}");
    }
}

#[test]
fn hangul_choseong_filler_takes_two_cells() {
    assert_eq!(width('\u{115F}'), Some(2));
}

#[test]
fn khmer_sign_beyyal_takes_three_cells() {
    assert_eq!(width('\u{17D8}'), Some(3));
    assert_eq!(width_cjk('\u{17D8}'), Some(3));
}

#[test]
fn unassigned_and_noncharacter_code_points_take_one_cell() {
    for c in ['\u{40000}', '\u{10FFFF}'] {
        assert_eq!(width(c), Some(1), "{c:?}");
        assert_eq!(width_cjk(c), Some(1), "{c:?}");
    }
}

#[test]
fn regional_indicator_takes_one_cell() {
    assert_eq!(width('\u{1F1E6}'), Some(1));
}
