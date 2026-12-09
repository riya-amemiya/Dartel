#![cfg(unix)]

use std::env;
use std::fs;
use std::io::{self, ErrorKind, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process;

use dartel_remote::identity::{Error, Load, load, show};
use dartel_remote::keys::{self, IDENTITY, Identity, PublicKey, Reason, SecretKey};
use dartel_remote::keys::{read_identity, write_identity};
use dartel_remote::transport;

const DAMAGED: &str = "not base64!\nCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQk=\n";

struct Refusing;

impl Write for Refusing {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(ErrorKind::BrokenPipe.into())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn scratch(name: &str) -> PathBuf {
    let path = env::temp_dir().join(format!("dartel-identity-{}-{name}", process::id()));
    if path.exists() {
        fs::remove_dir_all(&path).unwrap();
    }
    fs::create_dir_all(&path).unwrap();
    path
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

fn identity() -> Identity {
    Identity {
        secret: SecretKey([7; 32]),
        public: PublicKey([9; 32]),
    }
}

fn shown(directory: &Path) -> String {
    let mut output = Vec::new();
    show(directory, &mut output).unwrap();
    String::from_utf8(output).unwrap()
}

fn refused(directory: &Path) -> Error {
    show(directory, Vec::new()).unwrap_err()
}

fn secret(identity: &Identity) -> String {
    identity.text().lines().next().unwrap().to_owned()
}

fn damaged(name: &str) -> PathBuf {
    let directory = scratch(name);
    fs::write(directory.join(IDENTITY), DAMAGED).unwrap();
    directory
}

fn tmp_in_the_way(directory: &Path) {
    fs::create_dir(directory.join(format!("{IDENTITY}.{}.tmp", process::id()))).unwrap();
}

#[test]
fn load_returns_an_existing_identity() {
    let directory = scratch("load-existing");
    write_identity(&directory, &identity()).unwrap();
    assert_eq!(load(&directory).unwrap(), identity());
}

#[test]
fn load_writes_the_identity_it_generates() {
    let directory = scratch("load-generated");
    let made = load(&directory).unwrap();
    assert_eq!(read_identity(&directory).unwrap(), Some(made));
}

#[test]
fn load_refuses_a_damaged_file_with_its_line() {
    let directory = damaged("load-damaged");
    assert!(matches!(
        load(&directory),
        Err(Load::Read(keys::Error::Line {
            line: 1,
            reason: Reason::Base64
        }))
    ));
}

#[test]
fn load_refuses_an_identity_that_cannot_be_written() {
    let directory = scratch("load-unwritable");
    tmp_in_the_way(&directory);
    assert!(matches!(load(&directory), Err(Load::Write(_))));
}

#[test]
fn existing_identity_prints_its_public_key_on_one_line() {
    let directory = scratch("existing");
    write_identity(&directory, &identity()).unwrap();
    assert_eq!(
        shown(&directory),
        "CQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQk=\n"
    );
}

#[test]
fn printed_key_reads_back_as_a_public_key() {
    let directory = scratch("parse");
    write_identity(&directory, &identity()).unwrap();
    assert_eq!(shown(&directory).trim_end().parse(), Ok(PublicKey([9; 32])));
}

#[test]
fn existing_identity_is_left_as_it_was() {
    let directory = scratch("kept");
    write_identity(&directory, &identity()).unwrap();
    shown(&directory);
    assert_eq!(read_identity(&directory).unwrap(), Some(identity()));
}

#[test]
fn missing_identity_is_generated_and_written() {
    let directory = scratch("generated");
    shown(&directory);
    assert!(read_identity(&directory).unwrap().is_some());
}

#[test]
fn generated_identity_prints_the_public_key_it_wrote() {
    let directory = scratch("generated-key");
    assert_eq!(
        shown(&directory),
        format!("{}\n", read_identity(&directory).unwrap().unwrap().public)
    );
}

#[test]
fn second_run_prints_the_same_key() {
    let directory = scratch("second");
    assert_eq!(shown(&directory), shown(&directory));
}

#[test]
fn generated_identity_file_is_readable_only_by_its_owner() {
    let directory = scratch("mode");
    shown(&directory);
    assert_eq!(mode(&directory.join(IDENTITY)), 0o600);
}

#[test]
fn missing_directory_is_created_for_its_owner_only() {
    let directory = scratch("directory").join("state/dartel");
    shown(&directory);
    assert_eq!(mode(&directory), 0o700);
}

#[test]
fn output_of_an_existing_identity_holds_no_secret_key() {
    let directory = scratch("secret");
    write_identity(&directory, &identity()).unwrap();
    assert!(!shown(&directory).contains(&secret(&identity())));
}

#[test]
fn output_of_a_generated_identity_holds_no_secret_key() {
    let directory = scratch("generated-secret");
    assert!(!shown(&directory).contains(&secret(&read_identity(&directory).unwrap().unwrap())));
}

#[test]
fn damaged_identity_file_is_refused_with_its_path_and_line() {
    let directory = damaged("damaged");
    match refused(&directory) {
        Error::Read(
            path,
            keys::Error::Line {
                line: 1,
                reason: Reason::Base64,
            },
        ) => assert_eq!(path, directory.join(IDENTITY)),
        error => panic!("{error}"),
    }
}

#[test]
fn damaged_identity_file_is_left_as_it_was() {
    let directory = damaged("damaged-kept");
    refused(&directory);
    assert_eq!(
        fs::read_to_string(directory.join(IDENTITY)).unwrap(),
        DAMAGED
    );
}

#[test]
fn damaged_identity_file_prints_nothing() {
    let directory = damaged("damaged-output");
    let mut output = Vec::new();
    show(&directory, &mut output).unwrap_err();
    assert_eq!(output, b"");
}

#[test]
fn directory_under_a_file_is_refused() {
    let directory = scratch("under-file");
    fs::write(directory.join("file"), "").unwrap();
    match refused(&directory.join("file/dartel")) {
        Error::Read(_, keys::Error::Io(error)) => {
            assert_eq!(error.kind(), ErrorKind::NotADirectory);
        }
        error => panic!("{error}"),
    }
}

#[test]
fn identity_that_cannot_be_written_is_refused_with_its_path() {
    let directory = scratch("unwritable");
    tmp_in_the_way(&directory);
    match refused(&directory) {
        Error::Write(path, _) => assert_eq!(path, directory.join(IDENTITY)),
        error => panic!("{error}"),
    }
}

#[test]
fn identity_that_cannot_be_written_leaves_no_identity_file() {
    let directory = scratch("unwritable-file");
    tmp_in_the_way(&directory);
    refused(&directory);
    assert!(!directory.join(IDENTITY).exists());
}

#[test]
fn output_that_cannot_be_written_is_refused() {
    let directory = scratch("output");
    write_identity(&directory, &identity()).unwrap();
    match show(&directory, Refusing).unwrap_err() {
        Error::Output(error) => assert_eq!(error.kind(), ErrorKind::BrokenPipe),
        error => panic!("{error}"),
    }
}

#[test]
fn read_error_names_the_file_and_the_line() {
    let directory = damaged("damaged-message");
    assert_eq!(
        refused(&directory).to_string(),
        format!(
            "{}: line 1: the key is not base64",
            directory.join(IDENTITY).display()
        )
    );
}

#[test]
fn generate_error_says_the_identity_could_not_be_generated() {
    assert_eq!(
        Error::Generate(transport::Error::Broken).to_string(),
        "the identity could not be generated: the channel failed before and cannot be used"
    );
}

#[test]
fn write_error_names_the_file() {
    assert_eq!(
        Error::Write(
            PathBuf::from("/state/identity.key"),
            io::Error::other("disk full")
        )
        .to_string(),
        "/state/identity.key could not be written: disk full"
    );
}

#[test]
fn output_error_is_the_error_of_the_writer() {
    assert_eq!(
        Error::Output(io::Error::other("closed")).to_string(),
        "closed"
    );
}
