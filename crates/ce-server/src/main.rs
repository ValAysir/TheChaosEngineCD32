//! The matchmaking server: `ce-server [--port 7777]`.

use ce_server::Rooms;
use std::io::ErrorKind;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::process::ExitCode;
use std::time::{Duration, Instant};

const PORT: u16 = 7777;

fn port() -> Result<u16, String> {
    let mut args = std::env::args().skip(1);
    match (args.next().as_deref(), args.next(), args.next()) {
        (None, ..) => Ok(PORT),
        (Some("--port"), Some(n), None) => n.parse().map_err(|_| format!("{n} is no port")),
        _ => Err("usage: ce-server [--port 7777]".into()),
    }
}

fn run() -> Result<(), String> {
    let port = port()?;
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port)).map_err(|e| format!("port {port}: {e}"))?;
    socket.set_read_timeout(Some(Duration::from_secs(1))).map_err(|e| e.to_string())?;
    println!("waiting for players on UDP port {port}");
    let (mut rooms, mut count, mut tidied) = (Rooms::new(Instant::now()), 0, Instant::now());
    // As long as any packet can be: Windows calls longer ones an error.
    let mut bytes = vec![0; 65536];
    loop {
        match socket.recv_from(&mut bytes) {
            Ok((size, SocketAddr::V4(from))) => {
                // If it cannot be sent, that is as if it had been lost on the way.
                rooms.receive(from, &bytes[..size], Instant::now(), &mut |to, out| drop(socket.send_to(out, to)));
            }
            Ok(_) => {}
            // Nothing came; or Windows says that an earlier packet did not arrive.
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::ConnectionReset | ErrorKind::Interrupted) => {}
            Err(e) => {
                eprintln!("{e}");
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        if tidied.elapsed() > Duration::from_secs(1) {
            rooms.tidy(Instant::now());
            tidied = Instant::now();
        }
        if rooms.count() != count {
            count = rooms.count();
            println!("games: {count}");
        }
    }
}

fn main() -> ExitCode {
    if let Err(e) = run() {
        eprintln!("{e}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
