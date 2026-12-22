use dartel_term::Term;
use dartel_vt::Parser;

fn fed(lines: usize, cols: usize, input: &str) -> Term {
    let mut term = Term::new(lines, cols, 100);
    Parser::new().advance(&mut term, input.as_bytes());
    term
}

fn rows(term: &Term) -> String {
    let screen = term.screen_json();
    let (_, rows) = screen.split_once(r#""rows":"#).unwrap();
    rows.strip_suffix('}').unwrap().to_owned()
}

fn runs(input: &str) -> String {
    let rows = rows(&fed(1, 40, input));
    let (_, runs) = rows.split_once(r#""runs":"#).unwrap();
    runs.strip_suffix("}]").unwrap().to_owned()
}

#[test]
fn screen_holds_the_size_the_cursor_and_the_rows() {
    assert_eq!(
        fed(3, 10, "ab").screen_json(),
        concat!(
            r#"{"lines":3,"columns":10,"alternate_screen":false,"#,
            r#""cursor":{"line":1,"column":3,"visible":true},"#,
            r#""rows":[{"line":1,"text":"ab","runs":[]}]}"#
        )
    );
}

#[test]
fn full_screen_program_is_reported_as_the_alternate_screen() {
    assert_eq!(
        fed(2, 10, "shell\x1b[?1049h").screen_json(),
        concat!(
            r#"{"lines":2,"columns":10,"alternate_screen":true,"#,
            r#""cursor":{"line":1,"column":6,"visible":true},"rows":[]}"#
        )
    );
}

#[test]
fn hidden_cursor_is_not_visible() {
    assert!(
        fed(2, 10, "\x1b[2;4H\x1b[?25l")
            .screen_json()
            .contains(r#""cursor":{"line":2,"column":4,"visible":false}"#)
    );
}

#[test]
fn cursor_waiting_to_wrap_stays_in_the_last_column() {
    assert!(
        fed(2, 4, "abcd")
            .screen_json()
            .contains(r#""cursor":{"line":1,"column":4,"visible":true}"#)
    );
}

#[test]
fn reversed_menu_item_is_a_run_of_its_row() {
    assert_eq!(
        rows(&fed(3, 10, "  one\r\n\x1b[7m> two\x1b[0m\r\n  three")),
        concat!(
            r#"[{"line":1,"text":"  one","runs":[]},"#,
            r#"{"line":2,"text":"> two","runs":[{"column":1,"text":"> two","reverse":true}]},"#,
            r#"{"line":3,"text":"  three","runs":[]}]"#
        )
    );
}

#[test]
fn reverse_screen_mode_swaps_the_reversed_parts() {
    assert_eq!(
        runs("\x1b[?5ha\x1b[7mb"),
        r#"[{"column":1,"text":"a","reverse":true}]"#
    );
}

#[test]
fn palette_color_is_its_number() {
    assert_eq!(
        runs("\x1b[31;48;5;208mx"),
        r#"[{"column":1,"text":"x","foreground":1,"background":208}]"#
    );
}

#[test]
fn direct_color_is_a_hex_string() {
    assert_eq!(
        runs("\x1b[38;2;255;135;0;48;2;0;0;1mx"),
        r##"[{"column":1,"text":"x","foreground":"#ff8700","background":"#000001"}]"##
    );
}

#[test]
fn every_attribute_has_its_name() {
    for (code, name) in [
        ("1", "bold"),
        ("2", "dim"),
        ("3", "italic"),
        ("4", "underline"),
        ("4:3", "underline"),
        ("5", "blink"),
        ("7", "reverse"),
        ("8", "hidden"),
        ("9", "strikethrough"),
    ] {
        assert_eq!(
            runs(&format!("\x1b[{code}mx")),
            format!(r#"[{{"column":1,"text":"x","{name}":true}}]"#)
        );
    }
}

#[test]
fn each_change_of_style_starts_a_run() {
    assert_eq!(
        runs("a\x1b[1mbc\x1b[31md\x1b[0me"),
        concat!(
            r#"[{"column":2,"text":"bc","bold":true},"#,
            r#"{"column":4,"text":"d","foreground":1,"bold":true}]"#
        )
    );
}

#[test]
fn link_and_underline_color_start_no_run() {
    assert_eq!(
        runs("a\x1b]8;;https://a.example\x1b\\b\x1b]8;;\x1b\\\x1b[58;5;1mc"),
        "[]"
    );
}

#[test]
fn wide_character_takes_two_columns() {
    assert_eq!(
        runs("\u{3042}\x1b[1m\u{3044}\x1b[0m\x1b[3mx"),
        concat!(
            "[{\"column\":3,\"text\":\"\u{3044}\",\"bold\":true},",
            r#"{"column":5,"text":"x","italic":true}]"#
        )
    );
}

#[test]
fn rows_without_text_are_left_out() {
    assert_eq!(
        rows(&fed(4, 10, "a\r\n\r\nb")),
        r#"[{"line":1,"text":"a","runs":[]},{"line":3,"text":"b","runs":[]}]"#
    );
}

#[test]
fn colored_blanks_after_the_last_character_are_left_out() {
    assert_eq!(
        rows(&fed(2, 10, "\x1b[44mab\x1b[K\x1b[2;1H\x1b[K")),
        r#"[{"line":1,"text":"ab","runs":[{"column":1,"text":"ab","background":4}]}]"#
    );
}

#[test]
fn quotes_and_backslashes_are_escaped() {
    assert_eq!(
        rows(&fed(1, 10, r#"a"b\"#)),
        r#"[{"line":1,"text":"a\"b\\","runs":[]}]"#
    );
}

#[test]
fn view_in_the_scrollback_leaves_the_screen_as_it_is() {
    let mut term = fed(2, 10, "one\r\ntwo\r\nthree\r\nfour");
    let screen = term.screen_json();
    term.scroll_display(2);
    assert_eq!(term.screen_json(), screen);
    assert_eq!(
        rows(&term),
        r#"[{"line":1,"text":"three","runs":[]},{"line":2,"text":"four","runs":[]}]"#
    );
}
