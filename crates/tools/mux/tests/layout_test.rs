#![cfg(unix)]

use dartel_mux::layout::{Direction, Layout, Rect, Side};

const AREA: Rect = Rect {
    x: 0,
    y: 0,
    cols: 80,
    lines: 23,
};

fn rect(x: u16, y: u16, cols: u16, lines: u16) -> Rect {
    Rect { x, y, cols, lines }
}

fn three() -> Layout {
    let mut layout = Layout::Pane(1);
    assert!(layout.split(1, Side::Right, 2));
    assert!(layout.split(2, Side::Below, 3));
    layout
}

#[test]
fn a_single_pane_takes_the_whole_area() {
    let arrangement = Layout::Pane(7).arrange(AREA);
    assert_eq!(arrangement.panes, [(7, AREA)]);
    assert_eq!(arrangement.borders, Vec::<(Side, Rect)>::new());
}

#[test]
fn a_split_to_the_right_puts_a_border_column_between_the_halves() {
    let mut layout = Layout::Pane(1);
    assert!(layout.split(1, Side::Right, 2));
    let arrangement = layout.arrange(AREA);
    assert_eq!(
        arrangement.panes,
        [(1, rect(0, 0, 39, 23)), (2, rect(40, 0, 40, 23))]
    );
    assert_eq!(arrangement.borders, [(Side::Right, rect(39, 0, 1, 23))]);
}

#[test]
fn a_split_below_puts_a_border_line_between_the_halves() {
    let mut layout = Layout::Pane(1);
    assert!(layout.split(1, Side::Below, 2));
    let arrangement = layout.arrange(AREA);
    assert_eq!(
        arrangement.panes,
        [(1, rect(0, 0, 80, 11)), (2, rect(0, 12, 80, 11))]
    );
    assert_eq!(arrangement.borders, [(Side::Below, rect(0, 11, 80, 1))]);
}

#[test]
fn a_nested_split_divides_the_pane_that_was_split() {
    let arrangement = three().arrange(AREA);
    assert_eq!(
        arrangement.panes,
        [
            (1, rect(0, 0, 39, 23)),
            (2, rect(40, 0, 40, 11)),
            (3, rect(40, 12, 40, 11)),
        ]
    );
    assert_eq!(
        arrangement.borders,
        [
            (Side::Right, rect(39, 0, 1, 23)),
            (Side::Below, rect(40, 11, 40, 1)),
        ]
    );
}

#[test]
fn split_refuses_a_pane_that_is_not_in_the_layout() {
    let mut layout = Layout::Pane(1);
    assert!(!layout.split(5, Side::Right, 2));
    assert_eq!(layout, Layout::Pane(1));
}

#[test]
fn panes_lists_the_panes_from_left_to_right_and_top_to_bottom() {
    assert_eq!(three().panes(), [1, 2, 3]);
}

#[test]
fn contains_finds_only_the_panes_of_the_layout() {
    let layout = three();
    assert!(layout.contains(3));
    assert!(!layout.contains(4));
}

#[test]
fn removing_a_pane_gives_its_area_to_its_sibling() {
    let mut layout = three();
    assert!(layout.remove(1));
    assert_eq!(layout.panes(), [2, 3]);
    assert_eq!(
        layout.arrange(AREA).panes,
        [(2, rect(0, 0, 80, 11)), (3, rect(0, 12, 80, 11))]
    );
}

#[test]
fn removing_a_nested_pane_keeps_the_outer_split() {
    let mut layout = three();
    assert!(layout.remove(3));
    assert_eq!(
        layout.arrange(AREA).panes,
        [(1, rect(0, 0, 39, 23)), (2, rect(40, 0, 40, 23))]
    );
}

#[test]
fn remove_refuses_the_only_pane_and_a_missing_pane() {
    let mut layout = Layout::Pane(1);
    assert!(!layout.remove(1));
    let mut layout = three();
    assert!(!layout.remove(9));
    assert_eq!(layout, three());
}

#[test]
fn fits_needs_room_for_two_panes_and_a_border() {
    assert!(rect(0, 0, 5, 1).fits(Side::Right));
    assert!(!rect(0, 0, 4, 1).fits(Side::Right));
    assert!(rect(0, 0, 1, 3).fits(Side::Below));
    assert!(!rect(0, 0, 1, 2).fits(Side::Below));
}

#[test]
fn neighbor_finds_the_pane_across_a_border() {
    let arrangement = three().arrange(AREA);
    assert_eq!(arrangement.neighbor(1, Direction::Right), Some(2));
    assert_eq!(arrangement.neighbor(3, Direction::Left), Some(1));
    assert_eq!(arrangement.neighbor(2, Direction::Down), Some(3));
    assert_eq!(arrangement.neighbor(3, Direction::Up), Some(2));
}

#[test]
fn neighbor_finds_nothing_past_the_edge_or_for_a_missing_pane() {
    let arrangement = three().arrange(AREA);
    assert_eq!(arrangement.neighbor(1, Direction::Left), None);
    assert_eq!(arrangement.neighbor(2, Direction::Right), None);
    assert_eq!(arrangement.neighbor(9, Direction::Up), None);
}

#[test]
fn rect_gives_the_area_of_a_pane() {
    let arrangement = three().arrange(AREA);
    assert_eq!(arrangement.rect(3), Some(rect(40, 12, 40, 11)));
    assert_eq!(arrangement.rect(9), None);
}
