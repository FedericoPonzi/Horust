#[allow(dead_code)]
mod utils;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddrV4, TcpListener};
use std::sync::mpsc;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;
use std::{io, thread};
use utils::*;

fn handle_requests(listener: TcpListener, stop: Receiver<()>) -> io::Result<()> {
    listener.set_nonblocking(true).unwrap();
    for stream in listener.incoming() {
        match stream {
            Ok(mut stream) => {
                let mut buffer = [0; 512];
                if stream.read(&mut buffer)? == 0 {
                    continue;
                }
                let response = b"HTTP/1.1 200 OK\r\n\r\n";
                stream.write_all(response).expect("Stream write");
            }
            Err(_error) => {
                if let Ok(()) | Err(TryRecvError::Disconnected) = stop.try_recv() {
                    break;
                } else {
                    thread::sleep(Duration::from_millis(150));
                }
            }
        }
    }
    Ok(())
}

#[test]
fn test_healthcheck_http() -> io::Result<()> {
    let (mut cmd, tempdir) = get_cli();
    let loopback = Ipv4Addr::new(127, 0, 0, 1);
    let socket = SocketAddrV4::new(loopback, 0);
    let listener = TcpListener::bind(socket)?;
    let port = listener.local_addr()?.port();
    let endpoint = format!("http://localhost:{}", port);
    let service = format!(
        r#"
[termination]
wait = "1s"
[restart]
strategy = "never"
[healthiness]
http-endpoint = "{}""#,
        endpoint
    );
    let script = r#"#!/usr/bin/env bash
    sleep 2
    "#;
    store_service_script(tempdir.path(), script, Some(service.as_str()), None);
    let (sender, receiver) = mpsc::sync_channel(0);
    let (stop_listener, sl_receiver) = mpsc::sync_channel(1);

    thread::spawn(move || {
        handle_requests(listener, sl_receiver).unwrap();
        sender.send(()).expect("Chan closed");
    });
    let cmd = cmd.args(vec!["--unsuccessful-exit-finished-failed"]);
    run_async(cmd, true).recv_or_kill(Duration::from_secs(15));
    stop_listener.send(()).unwrap();
    receiver
        .recv_timeout(Duration::from_millis(3000))
        .expect("Failed to received response from handle_request");
    Ok(())
}

/// A service that runs but never becomes healthy must fail after `max-failed` checks,
/// so its failure strategy applies instead of blocking its dependents forever (#335).
#[test]
fn test_healthcheck_never_healthy_fails() {
    let (mut cmd, tempdir) = get_cli();
    let never_healthy = format!(
        r#"
[termination]
wait = "1s"
[restart]
strategy = "never"
[failure]
strategy = "shutdown"
[healthiness]
max-failed = 1
file-path = "{}""#,
        tempdir.path().join("never-created").display()
    );
    let script = r#"#!/usr/bin/env bash
sleep 60
"#;
    store_service_script(
        tempdir.path(),
        script,
        Some(never_healthy.as_str()),
        Some("a"),
    );
    let dependent = r#"start-after = ["a.toml"]
[termination]
wait = "500millis"
"#;
    store_service_script(tempdir.path(), script, Some(dependent), None);
    let cmd = cmd.args(vec!["--unsuccessful-exit-finished-failed"]);
    run_async(cmd, false).recv_or_kill(Duration::from_secs(20));
}

#[test]
fn test_healthcheck_file() -> io::Result<()> {
    let (mut cmd, tempdir) = get_cli();
    let service = format!(
        r#"
[termination]
wait = "1s"
[restart]
strategy = "never"
[healthiness]
file-path = "{}""#,
        tempdir.path().join("healthy").display()
    );
    let script = r#"#!/usr/bin/env bash
    touch healthy;
    sleep 2;
    exit 0;
    "#;
    store_service_script(tempdir.path(), script, Some(service.as_str()), None);
    let cmd = cmd.args(vec!["--unsuccessful-exit-finished-failed"]);
    run_async(cmd, true).recv_or_kill(Duration::from_secs(70));
    Ok(())
}
