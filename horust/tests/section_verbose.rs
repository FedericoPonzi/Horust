use std::io::{BufRead, BufReader};
use std::process::Stdio;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use nix::sys::signal::{Signal, kill};
use nix::unistd::Pid;

#[allow(dead_code)]
mod utils;
use utils::*;

/// Run horust with a silent long-running service and capture its stderr
/// (where env_logger writes) for up to `collect_for`, then SIGTERM it and
/// keep collecting until it reports the stop or goes quiet.
fn capture_stderr(args: &[&str], horust_log: Option<&str>, collect_for: Duration) -> String {
    let (mut cmd, temp_dir) = get_cli();
    store_service_script(
        temp_dir.path(),
        "#!/usr/bin/env bash\nexec sleep infinity\n",
        Some(""),
        Some("verbose-svc"),
    );
    cmd.env_remove("HORUST_LOG");
    if let Some(level) = horust_log {
        cmd.env("HORUST_LOG", level);
    }
    cmd.args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().unwrap();
    let stderr = child.stderr.take().expect("piped stderr");

    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            if sender.send(line).is_err() {
                return;
            }
        }
    });

    let mut out = String::new();
    let deadline = Instant::now() + collect_for;
    while Instant::now() < deadline {
        match receiver.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(line) => {
                let found = line.contains("Started service");
                out.push_str(&line);
                out.push('\n');
                if found {
                    break;
                }
            }
            Err(_) => break,
        }
    }

    let _ = kill(Pid::from_raw(child.id() as i32), Signal::SIGTERM);
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline {
        match receiver.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(line) => {
                let found = line.contains("Stopped service");
                out.push_str(&line);
                out.push('\n');
                if found {
                    break;
                }
            }
            Err(_) => break,
        }
    }

    let _ = child.kill();
    let _ = child.wait();
    out
}

#[test]
fn test_verbose_flag_logs_lifecycle() {
    let out = capture_stderr(&["-v"], None, Duration::from_secs(15));
    assert!(
        out.contains("Started service"),
        "expected a Started service line with -v, got:\n{out}"
    );
    assert!(
        out.contains("Stopped service"),
        "expected a Stopped service line after SIGTERM, got:\n{out}"
    );
}

#[test]
fn test_no_flag_keeps_default_silence() {
    let out = capture_stderr(&[], None, Duration::from_secs(5));
    assert!(
        !out.contains("Started service"),
        "lifecycle lines must not appear without -v, got:\n{out}"
    );
}

#[test]
fn test_env_var_takes_precedence_over_flag() {
    let out = capture_stderr(&["-vv"], Some("error"), Duration::from_secs(5));
    assert!(
        !out.contains("Started service"),
        "HORUST_LOG=error must win over -vv, got:\n{out}"
    );
}
