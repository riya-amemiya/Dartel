#![cfg(unix)]

use std::env;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use dartel_remote::keys::{
    AUTHORIZED, Authorized, Error, Guest, Host, IDENTITY, Identity, KNOWN, Known, Lookup,
    PublicKey, Reason, SecretKey, authorize, read_authorized, read_identity, read_known, remember,
    write_identity,
};

const FIRST: PublicKey = PublicKey([1; 32]);
const SECOND: PublicKey = PublicKey([2; 32]);

fn scratch(name: &str) -> PathBuf {
    let path = env::temp_dir().join(format!("dartel-remote-{}-{name}", std::process::id()));
    if path.exists() {
        fs::remove_dir_all(&path).unwrap();
    }
    fs::create_dir_all(&path).unwrap();
    path
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

fn names(directory: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn identity() -> Identity {
    Identity {
        secret: SecretKey([7; 32]),
        public: PublicKey([9; 32]),
    }
}

fn line(error: Error) -> (usize, Reason) {
    match error {
        Error::Line { line, reason } => (line, reason),
        error => panic!("{error}"),
    }
}

#[test]
fn public_key_text_is_base64_of_its_bytes() {
    assert_eq!(
        FIRST.to_string(),
        "AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE="
    );
}

#[test]
fn public_key_reads_back_from_its_text() {
    assert_eq!(FIRST.to_string().parse(), Ok(FIRST));
}

#[test]
fn key_text_that_is_not_base64_is_refused() {
    assert_eq!("not base64!".parse::<PublicKey>(), Err(Reason::Base64));
}

#[test]
fn key_text_of_another_length_is_refused_with_the_length() {
    assert_eq!("AQID".parse::<PublicKey>(), Err(Reason::Length(3)));
    assert_eq!("AQID".parse::<SecretKey>(), Err(Reason::Length(3)));
}

#[test]
fn secret_key_debug_hides_its_bytes() {
    assert_eq!(format!("{:?}", SecretKey([7; 32])), "SecretKey(..)");
    assert!(!format!("{:?}", identity()).contains('7'));
}

#[test]
fn identity_text_is_the_secret_key_then_the_public_key() {
    assert_eq!(
        identity().text(),
        format!(
            "BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc=\n{}\n",
            PublicKey([9; 32])
        )
    );
}

#[test]
fn identity_reads_back_from_its_text() {
    assert_eq!(Identity::parse(&identity().text()).unwrap(), identity());
}

#[test]
fn two_generated_identities_differ() {
    let first = Identity::generate().unwrap();
    let second = Identity::generate().unwrap();
    assert_ne!(first.secret, second.secret);
    assert_ne!(first.public, second.public);
}

#[test]
fn generated_identity_reads_back_from_its_text() {
    let generated = Identity::generate().unwrap();
    assert_eq!(Identity::parse(&generated.text()).unwrap(), generated);
}

#[test]
fn generated_identity_debug_hides_the_secret_key() {
    let generated = Identity::generate().unwrap();
    assert_eq!(
        format!("{generated:?}"),
        format!(
            "Identity {{ secret: SecretKey(..), public: {:?} }}",
            generated.public
        )
    );
}

#[test]
fn identity_without_the_public_key_is_refused() {
    let text = identity().text();
    let secret = text.lines().next().unwrap();
    assert_eq!(
        line(Identity::parse(secret).unwrap_err()),
        (2, Reason::Missing)
    );
}

#[test]
fn identity_with_a_third_line_is_refused() {
    assert_eq!(
        line(Identity::parse(&format!("{}{FIRST}\n", identity().text())).unwrap_err()),
        (3, Reason::Extra)
    );
}

#[test]
fn identity_with_a_damaged_key_names_its_line() {
    assert_eq!(
        line(Identity::parse(&format!("{FIRST}\nAQID\n")).unwrap_err()),
        (2, Reason::Length(3))
    );
}

#[test]
fn missing_identity_reads_as_none() {
    assert!(
        read_identity(&scratch("identity-missing").join("absent"))
            .unwrap()
            .is_none()
    );
}

#[test]
fn written_identity_reads_back() {
    let directory = scratch("identity-written");
    write_identity(&directory, &identity()).unwrap();
    assert_eq!(read_identity(&directory).unwrap(), Some(identity()));
}

#[test]
fn identity_file_is_readable_only_by_its_owner() {
    let directory = scratch("identity-mode");
    write_identity(&directory, &identity()).unwrap();
    assert_eq!(mode(&directory.join(IDENTITY)), 0o600);
}

#[test]
fn missing_directory_is_created_for_its_owner_only() {
    let directory = scratch("identity-directory").join("state/dartel");
    write_identity(&directory, &identity()).unwrap();
    assert_eq!(mode(&directory), 0o700);
    assert_eq!(mode(&directory.join(IDENTITY)), 0o600);
}

#[test]
fn identity_replaces_the_old_file_and_leaves_no_temporary_file() {
    let directory = scratch("identity-replace");
    write_identity(&directory, &identity()).unwrap();
    let other = Identity {
        secret: SecretKey([3; 32]),
        public: SECOND,
    };
    write_identity(&directory, &other).unwrap();
    assert_eq!(read_identity(&directory).unwrap(), Some(other));
    assert_eq!(names(&directory), [IDENTITY]);
}

#[test]
fn authorized_keys_skip_comments_and_blank_lines() {
    let text = format!("# guests\n\n   \n{FIRST}\n  # laptop\n{SECOND} work laptop\n");
    assert_eq!(
        Authorized::parse(&text).unwrap(),
        Authorized {
            guests: vec![
                Guest {
                    key: FIRST,
                    comment: String::new(),
                },
                Guest {
                    key: SECOND,
                    comment: "work laptop".to_owned(),
                },
            ],
        }
    );
}

#[test]
fn authorized_key_that_is_not_base64_names_its_line() {
    assert_eq!(
        line(Authorized::parse(&format!("{FIRST}\n# note\nnot-base64! phone\n")).unwrap_err()),
        (3, Reason::Base64)
    );
}

#[test]
fn authorized_key_of_another_length_names_its_line() {
    assert_eq!(
        line(Authorized::parse("\nAQID phone\n").unwrap_err()),
        (2, Reason::Length(3))
    );
}

#[test]
fn authorized_keys_contain_only_their_keys() {
    let authorized = Authorized::parse(&format!("{FIRST} phone\n")).unwrap();
    assert!(authorized.contains(&FIRST));
    assert!(!authorized.contains(&SECOND));
}

#[test]
fn missing_authorized_keys_hold_no_key() {
    assert_eq!(
        read_authorized(&scratch("authorized-missing")).unwrap(),
        Authorized::default()
    );
}

#[test]
fn authorized_key_is_appended_with_its_comment() {
    let directory = scratch("authorized-append");
    authorize(&directory, &FIRST, "phone").unwrap();
    authorize(&directory, &SECOND, "").unwrap();
    assert_eq!(
        fs::read_to_string(directory.join(AUTHORIZED)).unwrap(),
        format!("{FIRST} phone\n{SECOND}\n")
    );
    assert!(read_authorized(&directory).unwrap().contains(&SECOND));
}

#[test]
fn authorized_comment_has_its_control_characters_replaced() {
    let directory = scratch("authorized-control");
    authorize(&directory, &FIRST, "  work\nlaptop\t").unwrap();
    assert_eq!(
        read_authorized(&directory).unwrap().guests[0].comment,
        "work laptop"
    );
}

#[test]
fn authorized_keys_keep_their_lines_and_gain_a_final_newline() {
    let directory = scratch("authorized-keep");
    fs::write(
        directory.join(AUTHORIZED),
        format!("# guests\n{FIRST} phone"),
    )
    .unwrap();
    authorize(&directory, &SECOND, "laptop").unwrap();
    assert_eq!(
        fs::read_to_string(directory.join(AUTHORIZED)).unwrap(),
        format!("# guests\n{FIRST} phone\n{SECOND} laptop\n")
    );
}

#[test]
fn authorized_keys_file_is_readable_only_by_its_owner() {
    let directory = scratch("authorized-mode").join("state");
    authorize(&directory, &FIRST, "phone").unwrap();
    assert_eq!(mode(&directory), 0o700);
    assert_eq!(mode(&directory.join(AUTHORIZED)), 0o600);
}

#[test]
fn duplicate_authorized_key_is_refused_and_the_file_stays_as_it_was() {
    let directory = scratch("authorized-duplicate");
    authorize(&directory, &FIRST, "phone").unwrap();
    let before = fs::read_to_string(directory.join(AUTHORIZED)).unwrap();
    assert!(matches!(
        authorize(&directory, &FIRST, "again"),
        Err(Error::Duplicate(key)) if key == FIRST
    ));
    assert_eq!(
        fs::read_to_string(directory.join(AUTHORIZED)).unwrap(),
        before
    );
    assert_eq!(names(&directory), [AUTHORIZED]);
}

#[test]
fn damaged_authorized_keys_refuse_a_new_key() {
    let directory = scratch("authorized-damaged");
    fs::write(directory.join(AUTHORIZED), "AQID\n").unwrap();
    assert_eq!(
        line(authorize(&directory, &FIRST, "").unwrap_err()),
        (1, Reason::Length(3))
    );
    assert_eq!(
        fs::read_to_string(directory.join(AUTHORIZED)).unwrap(),
        "AQID\n"
    );
}

#[test]
fn known_hosts_pair_each_host_with_its_key() {
    let text = format!("# hosts\n\nexample.com:7022 {FIRST}\n[::1]:7022 {SECOND}\n");
    assert_eq!(
        Known::parse(&text).unwrap(),
        Known {
            hosts: vec![
                Host {
                    name: "example.com:7022".to_owned(),
                    key: FIRST,
                },
                Host {
                    name: "[::1]:7022".to_owned(),
                    key: SECOND,
                },
            ],
        }
    );
}

#[test]
fn known_host_without_a_key_names_its_line() {
    assert_eq!(
        line(Known::parse("example.com:7022\n").unwrap_err()),
        (1, Reason::Missing)
    );
}

#[test]
fn known_host_with_text_after_the_key_names_its_line() {
    assert_eq!(
        line(Known::parse(&format!("\nexample.com {FIRST} extra\n")).unwrap_err()),
        (2, Reason::Extra)
    );
}

#[test]
fn known_host_with_a_damaged_key_names_its_line() {
    assert_eq!(
        line(Known::parse("example.com not-base64!\n").unwrap_err()),
        (1, Reason::Base64)
    );
}

#[test]
fn host_that_is_not_in_the_file_is_unknown() {
    let known = Known::parse(&format!("example.com:7022 {FIRST}\n")).unwrap();
    assert_eq!(known.lookup("example.com", &FIRST), Lookup::Unknown);
}

#[test]
fn host_with_the_same_key_is_the_same() {
    let known = Known::parse(&format!("example.com:7022 {FIRST}\n")).unwrap();
    assert_eq!(known.lookup("example.com:7022", &FIRST), Lookup::Same);
}

#[test]
fn host_with_another_key_is_changed_and_names_the_known_key() {
    let known = Known::parse(&format!("example.com:7022 {FIRST}\n")).unwrap();
    assert_eq!(
        known.lookup("example.com:7022", &SECOND),
        Lookup::Changed(FIRST)
    );
}

#[test]
fn missing_known_hosts_hold_no_host() {
    assert_eq!(
        read_known(&scratch("known-missing")).unwrap(),
        Known::default()
    );
}

#[test]
fn remembered_host_is_appended_with_its_key() {
    let directory = scratch("known-append").join("state");
    remember(&directory, "example.com:7022", &FIRST).unwrap();
    remember(&directory, "10.0.0.2:7022", &SECOND).unwrap();
    assert_eq!(
        fs::read_to_string(directory.join(KNOWN)).unwrap(),
        format!("example.com:7022 {FIRST}\n10.0.0.2:7022 {SECOND}\n")
    );
    assert_eq!(
        read_known(&directory)
            .unwrap()
            .lookup("10.0.0.2:7022", &SECOND),
        Lookup::Same
    );
    assert_eq!(mode(&directory), 0o700);
    assert_eq!(mode(&directory.join(KNOWN)), 0o600);
}

#[test]
fn known_host_is_not_remembered_twice() {
    let directory = scratch("known-twice");
    remember(&directory, "example.com:7022", &FIRST).unwrap();
    let before = fs::read_to_string(directory.join(KNOWN)).unwrap();
    assert!(matches!(
        remember(&directory, "example.com:7022", &SECOND),
        Err(Error::Remembered(host)) if host == "example.com:7022"
    ));
    assert_eq!(fs::read_to_string(directory.join(KNOWN)).unwrap(), before);
    assert_eq!(names(&directory), [KNOWN]);
}

#[test]
fn host_that_cannot_be_one_field_is_refused() {
    let directory = scratch("known-host");
    for host in ["", "example.com 7022", "example.com\n", "#example.com"] {
        assert!(matches!(
            remember(&directory, host, &FIRST),
            Err(Error::Host(refused)) if refused == host
        ));
    }
    assert_eq!(names(&directory), Vec::<String>::new());
}
