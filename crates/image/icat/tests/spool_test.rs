#![cfg(unix)]

use std::env;
use std::ffi::OsStr;
use std::fs;
use std::io::{self, ErrorKind, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process;

use dartel_icat::{Error, SMALLEST, Spool, WORTHWHILE, Window, render, shares_files};
use hc_internal::base64;

const QUESTION: &str = "a=q,q=2,f=24,s=1,v=1,t=t";

struct Opened {
    path: PathBuf,
    mode: u32,
    data: Vec<u8>,
}

struct Terminal {
    opens: bool,
    written: Vec<u8>,
    opened: Vec<Opened>,
}

impl Terminal {
    fn new(opens: bool) -> Terminal {
        Terminal {
            opens,
            written: Vec::new(),
            opened: Vec::new(),
        }
    }

    fn controls(&self) -> Vec<String> {
        commands(&self.written)
            .into_iter()
            .map(|(control, _)| control)
            .collect()
    }
}

impl Write for Terminal {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.written.extend_from_slice(bytes);
        for (control, payload) in commands(bytes) {
            if self.opens && control.ends_with("t=t") {
                let path = PathBuf::from(OsStr::from_bytes(&base64::decode(&payload).unwrap()));
                self.opened.push(Opened {
                    mode: fs::metadata(&path)?.permissions().mode() & 0o777,
                    data: fs::read(&path)?,
                    path: path.clone(),
                });
                fs::remove_file(path)?;
            }
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

struct Closed;

impl Write for Closed {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(ErrorKind::BrokenPipe.into())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn commands(output: &[u8]) -> Vec<(String, Vec<u8>)> {
    String::from_utf8_lossy(output)
        .split("\x1b_G")
        .skip(1)
        .map(|command| {
            let command = &command[..command.find("\x1b\\").unwrap()];
            let (control, data) = command.split_once(';').unwrap_or((command, ""));
            (control.to_owned(), data.as_bytes().to_vec())
        })
        .collect()
}

fn scratch(name: &str) -> PathBuf {
    let directory = env::temp_dir().join(format!("dartel-spool-test-{}-{name}", process::id()));
    fs::create_dir_all(&directory).unwrap();
    directory
}

fn left(directory: &Path) -> usize {
    fs::read_dir(directory).unwrap().count()
}

fn png(width: u32, length: usize) -> Vec<u8> {
    let mut file = [
        &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A][..],
        &13_u32.to_be_bytes(),
        b"IHDR",
        &width.to_be_bytes(),
        &1_u32.to_be_bytes(),
        &[8, 0, 0, 0, 0],
        &[0; 4],
    ]
    .concat();
    file.resize(length, 0);
    file
}

fn pack(codes: &[u16]) -> Vec<u8> {
    let (mut next, mut size, mut first) = (6_u16, 3_u32, true);
    let (mut bytes, mut hold, mut count) = (Vec::new(), 0_u32, 0_u32);
    for &code in codes {
        hold |= u32::from(code) << count;
        count += size;
        while count >= 8 {
            bytes.push(hold as u8);
            hold >>= 8;
            count -= 8;
        }
        if !(4..=5).contains(&code) {
            if !first && next < 4096 {
                next += 1;
                if next == 1 << size && size < 12 {
                    size += 1;
                }
            }
            first = false;
        }
    }
    if count > 0 {
        bytes.push(hold as u8);
    }
    bytes
}

fn gif(width: u16, height: u16, frames: &[u16]) -> Vec<u8> {
    let sides = [width.to_le_bytes(), height.to_le_bytes()].concat();
    let pixels = usize::from(width) * usize::from(height);
    let pictures = frames.iter().flat_map(|&index| {
        let data = pack(&[&[4][..], &vec![index; pixels], &[5]].concat());
        [&[0x2C, 0, 0, 0, 0][..], &sides, &[0, 2]]
            .concat()
            .into_iter()
            .chain(
                data.chunks(255)
                    .flat_map(|chunk| [&[chunk.len() as u8][..], chunk].concat())
                    .collect::<Vec<u8>>(),
            )
            .chain([0])
            .collect::<Vec<u8>>()
    });
    [
        &b"GIF89a"[..],
        &sides,
        &[0x81, 0, 0, 0, 0, 0, 7, 7, 7, 255, 0, 0, 0, 0, 255],
    ]
    .concat()
    .into_iter()
    .chain(pictures)
    .chain([0x3B])
    .collect()
}

fn shown(name: &str, opens: bool, files: &[&[u8]], window: Option<Window>) -> (Terminal, usize) {
    let directory = scratch(name);
    let mut terminal = Terminal::new(opens);
    let mut spool = Spool::new(directory.clone(), &mut terminal);
    for file in files {
        spool.show(file, window).unwrap();
    }
    drop(spool);
    (terminal, left(&directory))
}

#[test]
fn large_png_is_passed_as_a_file_after_a_question() {
    let (terminal, _) = shown("large-png", true, &[&png(5, WORTHWHILE)], None);
    assert_eq!(terminal.controls(), [QUESTION, "a=T,q=2,f=100,t=t"]);
}

#[test]
fn file_holds_the_png_as_it_is() {
    let data = png(5, WORTHWHILE);
    let (terminal, _) = shown("png-data", true, &[&data], None);
    assert!(terminal.opened[1].data == data);
}

#[test]
fn file_name_lets_the_terminal_delete_the_file() {
    let (terminal, _) = shown("name", true, &[&png(5, WORTHWHILE)], None);
    assert!(terminal.opened.iter().all(|opened| {
        opened
            .path
            .to_str()
            .unwrap()
            .contains("tty-graphics-protocol")
    }));
}

#[test]
fn file_is_readable_by_its_owner_alone() {
    let (terminal, _) = shown("mode", true, &[&png(5, WORTHWHILE)], None);
    assert_eq!(terminal.opened[1].mode, 0o600);
}

#[test]
fn image_passed_as_a_file_starts_at_the_first_column_and_ends_with_a_newline() {
    let (terminal, _) = shown("lines", true, &[&png(5, WORTHWHILE)], None);
    let text = String::from_utf8(terminal.written).unwrap();
    assert!(text.contains("\x1b\\\r\x1b_Ga=T") && text.ends_with("\x1b\\\n"));
}

#[test]
fn png_wider_than_the_window_is_fitted_to_its_columns_from_a_file() {
    let (terminal, _) = shown(
        "columns",
        true,
        &[&png(81, WORTHWHILE)],
        Window::new(10, 80),
    );
    assert_eq!(terminal.controls()[1], "a=T,q=2,f=100,c=10,t=t");
}

#[test]
fn decoded_pixels_are_passed_as_a_file() {
    let (terminal, _) = shown("pixels", true, &[&gif(512, 256, &[1])], None);
    assert!(
        terminal.controls()[1] == "a=T,q=2,f=32,s=512,v=256,t=t"
            && terminal.opened[1].data == [7, 7, 7, 255].repeat(512 * 256)
    );
}

#[test]
fn png_below_the_worthwhile_size_is_sent_without_a_question() {
    let data = png(5, WORTHWHILE - 1);
    let (terminal, _) = shown("small", true, &[&data], None);
    assert!(terminal.written == render(&data, None).unwrap());
}

#[test]
fn terminal_is_asked_once_for_several_files() {
    let data = png(5, WORTHWHILE);
    let (terminal, _) = shown("once", true, &[&data, &data], None);
    assert_eq!(
        terminal.controls(),
        [QUESTION, "a=T,q=2,f=100,t=t", "a=T,q=2,f=100,t=t"]
    );
}

#[test]
fn terminal_that_opens_no_file_gets_the_data_in_the_escape_code() {
    let data = png(5, WORTHWHILE);
    let (terminal, _) = shown("closed", false, &[&data], None);
    assert!(
        terminal.controls()[0] == QUESTION
            && terminal.written.ends_with(&render(&data, None).unwrap())
    );
}

#[test]
fn terminal_that_opens_no_file_leaves_none_behind() {
    let (_, left) = shown("closed-left", false, &[&png(5, WORTHWHILE)], None);
    assert_eq!(left, 0);
}

#[test]
fn directory_that_is_missing_sends_the_data_without_a_question() {
    let data = png(5, WORTHWHILE);
    let mut terminal = Terminal::new(true);
    Spool::new(PathBuf::from("/nonexistent/dartel"), &mut terminal)
        .show(&data, None)
        .unwrap();
    assert!(terminal.written == render(&data, None).unwrap());
}

#[test]
fn name_that_is_in_use_sends_the_data_in_the_escape_code() {
    let directory = scratch("used");
    fs::write(
        directory.join(format!("dartel-tty-graphics-protocol-{}-1", process::id())),
        "another file",
    )
    .unwrap();
    let data = png(5, WORTHWHILE);
    let mut terminal = Terminal::new(true);
    Spool::new(directory, &mut terminal)
        .show(&data, None)
        .unwrap();
    assert!(terminal.written.ends_with(&render(&data, None).unwrap()));
}

#[test]
fn animation_passes_each_frame_as_a_file() {
    let (terminal, _) = shown(
        "film",
        true,
        &[&gif(128, 64, &[1, 2, 1, 2, 1, 2, 1, 2])],
        None,
    );
    let frame = "a=f,q=2,f=32,s=128,v=64,I=1,X=1,z=100,t=t";
    assert_eq!(
        terminal.controls(),
        [
            &[
                QUESTION,
                "a=T,q=2,f=32,s=128,v=64,I=1,t=t",
                "a=a,q=2,I=1,r=1,z=100"
            ][..],
            &[frame; 7],
            &["a=a,q=2,I=1,s=3,v=2"]
        ]
        .concat()
    );
}

#[test]
fn animation_with_frames_below_the_smallest_size_is_sent_without_a_question() {
    let data = gif(64, 63, &[1; 17]);
    const { assert!(64 * 63 * 4 < SMALLEST && 64 * 63 * 4 * 17 >= WORTHWHILE) };
    let (terminal, _) = shown("small-frames", true, &[&data], None);
    assert!(terminal.written == render(&data, None).unwrap());
}

#[test]
fn damaged_image_leaves_no_file_behind() {
    let directory = scratch("damaged");
    let data = gif(512, 256, &[]);
    let mut terminal = Terminal::new(false);
    let result = Spool::new(directory.clone(), &mut terminal).show(&data, None);
    assert_eq!((result, left(&directory)), (Err(Error::Damaged), 0));
}

#[test]
fn terminal_that_is_gone_ends_with_an_error() {
    assert_eq!(
        Spool::new(scratch("gone"), Closed).show(&png(5, 100), None),
        Err(Error::Output(ErrorKind::BrokenPipe))
    );
}

#[test]
fn terminal_that_is_gone_leaves_no_file_behind() {
    let directory = scratch("gone-left");
    let result = Spool::new(directory.clone(), Closed).show(&png(5, WORTHWHILE), None);
    assert_eq!((result.is_err(), left(&directory)), (true, 0));
}

#[test]
fn error_names_a_terminal_that_is_gone() {
    assert_eq!(
        Error::Output(ErrorKind::BrokenPipe).to_string(),
        "the image cannot be written: broken pipe"
    );
}

#[test]
fn shell_of_a_tab_shares_its_files_with_the_terminal() {
    assert!(shares_files(
        Some(OsStr::new("0")),
        Some(OsStr::new("/usr/bin/dartel")),
        None
    ));
}

#[test]
fn shell_outside_a_tab_shares_no_files() {
    assert!(!shares_files(
        None,
        Some(OsStr::new("/usr/bin/dartel")),
        None
    ));
}

#[test]
fn shell_of_a_remote_host_shares_no_files() {
    assert!(!shares_files(Some(OsStr::new("0")), None, None));
}

#[test]
fn recorded_shell_shares_no_files() {
    assert!(!shares_files(
        Some(OsStr::new("0")),
        Some(OsStr::new("/usr/bin/dartel")),
        Some(OsStr::new("1"))
    ));
}
