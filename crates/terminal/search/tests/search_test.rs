use dartel_search::{Case, Match, Piece, Query, find_all, find_before, find_from, url_at};

fn ranges(query: &Query, haystack: &str) -> Vec<(usize, usize)> {
    find_all(query, haystack.as_bytes(), usize::MAX)
        .iter()
        .map(|found| (found.start(), found.end()))
        .collect()
}

#[test]
fn literal_finds_every_occurrence() {
    let query = Query::literal("ab", Case::Sensitive).unwrap();
    assert_eq!(
        ranges(&query, "ab cab\nabab"),
        [(0, 2), (4, 6), (7, 9), (9, 11)]
    );
}

#[test]
fn match_exposes_its_range() {
    let query = Query::literal("b", Case::Sensitive).unwrap();
    assert_eq!(find_all(&query, b"abc", usize::MAX)[0].range(), 1..2);
}

#[test]
fn smart_case_folds_lowercase_queries_only() {
    assert_eq!(
        ranges(&Query::literal("bar", Case::Smart).unwrap(), "bar Bar BAR"),
        [(0, 3), (4, 7), (8, 11)]
    );
    assert_eq!(
        ranges(&Query::literal("Bar", Case::Smart).unwrap(), "bar Bar BAR"),
        [(4, 7)]
    );
}

#[test]
fn explicit_case_modes_override_the_query_text() {
    assert_eq!(
        ranges(
            &Query::literal("Bar", Case::Insensitive).unwrap(),
            "bar BAR"
        ),
        [(0, 3), (4, 7)]
    );
    assert_eq!(
        ranges(&Query::literal("bar", Case::Sensitive).unwrap(), "bar BAR"),
        [(0, 3)]
    );
}

#[test]
fn literal_treats_regex_syntax_as_text() {
    assert_eq!(
        ranges(&Query::literal("a.c", Case::Smart).unwrap(), "abc a.c A.C"),
        [(4, 7), (8, 11)]
    );
}

#[test]
fn regex_matches_patterns() {
    assert_eq!(
        ranges(&Query::regex("fo+", Case::Sensitive).unwrap(), "fo foo f"),
        [(0, 2), (3, 6)]
    );
}

#[test]
fn regex_without_meta_characters_matches_like_a_literal() {
    assert_eq!(
        ranges(
            &Query::regex("foo-bar", Case::Sensitive).unwrap(),
            "foo-bar Foo-Bar"
        ),
        ranges(
            &Query::literal("foo-bar", Case::Sensitive).unwrap(),
            "foo-bar Foo-Bar"
        )
    );
}

#[test]
fn regex_smart_case_ignores_uppercase_inside_escapes() {
    assert_eq!(
        ranges(&Query::regex(r"\Sbc", Case::Smart).unwrap(), "ABC"),
        [(0, 3)]
    );
    assert_eq!(
        ranges(&Query::regex(r"\SBc", Case::Smart).unwrap(), "aBc abc"),
        [(0, 3)]
    );
    assert_eq!(
        ranges(&Query::regex(r"a\\b", Case::Smart).unwrap(), r"A\B"),
        [(0, 3)]
    );
}

#[test]
fn regex_anchors_apply_to_each_line() {
    assert_eq!(
        ranges(
            &Query::regex("^b$", Case::Sensitive).unwrap(),
            "a\nb\nbb\nb"
        ),
        [(2, 3), (7, 8)]
    );
}

#[test]
fn matches_never_span_line_terminators() {
    assert_eq!(
        ranges(
            &Query::regex(r"a\sb", Case::Sensitive).unwrap(),
            "a b\na\nb"
        ),
        [(0, 3)]
    );
}

#[test]
fn empty_matches_are_skipped() {
    assert_eq!(
        ranges(&Query::literal("", Case::Sensitive).unwrap(), "abc"),
        []
    );
    assert_eq!(
        ranges(&Query::regex("x*", Case::Sensitive).unwrap(), "axxb"),
        [(1, 3)]
    );
}

#[test]
fn invalid_regex_is_an_error() {
    assert!(Query::regex("(", Case::Smart).is_err());
}

#[test]
fn limit_caps_the_number_of_matches() {
    let query = Query::literal("a", Case::Sensitive).unwrap();
    assert_eq!(find_all(&query, b"aaaaa", 2).len(), 2);
}

#[test]
fn find_at_starts_from_the_given_offset() {
    let query = Query::literal("ab", Case::Sensitive).unwrap();
    assert_eq!(
        query.find_at(b"abab", 1).map(|found| found.start()),
        Some(2)
    );
    assert_eq!(query.find_at(b"abab", 3), None);
    assert_eq!(query.find_at(b"abab", 9), None);
    assert_eq!(
        Query::regex("a.", Case::Sensitive)
            .unwrap()
            .find_at(b"abab", 9),
        None
    );
}

#[test]
fn multibyte_queries_match_byte_ranges() {
    let query = Query::literal("\u{65E5}\u{672C}", Case::Smart).unwrap();
    assert_eq!(ranges(&query, "a\u{65E5}\u{672C}b"), [(1, 7)]);
}

#[test]
fn large_haystacks_match_a_sequential_scan() {
    let haystack: String = (0..60_000)
        .map(|line| {
            if line % 997 == 0 {
                format!("line {line} holds the Needle here\n")
            } else {
                format!("line {line} holds nothing of note\n")
            }
        })
        .collect();
    assert!(haystack.len() > 1 << 20);
    for query in [
        Query::literal("Needle", Case::Sensitive).unwrap(),
        Query::literal("needle", Case::Smart).unwrap(),
        Query::regex(r"N\w+le here$", Case::Sensitive).unwrap(),
    ] {
        assert_eq!(
            ranges(&query, &haystack)
                .iter()
                .map(|&(start, _)| start)
                .collect::<Vec<_>>(),
            haystack
                .match_indices("Needle")
                .map(|(start, _)| start)
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn large_haystacks_respect_the_limit() {
    let haystack = "needle in every line\n".repeat(80_000);
    let query = Query::literal("needle", Case::Sensitive).unwrap();
    assert_eq!(ranges(&query, &haystack)[..3], [(0, 6), (21, 27), (42, 48)]);
    assert_eq!(find_all(&query, haystack.as_bytes(), 5).len(), 5);
}

fn whole(haystack: &str) -> [Piece<'_>; 1] {
    [Piece {
        start: 0,
        text: haystack.as_bytes(),
    }]
}

fn before(query: &Query, haystack: &str, end: usize, limit: usize) -> Vec<(usize, usize)> {
    find_before(query, &whole(haystack), 0..end, limit)
        .iter()
        .map(|found| (found.start(), found.end()))
        .collect()
}

#[test]
fn find_before_keeps_the_last_matches_in_order() {
    let query = Query::literal("a", Case::Sensitive).unwrap();
    assert_eq!(before(&query, "a\naa\na", 6, 2), [(3, 4), (5, 6)]);
    assert_eq!(before(&query, "a\naa\na", 6, 9).len(), 4);
}

#[test]
fn find_before_stops_at_the_start_of_the_range() {
    let query = Query::literal("a", Case::Sensitive).unwrap();
    assert_eq!(
        find_before(&query, &whole("a\na\na"), 2..5, 9)
            .iter()
            .map(Match::start)
            .collect::<Vec<_>>(),
        [2, 4]
    );
}

#[test]
fn find_before_reads_the_rest_of_the_line_after_the_range() {
    let query = Query::regex("ab|a$", Case::Sensitive).unwrap();
    assert_eq!(before(&query, "a ab\n", 3, 9), [(2, 4)]);
    assert_eq!(before(&query, "a ab\n", 1, 9), []);
}

#[test]
fn find_before_reads_a_line_longer_than_a_block_as_a_whole() {
    let haystack = format!("{}\n{}b\n", "a".repeat(9), "a".repeat(200_001));
    let query = Query::regex("aa|b", Case::Sensitive).unwrap();
    let found = before(&query, &haystack, haystack.len(), 2);
    assert_eq!(found, [(200_008, 200_010), (200_011, 200_012)]);
    assert_eq!(
        before(&query, &haystack, haystack.len(), usize::MAX),
        ranges(&query, &haystack)
    );
}

#[test]
fn find_before_finds_matches_on_both_sides_of_text_without_one() {
    let haystack = format!(
        "needle\nneedle\n{}needle\n",
        "a plain line\n".repeat(60_000)
    );
    let query = Query::literal("needle", Case::Sensitive).unwrap();
    assert_eq!(
        before(&query, &haystack, haystack.len(), 2),
        [(7, 13), (780_014, 780_020)]
    );
}

#[test]
fn find_before_matches_a_forward_scan_of_a_large_haystack() {
    let haystack = "needle in every line\n".repeat(80_000);
    let query = Query::literal("needle", Case::Sensitive).unwrap();
    let every = ranges(&query, &haystack);
    assert_eq!(before(&query, &haystack, haystack.len(), usize::MAX), every);
    assert_eq!(
        before(&query, &haystack, haystack.len(), 30_000),
        every[50_000..]
    );
}

#[test]
fn url_at_finds_the_url_around_the_offset() {
    assert_eq!(url_at(b"see https://e.test/a b", 10), Some(4..20));
    assert_eq!(url_at(b"see https://e.test/a b", 4), Some(4..20));
    assert_eq!(url_at(b"see https://e.test/a b", 19), Some(4..20));
}

#[test]
fn url_at_is_absent_outside_a_url() {
    assert_eq!(url_at(b"see https://e.test/a b", 1), None);
    assert_eq!(url_at(b"see https://e.test/a b", 20), None);
    assert_eq!(url_at(b"no url here", 3), None);
}

#[test]
fn url_at_picks_the_url_that_holds_the_offset() {
    assert_eq!(url_at(b"http://a.test http://b.test", 16), Some(14..27));
}

#[test]
fn url_at_accepts_the_known_schemes() {
    for text in [
        "http://a.test",
        "https://a.test",
        "ftp://a.test",
        "file:///tmp/a",
    ] {
        assert_eq!(url_at(text.as_bytes(), 0), Some(0..text.len()));
    }
    assert_eq!(url_at(b"gopher://a.test", 9), None);
}

#[test]
fn url_at_drops_trailing_punctuation() {
    assert_eq!(url_at(b"https://e.test/a.", 0), Some(0..16));
    assert_eq!(url_at(b"https://e.test/a?!,;:", 0), Some(0..16));
}

#[test]
fn url_at_keeps_balanced_brackets_and_drops_unbalanced_ones() {
    assert_eq!(url_at(b"https://e.test/a_(b)", 0), Some(0..20));
    assert_eq!(url_at(b"(https://e.test/a)", 5), Some(1..17));
    assert_eq!(url_at(b"https://e.test/a[1]", 0), Some(0..19));
    assert_eq!(url_at(b"[https://e.test/a]", 5), Some(1..17));
}

#[test]
fn url_at_stops_at_quotes_brackets_and_spaces() {
    assert_eq!(url_at(b"\"https://e.test/a\" x", 3), Some(1..17));
    assert_eq!(url_at(b"<https://e.test/a>", 3), Some(1..17));
    assert_eq!(url_at(b"https://e.test/a\tb", 3), Some(0..16));
}

fn pieces<'a>(texts: &[&'a str], first: usize) -> Vec<Piece<'a>> {
    texts
        .iter()
        .scan(first, |start, text| {
            let piece = Piece {
                start: *start,
                text: text.as_bytes(),
            };
            *start += text.len();
            Some(piece)
        })
        .collect()
}

fn starts(found: &[Match]) -> Vec<usize> {
    found.iter().map(Match::start).collect()
}

#[test]
fn find_from_reports_the_offsets_of_matches_in_every_piece() {
    let query = Query::literal("ab", Case::Sensitive).unwrap();
    let pieces = pieces(&["ab x\n", "x\n", "x ab\nab\n"], 100);
    assert_eq!(starts(&find_from(&query, &pieces, 100, 9)), [100, 109, 112]);
    assert_eq!(starts(&find_from(&query, &pieces, 100, 2)), [100, 109]);
}

#[test]
fn find_from_starts_inside_a_piece() {
    let query = Query::regex("^a|a$", Case::Sensitive).unwrap();
    let pieces = pieces(&["a\naa a\n", "a\n"], 0);
    assert_eq!(starts(&find_from(&query, &pieces, 3, 9)), [5, 7]);
}

#[test]
fn find_before_keeps_the_last_matches_of_several_pieces() {
    let query = Query::literal("a", Case::Sensitive).unwrap();
    let pieces = pieces(&["a\na\n", "b\n", "a a\n"], 10);
    assert_eq!(
        starts(&find_before(&query, &pieces, 10..20, 3)),
        [12, 16, 18]
    );
    assert_eq!(starts(&find_before(&query, &pieces, 11..17, 9)), [12, 16]);
}

#[test]
fn pieces_of_a_large_text_match_like_the_whole_text() {
    let texts: Vec<String> = (0..300)
        .map(|piece| {
            (0..256)
                .map(|line| {
                    if (piece * 256 + line) % 997 == 0 {
                        "a line with the needle in it\n"
                    } else {
                        "a line with nothing of note\n"
                    }
                })
                .collect()
        })
        .collect();
    let haystack = texts.concat();
    assert!(haystack.len() > 1 << 20);
    let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
    let pieces = pieces(&texts, 0);
    let query = Query::literal("needle", Case::Sensitive).unwrap();
    let all = find_all(&query, haystack.as_bytes(), usize::MAX);
    assert_eq!(all.len(), 78);
    assert_eq!(find_from(&query, &pieces, 0, usize::MAX), all);
    assert_eq!(
        find_before(&query, &pieces, 0..haystack.len(), usize::MAX),
        all
    );
    assert_eq!(
        find_before(&query, &pieces, 0..haystack.len(), 3),
        all[all.len() - 3..]
    );
}
