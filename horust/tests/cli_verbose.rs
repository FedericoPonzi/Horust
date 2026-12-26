use std::process::Stdio;

#[allow(dead_code)]
mod utils;
use utils::*;

/// Run horust with a service that exits by itself. Horust exits too, so
/// `output()` is enough to capture everything it writes to stderr.
fn capture_stderr(args: &[&str], horust_log: Option<&str>) -> String {
    let (mut cmd, temp_dir) = get_cli();
    store_service_script(
        temp_dir.path(),
        "#!/usr/bin/env bash\nexec true\n",
        Some(""),
        Some("verbose-svc"),
    );
    cmd.env_remove("HORUST_LOG");
    if let Some(level) = horust_log {
        cmd.env("HORUST_LOG", level);
    }
    cmd.args(args).stdout(Stdio::null()).stderr(Stdio::piped());

    let output = cmd.output().expect("run horust");
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(
        output.status.success(),
        "expected Horust to succeed, got {}\nstderr:\n{stderr}",
        output.status
    );
    stderr
}

#[test]
fn test_verbose_flag_logs_lifecycle() {
    let out = capture_stderr(&["-v"], None);
    assert!(
        out.contains("\" started"),
        "expected a started line with -v, got:\n{out}"
    );
    assert!(
        out.contains("Service \"verbose-svc.toml\" successfully exited"),
        "expected a successfully exited line with -v, got:\n{out}"
    );
}

#[test]
fn test_no_flag_keeps_default_silence() {
    let out = capture_stderr(&[], None);
    assert!(
        !out.contains("\" started"),
        "lifecycle lines must not appear without -v, got:\n{out}"
    );
    assert!(
        !out.contains("successfully exited"),
        "lifecycle lines must not appear without -v, got:\n{out}"
    );
}

#[test]
fn test_env_var_takes_precedence_over_flag() {
    let out = capture_stderr(&["-vv"], Some("error"));
    assert!(
        !out.contains("\" started"),
        "HORUST_LOG=error must win over -vv, got:\n{out}"
    );
    assert!(
        !out.contains("successfully exited"),
        "HORUST_LOG=error must win over -vv, got:\n{out}"
    );
}
