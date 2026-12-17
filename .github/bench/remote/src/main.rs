use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;
use std::time::Instant;

use dartel_remote::keys::Identity;
use dartel_remote::transport::{self, Channel};

fn channels(host: &Identity, guest: &Identity) -> (Channel, Channel) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let host = host.clone();
    let server = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        stream.set_nodelay(true).unwrap();
        transport::accept(stream, &host, |_| true).unwrap().0
    });
    let stream = TcpStream::connect(address).unwrap();
    stream.set_nodelay(true).unwrap();
    let client = transport::connect(stream, guest).unwrap().0;
    (client, server.join().unwrap())
}

fn stream(host: &Identity, guest: &Identity, total: u32, piece: u32, flush: bool) {
    let (client, server) = channels(host, guest);
    let (_, mut writer) = client.split();
    let (mut reader, _writer) = server.split();
    let reading = thread::spawn(move || {
        let mut buffer = vec![0; 1 << 16];
        let mut received = 0;
        loop {
            let count = reader.read(&mut buffer).unwrap();
            if count == 0 {
                break;
            }
            received += count;
        }
        (received, Instant::now())
    });
    let data = vec![0x5a; piece as usize];
    let start = Instant::now();
    for _ in 0..total / piece {
        writer.write_all(&data).unwrap();
        if flush {
            writer.flush().unwrap();
        }
    }
    writer.shutdown().unwrap();
    let (received, end) = reading.join().unwrap();
    assert_eq!(received, (total / piece * piece) as usize);
    let seconds = end.duration_since(start).as_secs_f64();
    let flushed = if flush { ", flushed" } else { "" };
    println!(
        "stream of {piece} B writes{flushed} MB/s\t{:.1}\thigher",
        f64::from(total / piece * piece) / seconds / 1e6
    );
}

fn main() {
    let host = Identity::generate().unwrap();
    let guest = Identity::generate().unwrap();
    stream(&host, &guest, 256 << 20, 64 << 10, false);
    stream(&host, &guest, 32 << 20, 1000, true);
    stream(&host, &guest, 4 << 20, 64, true);
    let count = 300;
    let start = Instant::now();
    for _ in 0..count {
        drop(channels(&host, &guest));
    }
    println!(
        "handshake over loopback us\t{:.1}\tlower",
        start.elapsed().as_secs_f64() * 1e6 / f64::from(count)
    );
}
