#![cfg(unix)]

use std::io::{self, ErrorKind, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::thread;
use std::time::Duration;

use dartel_remote::frame::{self, Frame};
use dartel_remote::keys::{Identity, PublicKey};
use dartel_remote::transport::{
    Channel, Error, MESSAGE, PATTERN, PLAIN, PROLOGUE, accept, accept_within, connect,
    connect_within,
};
use snow::{Builder, HandshakeState, TransportState};

const SHORT: Duration = Duration::from_millis(200);
const HANDSHAKE_TO_GUEST: usize = 2 + 96 + 2 + 17;

type Outcome = Result<(Channel, PublicKey), Error>;

fn generated() -> Identity {
    Identity::generate().unwrap()
}

fn listener() -> (TcpListener, SocketAddr) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    (listener, address)
}

fn pair() -> (
    Identity,
    Identity,
    (Channel, PublicKey),
    (Channel, PublicKey),
) {
    let (listener, address) = listener();
    let host = generated();
    let guest = generated();
    let server = {
        let host = host.clone();
        thread::spawn(move || accept(listener.accept().unwrap().0, &host, |_| true))
    };
    let connected = connect(TcpStream::connect(address).unwrap(), &guest).unwrap();
    (guest, host, connected, server.join().unwrap().unwrap())
}

fn channels() -> (Channel, Channel) {
    let (_, _, (guest, _), (host, _)) = pair();
    (guest, host)
}

fn failure(error: &io::Error) -> &Error {
    error
        .get_ref()
        .and_then(|inner| inner.downcast_ref::<Error>())
        .unwrap()
}

fn noise(initiator: bool, prologue: &[u8]) -> HandshakeState {
    let secret = Builder::new(PATTERN.parse().unwrap())
        .generate_keypair()
        .unwrap()
        .private;
    let builder = Builder::new(PATTERN.parse().unwrap())
        .prologue(prologue)
        .unwrap()
        .local_private_key(&secret)
        .unwrap();
    if initiator {
        builder.build_initiator().unwrap()
    } else {
        builder.build_responder().unwrap()
    }
}

fn put(stream: &mut TcpStream, message: &[u8]) {
    stream
        .write_all(&[&(message.len() as u16).to_le_bytes()[..], message].concat())
        .unwrap();
}

fn take(stream: &mut TcpStream) -> Vec<u8> {
    let mut length = [0; 2];
    stream.read_exact(&mut length).unwrap();
    let mut message = vec![0; usize::from(u16::from_le_bytes(length))];
    stream.read_exact(&mut message).unwrap();
    message
}

fn write_step(noise: &mut HandshakeState, stream: &mut TcpStream) {
    let mut message = vec![0; MESSAGE];
    let length = noise.write_message(&[], &mut message).unwrap();
    put(stream, &message[..length]);
}

fn read_step(noise: &mut HandshakeState, stream: &mut TcpStream) {
    noise.read_message(&take(stream), &mut []).unwrap();
}

fn drain(mut stream: TcpStream) {
    let _ = stream.read_to_end(&mut Vec::new());
}

fn respond(stream: &mut TcpStream) -> TransportState {
    let mut noise = noise(false, PROLOGUE);
    read_step(&mut noise, stream);
    write_step(&mut noise, stream);
    read_step(&mut noise, stream);
    noise.into_transport_mode().unwrap()
}

fn send_verdict(stream: &mut TcpStream, state: &mut TransportState, verdict: u8) {
    let mut message = [0; 17];
    let length = state.write_message(&[verdict], &mut message).unwrap();
    put(stream, &message[..length]);
}

fn guest_against(peer: impl FnOnce(TcpStream) + Send + 'static) -> Outcome {
    let (listener, address) = listener();
    let host = thread::spawn(move || peer(listener.accept().unwrap().0));
    let outcome = connect_within(TcpStream::connect(address).unwrap(), &generated(), SHORT);
    host.join().unwrap();
    outcome
}

fn host_against(peer: impl FnOnce(TcpStream) + Send + 'static) -> Outcome {
    let (listener, address) = listener();
    let guest = thread::spawn(move || peer(TcpStream::connect(address).unwrap()));
    let outcome = accept_within(listener.accept().unwrap().0, &generated(), |_| true, SHORT);
    guest.join().unwrap();
    outcome
}

fn relay(host: SocketAddr, flip: usize, cut: usize) -> SocketAddr {
    let (listener, address) = listener();
    thread::spawn(move || {
        let (mut guest, _) = listener.accept().unwrap();
        let mut upstream = TcpStream::connect(host).unwrap();
        let mut from_guest = guest.try_clone().unwrap();
        let mut to_host = upstream.try_clone().unwrap();
        thread::spawn(move || {
            let _ = io::copy(&mut from_guest, &mut to_host);
            let _ = to_host.shutdown(Shutdown::Write);
        });
        let mut offset = 0;
        let mut chunk = [0; 4096];
        while offset < cut {
            let count = match upstream.read(&mut chunk[..(cut - offset).min(4096)]) {
                Ok(0) | Err(_) => break,
                Ok(count) => count,
            };
            if (offset..offset + count).contains(&flip) {
                chunk[flip - offset] ^= 1;
            }
            if guest.write_all(&chunk[..count]).is_err() {
                break;
            }
            offset += count;
        }
        let _ = guest.shutdown(Shutdown::Write);
    });
    address
}

fn relayed(flip: usize, cut: usize) -> (Channel, Channel) {
    let (listener, address) = listener();
    let host = generated();
    let server = thread::spawn(move || accept(listener.accept().unwrap().0, &host, |_| true));
    let (guest, _) = connect(
        TcpStream::connect(relay(address, flip, cut)).unwrap(),
        &generated(),
    )
    .unwrap();
    (guest, server.join().unwrap().unwrap().0)
}

#[test]
fn bytes_cross_the_channel_in_both_directions() {
    let (guest, host) = channels();
    let (mut guest_reader, mut guest_writer) = guest.split();
    let (mut host_reader, mut host_writer) = host.split();
    guest_writer.write_all(b"ping").unwrap();
    guest_writer.flush().unwrap();
    let mut bytes = [0; 4];
    host_reader.read_exact(&mut bytes).unwrap();
    assert_eq!(&bytes, b"ping");
    host_writer.write_all(b"pong").unwrap();
    host_writer.flush().unwrap();
    guest_reader.read_exact(&mut bytes).unwrap();
    assert_eq!(&bytes, b"pong");
}

#[test]
fn handshake_of_generated_identities_returns_the_public_key_of_each_peer() {
    let (guest, host, (_, host_key), (_, guest_key)) = pair();
    assert_eq!(host_key, host.public);
    assert_eq!(guest_key, guest.public);
}

#[test]
fn allowed_is_asked_with_the_key_of_the_guest() {
    let (listener, address) = listener();
    let guest = generated();
    let expected = guest.public;
    let server = thread::spawn(move || {
        accept(listener.accept().unwrap().0, &generated(), |key| {
            *key == expected
        })
    });
    assert!(connect(TcpStream::connect(address).unwrap(), &guest).is_ok());
    assert!(server.join().unwrap().is_ok());
}

#[test]
fn payload_longer_than_one_message_arrives_whole() {
    let (guest, host) = channels();
    let payload: Vec<u8> = (0..3 * PLAIN + 5)
        .map(|index| (index % 251) as u8)
        .collect();
    let sent = payload.clone();
    let writer = thread::spawn(move || {
        let (_reader, mut writer) = host.split();
        writer.write_all(&sent).unwrap();
        writer.flush().unwrap();
    });
    let (mut reader, _writer) = guest.split();
    let mut received = vec![0; payload.len()];
    reader.read_exact(&mut received).unwrap();
    writer.join().unwrap();
    assert_eq!(received, payload);
}

#[test]
fn partial_read_leaves_the_rest_for_the_next_read() {
    let (guest, host) = channels();
    let (_host_reader, mut host_writer) = host.split();
    host_writer.write_all(b"abcdef").unwrap();
    host_writer.flush().unwrap();
    let (mut reader, _writer) = guest.split();
    let mut first = [0; 2];
    assert_eq!(reader.read(&mut first).unwrap(), 2);
    assert_eq!(&first, b"ab");
    let mut rest = [0; 10];
    assert_eq!(reader.read(&mut rest).unwrap(), 4);
    assert_eq!(&rest[..4], b"cdef");
}

#[test]
fn frames_cross_the_channel_in_both_directions() {
    let (guest, host) = channels();
    let (mut guest_reader, mut guest_writer) = guest.split();
    let (mut host_reader, mut host_writer) = host.split();
    frame::write(&mut guest_writer, &Frame::Input(b"ls\r".to_vec())).unwrap();
    assert_eq!(
        frame::read(&mut host_reader).unwrap(),
        Frame::Input(b"ls\r".to_vec())
    );
    let output = Frame::Output(vec![b'x'; 2 * PLAIN]);
    let sent = output.clone();
    let writer = thread::spawn(move || frame::write(&mut host_writer, &sent).unwrap());
    assert_eq!(frame::read(&mut guest_reader).unwrap(), output);
    writer.join().unwrap();
}

#[test]
fn refused_guest_gets_the_refusal_and_the_host_gets_its_key() {
    let (listener, address) = listener();
    let guest = generated();
    let server =
        thread::spawn(move || accept(listener.accept().unwrap().0, &generated(), |_| false));
    assert!(matches!(
        connect(TcpStream::connect(address).unwrap(), &guest),
        Err(Error::Refused)
    ));
    assert!(matches!(
        server.join().unwrap(),
        Err(Error::Unauthorized(key)) if key == guest.public
    ));
}

#[test]
fn host_with_another_prologue_fails_the_handshake() {
    assert!(matches!(
        guest_against(|mut stream| {
            let mut noise = noise(false, b"dartel-remote 2");
            read_step(&mut noise, &mut stream);
            write_step(&mut noise, &mut stream);
            drain(stream);
        }),
        Err(Error::Unverified)
    ));
}

#[test]
fn flipped_bit_in_a_transport_message_is_a_decryption_error_and_breaks_the_channel() {
    let (guest, host) = relayed(HANDSHAKE_TO_GUEST + 2, usize::MAX);
    let (_host_reader, mut host_writer) = host.split();
    host_writer.write_all(b"secret").unwrap();
    host_writer.flush().unwrap();
    let (mut reader, mut writer) = guest.split();
    let mut bytes = [0; 6];
    let error = reader.read(&mut bytes).unwrap_err();
    assert!(matches!(failure(&error), Error::Decrypt));
    let error = reader.read(&mut bytes).unwrap_err();
    assert!(matches!(failure(&error), Error::Broken));
    let error = writer.write(b"more").unwrap_err();
    assert!(matches!(failure(&error), Error::Broken));
}

#[test]
fn host_that_closes_before_its_first_message_closes_the_handshake() {
    assert!(matches!(guest_against(drop), Err(Error::Closed)));
}

#[test]
fn host_that_closes_before_the_verdict_closes_the_handshake() {
    assert!(matches!(
        guest_against(|mut stream| {
            respond(&mut stream);
        }),
        Err(Error::Closed)
    ));
}

#[test]
fn guest_that_closes_before_its_first_message_closes_the_handshake() {
    assert!(matches!(host_against(drop), Err(Error::Closed)));
}

#[test]
fn guest_that_closes_before_its_last_message_closes_the_handshake() {
    assert!(matches!(
        host_against(|mut stream| {
            let mut noise = noise(true, PROLOGUE);
            write_step(&mut noise, &mut stream);
            read_step(&mut noise, &mut stream);
        }),
        Err(Error::Closed)
    ));
}

#[test]
fn guest_reaches_the_deadline_when_the_host_stalls() {
    assert!(matches!(guest_against(drain), Err(Error::Timeout)));
}

#[test]
fn host_reaches_the_deadline_when_the_guest_stalls() {
    assert!(matches!(host_against(drain), Err(Error::Timeout)));
}

#[test]
fn guest_refuses_a_second_handshake_message_longer_than_its_step_before_reading_it() {
    assert!(matches!(
        guest_against(|mut stream| {
            take(&mut stream);
            stream.write_all(&u16::MAX.to_le_bytes()).unwrap();
            drain(stream);
        }),
        Err(Error::Oversized(65535))
    ));
}

#[test]
fn host_refuses_a_first_handshake_message_longer_than_its_step_before_reading_it() {
    assert!(matches!(
        host_against(|mut stream| {
            stream.write_all(&[33, 0]).unwrap();
            drain(stream);
        }),
        Err(Error::Oversized(33))
    ));
}

#[test]
fn handshake_message_shorter_than_its_step_is_malformed() {
    assert!(matches!(
        guest_against(|mut stream| {
            take(&mut stream);
            put(&mut stream, &[0; 10]);
            drain(stream);
        }),
        Err(Error::Malformed)
    ));
}

#[test]
fn verdict_other_than_accepted_or_refused_is_malformed() {
    assert!(matches!(
        guest_against(|mut stream| {
            let mut state = respond(&mut stream);
            send_verdict(&mut stream, &mut state, 2);
            drain(stream);
        }),
        Err(Error::Malformed)
    ));
}

#[test]
fn verdict_that_does_not_decrypt_is_unverified() {
    assert!(matches!(
        guest_against(|mut stream| {
            let mut state = respond(&mut stream);
            state.write_message(&[1], &mut [0; 17]).unwrap();
            send_verdict(&mut stream, &mut state, 1);
            drain(stream);
        }),
        Err(Error::Unverified)
    ));
}

#[test]
fn end_of_stream_at_a_message_boundary_reads_as_zero() {
    let (guest, host) = channels();
    let (host_reader, mut host_writer) = host.split();
    host_writer.write_all(b"bye").unwrap();
    host_writer.flush().unwrap();
    drop(host_writer);
    drop(host_reader);
    let (mut reader, _writer) = guest.split();
    let mut bytes = [0; 8];
    assert_eq!(reader.read(&mut bytes).unwrap(), 3);
    assert_eq!(reader.read(&mut bytes).unwrap(), 0);
}

#[test]
fn end_of_stream_inside_a_message_is_truncated() {
    let (guest, host) = relayed(usize::MAX, HANDSHAKE_TO_GUEST + 5);
    let (_host_reader, mut host_writer) = host.split();
    host_writer.write_all(b"secret").unwrap();
    host_writer.flush().unwrap();
    let (mut reader, _writer) = guest.split();
    let error = reader.read(&mut [0; 6]).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidData);
    assert!(matches!(failure(&error), Error::Truncated));
}

#[test]
fn shutdown_of_the_write_side_ends_the_stream_of_the_peer_which_can_still_answer() {
    let (guest, host) = channels();
    let (mut guest_reader, mut guest_writer) = guest.split();
    let (mut host_reader, mut host_writer) = host.split();
    guest_writer.write_all(b"last").unwrap();
    guest_writer.shutdown().unwrap();
    let mut received = Vec::new();
    host_reader.read_to_end(&mut received).unwrap();
    assert_eq!(received, b"last");
    host_writer.write_all(b"ok").unwrap();
    host_writer.flush().unwrap();
    let mut answer = [0; 2];
    guest_reader.read_exact(&mut answer).unwrap();
    assert_eq!(&answer, b"ok");
}

#[test]
fn debug_of_a_channel_and_its_halves_shows_no_key() {
    let (guest, _) = channels();
    assert_eq!(format!("{guest:?}"), "Channel { .. }");
    let (reader, writer) = guest.split();
    assert_eq!(format!("{reader:?}"), "Reader { .. }");
    assert_eq!(format!("{writer:?}"), "Writer { .. }");
}
