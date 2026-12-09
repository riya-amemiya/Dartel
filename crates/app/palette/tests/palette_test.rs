use dartel_config::Action;
use dartel_palette::{Usage, lines};

fn label(action: Action) -> &'static str {
    action.name()
}

fn output() -> Vec<(usize, String)> {
    [
        "Compiling dartel",
        "warning: unused",
        "Finished dev",
        "error: failed",
    ]
    .into_iter()
    .enumerate()
    .map(|(index, text)| (index + 10, text.to_owned()))
    .collect()
}

#[test]
fn lines_keep_the_matching_rows_in_their_order() {
    assert_eq!(lines("ING", &output(), 10), [0, 1]);
}

#[test]
fn lines_with_an_empty_query_keep_every_row() {
    assert_eq!(lines("", &output(), 10), [0, 1, 2, 3]);
}

#[test]
fn lines_stop_at_the_limit() {
    assert_eq!(lines("", &output(), 2), [0, 1]);
}

#[test]
fn recent_actions_come_first_in_the_order_of_use() {
    let mut usage = Usage::default();
    usage.record(Action::ZoomIn);
    usage.record(Action::Search);
    assert_eq!(
        usage.choices("", label)[..3],
        [Action::Search, Action::ZoomIn, Action::Paste]
    );
}

#[test]
fn unused_actions_keep_their_default_order() {
    assert_eq!(
        Usage::default().choices("", label)[..3],
        [Action::Paste, Action::Copy, Action::CopyOutput]
    );
}

#[test]
fn choices_leave_out_the_command_palette() {
    assert!(
        !Usage::default()
            .choices("", label)
            .contains(&Action::CommandPalette)
    );
}

#[cfg(target_os = "macos")]
#[test]
fn choices_list_secure_input_on_macos() {
    assert_eq!(
        Usage::default().choices("secure", label),
        [Action::SecureInput]
    );
}

#[cfg(not(target_os = "macos"))]
#[test]
fn choices_leave_out_secure_input_on_linux() {
    assert_eq!(Usage::default().choices("secure", label), Vec::new());
}

#[cfg(not(target_os = "macos"))]
#[test]
fn choices_leave_out_secure_input_after_it_ran() {
    let mut usage = Usage::default();
    usage.record(Action::SecureInput);
    assert!(!usage.choices("", label).contains(&Action::SecureInput));
}

#[test]
fn choices_list_the_start_and_the_stop_of_the_host() {
    assert_eq!(
        Usage::default().choices("host", label),
        [Action::StartHost, Action::StopHost]
    );
}

#[test]
fn choices_keep_only_the_matching_actions() {
    assert_eq!(
        Usage::default().choices("zoom", label),
        [Action::ZoomIn, Action::ZoomOut, Action::ZoomReset]
    );
}
