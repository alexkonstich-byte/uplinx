//! One running copy: a later launch hands its arguments to the first one over a local TCP port.

use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use crate::win::close_listener;

fn instance_port() -> u16 { std::env::var("UPLINX_INSTANCE_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(47821) }

/// Ok(listener) when we are the first instance; Err(()) after forwarding args to the running one.
/// The running instance must confirm it showed itself. One that doesn't (stuck, or an old version left over
/// from an install) is closed and this one starts instead: launching Uplinx must never do nothing.
pub fn single_instance(args: &[String]) -> Result<Option<TcpListener>, ()> {
    let port = instance_port();
    let addr = std::net::SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    for attempt in 0..3 {
        if let Ok(l) = TcpListener::bind(addr) { return Ok(Some(l)); }
        let Ok(mut s) = TcpStream::connect_timeout(&addr, std::time::Duration::from_secs(2)) else { return Ok(None) };
        let msg = if args.is_empty() { "--show".to_string() } else { args.join("\n") };
        let _ = writeln!(s, "{msg}");
        let _ = s.shutdown(std::net::Shutdown::Write);
        let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(4)));
        let mut ack = String::new();
        if BufReader::new(&s).read_line(&mut ack).is_ok() && ack.trim() == "ok" { return Err(()); }
        drop(s);
        if attempt == 0 { close_listener(port); }
        std::thread::sleep(std::time::Duration::from_millis(700));
    }
    Ok(None) // still taken: run without the single-instance listener rather than not at all
}

/// Runs `on` for every later launch with its arguments and a function that confirms back to it.
/// `on` calls the confirmation once the window is really shown; if it never runs, the launch takes over.
pub fn listen_instances(l: TcpListener, on: impl Fn(Vec<String>, Box<dyn FnOnce() + Send>) + Send + 'static) {
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let lines: Vec<String> = BufReader::new(&s).lines().map_while(Result::ok).filter(|x| !x.is_empty()).collect();
            let mut reply = s;
            on(lines, Box::new(move || { let _ = writeln!(reply, "ok"); }));
        }
    });
}

