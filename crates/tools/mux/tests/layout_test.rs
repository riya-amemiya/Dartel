#![cfg(unix)]

use dartel_mux::layout::{Arrangement, Direction, Layout, Limits, Rect, Side};

const AREA: Rect = Rect {
    x: 0,
    y: 0,
    cols: 80,
    lines: 23,
};
const LIMITS: Limits = Limits {
    border: 1,
    cols: 2,
    lines: 1,
};
const WIDE: Limits = Limits {
    border: 4,
    cols: 20,
    lines: 30,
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

fn columns() -> Layout {
    let mut layout = Layout::Pane(1);
    assert!(layout.split(1, Side::Right, 2));
    assert!(layout.split(2, Side::Right, 3));
    layout
}

fn shifted(mut layout: Layout, border: usize, to: u16) -> Arrangement {
    assert!(layout.shift(border, to, AREA, LIMITS));
    layout.arrange(AREA, LIMITS)
}

#[test]
fn a_single_pane_takes_the_whole_area() {
    let arrangement = Layout::Pane(7).arrange(AREA, LIMITS);
    assert_eq!(arrangement.panes, [(7, AREA)]);
    assert_eq!(arrangement.borders, Vec::<(Side, Rect)>::new());
}

#[test]
fn a_split_to_the_right_puts_a_border_column_between_the_halves() {
    let mut layout = Layout::Pane(1);
    assert!(layout.split(1, Side::Right, 2));
    let arrangement = layout.arrange(AREA, LIMITS);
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
    let arrangement = layout.arrange(AREA, LIMITS);
    assert_eq!(
        arrangement.panes,
        [(1, rect(0, 0, 80, 11)), (2, rect(0, 12, 80, 11))]
    );
    assert_eq!(arrangement.borders, [(Side::Below, rect(0, 11, 80, 1))]);
}

#[test]
fn a_nested_split_divides_the_pane_that_was_split() {
    let arrangement = three().arrange(AREA, LIMITS);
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
fn a_wide_border_separates_the_halves_and_their_neighbors() {
    let mut layout = Layout::Pane(1);
    assert!(layout.split(1, Side::Right, 2));
    let arrangement = layout.arrange(rect(10, 0, 104, 50), WIDE);
    assert_eq!(
        arrangement.panes,
        [(1, rect(10, 0, 50, 50)), (2, rect(64, 0, 50, 50))]
    );
    assert_eq!(arrangement.borders, [(Side::Right, rect(60, 0, 4, 50))]);
    assert_eq!(arrangement.neighbor(1, Direction::Right), Some(2));
    assert_eq!(arrangement.neighbor(2, Direction::Left), Some(1));
}

#[test]
fn a_small_area_leaves_every_pane_its_smallest_size() {
    assert_eq!(
        columns().arrange(rect(0, 0, 8, 1), LIMITS).panes,
        [
            (1, rect(0, 0, 2, 1)),
            (2, rect(3, 0, 2, 1)),
            (3, rect(6, 0, 2, 1)),
        ]
    );
}

#[test]
fn an_area_without_room_for_every_pane_is_still_divided() {
    let area = rect(0, 0, 3, 1);
    let arrangement = columns().arrange(area, LIMITS);
    assert_eq!(arrangement.panes.len(), 3);
    assert!(
        arrangement
            .panes
            .iter()
            .all(|(_, pane)| pane.x + pane.cols <= area.cols)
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
        layout.arrange(AREA, LIMITS).panes,
        [(2, rect(0, 0, 80, 11)), (3, rect(0, 12, 80, 11))]
    );
}

#[test]
fn removing_a_nested_pane_keeps_the_outer_split() {
    let mut layout = three();
    assert!(layout.remove(3));
    assert_eq!(
        layout.arrange(AREA, LIMITS).panes,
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
    assert!(rect(0, 0, 5, 1).fits(Side::Right, LIMITS));
    assert!(!rect(0, 0, 4, 1).fits(Side::Right, LIMITS));
    assert!(rect(0, 0, 1, 3).fits(Side::Below, LIMITS));
    assert!(!rect(0, 0, 1, 2).fits(Side::Below, LIMITS));
    assert!(rect(0, 0, 44, 1).fits(Side::Right, WIDE));
    assert!(!rect(0, 0, 43, 1).fits(Side::Right, WIDE));
    assert!(rect(0, 0, 1, 64).fits(Side::Below, WIDE));
    assert!(!rect(0, 0, 1, 63).fits(Side::Below, WIDE));
}

#[test]
fn swap_exchanges_the_places_of_two_panes() {
    let mut layout = three();
    assert!(layout.swap(1, 3));
    assert_eq!(
        layout.arrange(AREA, LIMITS).panes,
        [
            (3, rect(0, 0, 39, 23)),
            (2, rect(40, 0, 40, 11)),
            (1, rect(40, 12, 40, 11)),
        ]
    );
}

#[test]
fn swap_refuses_a_missing_pane() {
    let mut layout = three();
    assert!(!layout.swap(1, 9));
    assert!(!layout.swap(9, 1));
    assert_eq!(layout, three());
}

#[test]
fn equalize_gives_the_panes_of_a_row_the_same_width() {
    let mut layout = columns();
    layout.equalize(AREA, LIMITS);
    assert_eq!(
        layout.arrange(AREA, LIMITS).panes,
        [
            (1, rect(0, 0, 26, 23)),
            (2, rect(27, 0, 26, 23)),
            (3, rect(54, 0, 26, 23)),
        ]
    );
}

#[test]
fn equalize_gives_a_row_that_was_split_at_its_first_pane_the_same_width() {
    let mut layout = Layout::Pane(1);
    assert!(layout.split(1, Side::Right, 3));
    assert!(layout.split(1, Side::Right, 2));
    layout.equalize(AREA, LIMITS);
    assert_eq!(
        layout.arrange(AREA, LIMITS).panes,
        [
            (1, rect(0, 0, 26, 23)),
            (2, rect(27, 0, 26, 23)),
            (3, rect(54, 0, 26, 23)),
        ]
    );
}

#[test]
fn equalize_gives_the_panes_of_a_stack_the_same_height() {
    let mut layout = Layout::Pane(1);
    assert!(layout.split(1, Side::Below, 2));
    assert!(layout.split(2, Side::Below, 3));
    layout.equalize(AREA, LIMITS);
    assert_eq!(
        layout.arrange(AREA, LIMITS).panes,
        [
            (1, rect(0, 0, 80, 7)),
            (2, rect(0, 8, 80, 7)),
            (3, rect(0, 16, 80, 7)),
        ]
    );
}

#[test]
fn equalize_counts_a_stack_in_a_row_as_one_pane() {
    let mut layout = three();
    assert!(layout.shift(0, 20, AREA, LIMITS));
    assert!(layout.shift(1, 5, AREA, LIMITS));
    layout.equalize(AREA, LIMITS);
    assert_eq!(
        layout.arrange(AREA, LIMITS).panes,
        three().arrange(AREA, LIMITS).panes
    );
}

#[test]
fn equalize_takes_the_width_of_the_borders_out_of_the_shares() {
    let mut layout = columns();
    let area = rect(10, 0, 98, 50);
    layout.equalize(area, WIDE);
    assert_eq!(
        layout.arrange(area, WIDE).panes,
        [
            (1, rect(10, 0, 30, 50)),
            (2, rect(44, 0, 30, 50)),
            (3, rect(78, 0, 30, 50)),
        ]
    );
}

#[test]
fn equalize_in_an_area_without_room_shares_a_larger_one_evenly() {
    let mut layout = columns();
    layout.equalize(rect(0, 0, 1, 1), LIMITS);
    assert_eq!(
        layout.arrange(AREA, LIMITS).panes,
        [
            (1, rect(0, 0, 26, 23)),
            (2, rect(27, 0, 26, 23)),
            (3, rect(54, 0, 26, 23)),
        ]
    );
}

#[test]
fn equalize_leaves_a_single_pane_as_it_is() {
    let mut layout = Layout::Pane(1);
    layout.equalize(AREA, LIMITS);
    assert_eq!(layout, Layout::Pane(1));
}

#[test]
fn nudge_moves_the_border_after_a_pane_by_a_step() {
    let mut layout = columns();
    assert!(layout.nudge(1, Direction::Right, 5, AREA, LIMITS));
    assert_eq!(
        layout.arrange(AREA, LIMITS).rect(1),
        Some(rect(0, 0, 44, 23))
    );
    assert!(layout.nudge(1, Direction::Left, 5, AREA, LIMITS));
    assert_eq!(
        layout.arrange(AREA, LIMITS).rect(1),
        Some(rect(0, 0, 39, 23))
    );
}

#[test]
fn nudge_moves_the_border_before_the_last_pane_of_a_row() {
    let mut layout = columns();
    assert!(layout.nudge(3, Direction::Right, 1, AREA, LIMITS));
    assert_eq!(
        layout.arrange(AREA, LIMITS).rect(3),
        Some(rect(61, 0, 19, 23))
    );
}

#[test]
fn nudge_moves_a_border_between_stacked_panes_up_and_down() {
    let mut layout = three();
    assert!(layout.nudge(3, Direction::Up, 2, AREA, LIMITS));
    assert_eq!(
        layout.arrange(AREA, LIMITS).rect(3),
        Some(rect(40, 10, 40, 13))
    );
    assert!(layout.nudge(2, Direction::Down, 2, AREA, LIMITS));
    assert_eq!(
        layout.arrange(AREA, LIMITS).rect(3),
        Some(rect(40, 12, 40, 11))
    );
}

#[test]
fn nudge_stops_at_the_smallest_size_of_a_pane() {
    let mut layout = three();
    assert!(layout.nudge(1, Direction::Left, 200, AREA, LIMITS));
    assert_eq!(
        layout.arrange(AREA, LIMITS).rect(1),
        Some(rect(0, 0, 2, 23))
    );
    assert!(!layout.nudge(1, Direction::Left, 1, AREA, LIMITS));
}

#[test]
fn nudge_refuses_a_pane_without_a_border_on_that_axis() {
    let mut layout = three();
    assert!(!layout.nudge(1, Direction::Up, 1, AREA, LIMITS));
    assert_eq!(layout, three());
}

#[test]
fn shift_moves_a_border_to_a_column() {
    assert_eq!(
        shifted(three(), 0, 20).panes,
        [
            (1, rect(0, 0, 20, 23)),
            (2, rect(21, 0, 59, 11)),
            (3, rect(21, 12, 59, 11)),
        ]
    );
}

#[test]
fn shift_moves_a_nested_border_to_a_line() {
    assert_eq!(
        shifted(three(), 1, 5).panes,
        [
            (1, rect(0, 0, 39, 23)),
            (2, rect(40, 0, 40, 5)),
            (3, rect(40, 6, 40, 17)),
        ]
    );
}

#[test]
fn shift_leaves_the_other_borders_in_place() {
    let mut layout = three();
    assert!(layout.split(3, Side::Right, 4));
    assert_eq!(
        shifted(layout, 0, 30).borders,
        [
            (Side::Right, rect(30, 0, 1, 23)),
            (Side::Below, rect(31, 11, 49, 1)),
            (Side::Right, rect(59, 12, 1, 11)),
        ]
    );
}

#[test]
fn shift_pushes_the_next_border_when_a_pane_is_at_its_smallest_size() {
    assert_eq!(
        shifted(columns(), 0, 200).panes,
        [
            (1, rect(0, 0, 74, 23)),
            (2, rect(75, 0, 2, 23)),
            (3, rect(78, 0, 2, 23)),
        ]
    );
}

#[test]
fn shift_leaves_the_first_pane_its_smallest_size() {
    assert_eq!(shifted(columns(), 0, 0).rect(1), Some(rect(0, 0, 2, 23)));
}

#[test]
fn shift_refuses_a_missing_border() {
    let mut layout = columns();
    assert!(!layout.shift(2, 10, AREA, LIMITS));
    assert_eq!(layout, columns());
    assert!(!Layout::Pane(1).shift(0, 10, AREA, LIMITS));
}

#[test]
fn shift_to_the_same_place_changes_nothing() {
    let mut layout = columns();
    assert!(!layout.shift(0, 39, AREA, LIMITS));
    assert_eq!(layout, columns());
}

#[test]
fn shift_refuses_an_area_without_room_for_every_pane() {
    let mut layout = columns();
    assert!(!layout.shift(0, 1, rect(0, 0, 4, 1), LIMITS));
    assert_eq!(layout, columns());
}

#[test]
fn a_moved_border_keeps_its_share_of_a_new_size() {
    let mut layout = Layout::Pane(1);
    assert!(layout.split(1, Side::Right, 2));
    assert!(layout.shift(0, 20, rect(0, 0, 81, 23), LIMITS));
    let borders = |cols| layout.arrange(rect(0, 0, cols, 23), LIMITS).borders;
    assert_eq!(borders(161), [(Side::Right, rect(40, 0, 1, 23))]);
    assert_eq!(borders(41), [(Side::Right, rect(10, 0, 1, 23))]);
    assert_eq!(borders(81), [(Side::Right, rect(20, 0, 1, 23))]);
}

#[test]
fn neighbor_finds_the_pane_across_a_border() {
    let arrangement = three().arrange(AREA, LIMITS);
    assert_eq!(arrangement.neighbor(1, Direction::Right), Some(2));
    assert_eq!(arrangement.neighbor(3, Direction::Left), Some(1));
    assert_eq!(arrangement.neighbor(2, Direction::Down), Some(3));
    assert_eq!(arrangement.neighbor(3, Direction::Up), Some(2));
}

#[test]
fn neighbor_finds_nothing_past_the_edge_or_for_a_missing_pane() {
    let arrangement = three().arrange(AREA, LIMITS);
    assert_eq!(arrangement.neighbor(1, Direction::Left), None);
    assert_eq!(arrangement.neighbor(2, Direction::Right), None);
    assert_eq!(arrangement.neighbor(9, Direction::Up), None);
}

#[test]
fn rect_gives_the_area_of_a_pane() {
    let arrangement = three().arrange(AREA, LIMITS);
    assert_eq!(arrangement.rect(3), Some(rect(40, 12, 40, 11)));
    assert_eq!(arrangement.rect(9), None);
}

#[test]
fn pane_at_finds_the_pane_that_holds_a_cell() {
    let arrangement = three().arrange(AREA, LIMITS);
    assert_eq!(arrangement.pane_at(38, 22), Some(1));
    assert_eq!(arrangement.pane_at(79, 12), Some(3));
    assert_eq!(arrangement.pane_at(39, 22), None);
    assert_eq!(arrangement.pane_at(80, 12), None);
}

#[test]
fn border_at_finds_the_border_that_holds_a_cell() {
    let arrangement = three().arrange(AREA, LIMITS);
    assert_eq!(arrangement.border_at(39, 5), Some(0));
    assert_eq!(arrangement.border_at(50, 11), Some(1));
    assert_eq!(arrangement.border_at(38, 11), None);
}

#[test]
fn edge_gives_the_border_after_a_pane_or_else_the_one_before_it() {
    let arrangement = columns().arrange(AREA, LIMITS);
    assert_eq!(arrangement.edge(1, Side::Right), Some(0));
    assert_eq!(arrangement.edge(2, Side::Right), Some(1));
    assert_eq!(arrangement.edge(3, Side::Right), Some(1));
}

#[test]
fn edge_finds_nothing_without_a_border_on_that_side_or_for_a_missing_pane() {
    let arrangement = three().arrange(AREA, LIMITS);
    assert_eq!(arrangement.edge(1, Side::Below), None);
    assert_eq!(arrangement.edge(9, Side::Right), None);
}
