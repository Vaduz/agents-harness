//! Fake for the unit tests of `io`: an HTTP server. (`write_exec`, which writes a fake command, is in `process::test_exec`, because tests outside `io` need it too.)
//!
//! `serve` is the one server that the tests of `service_status`, `tool_versions` and `http` talk to, so the way it reads a request is the same in all three.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;

/// A server on 127.0.0.1 that answers each request with the next of `replies` (raw bytes), and keeps each request as read up to the blank line. Returns its
/// address (`http://127.0.0.1:<port>`) and the requests seen.
pub fn serve(replies: Vec<String>) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&seen);
    thread::spawn(move || {
        for reply in replies {
            let Ok((mut stream, _)) = listener.accept() else { return };
            let mut request = Vec::new();
            let mut chunk = [0u8; 1024];
            while !request.windows(4).any(|window| window == b"\r\n\r\n") {
                let count = stream.read(&mut chunk).unwrap_or(0);
                if count == 0 {
                    break;
                }
                request.extend_from_slice(&chunk[..count]);
            }
            log.lock().unwrap().push(String::from_utf8_lossy(&request).into_owned());
            let _ = stream.write_all(reply.as_bytes());
        }
    });
    (address, seen)
}
